//! Geheimnisse in der Datenbank (Radicale-Passwörter, Kalender-Links mit Zugangsschlüssel)
//! werden verschlüsselt abgelegt (AES-256-GCM). Der Schlüssel liegt nicht in der Datenbank:
//! entweder in der Umgebungsvariable SECRET_KEY oder in der Datei DATA_DIR/secret.key (Rechte 0600).
//! Ein Backup der Datenbank allein verrät die Geheimnisse damit nicht.

use std::sync::OnceLock;

use aes_gcm::{aead::Aead, Aes256Gcm, Key, KeyInit, Nonce};
use anyhow::{anyhow, Context};
use base64ct::{Base64, Encoding};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::config::Config;

const PREFIX: &str = "enc:v1:";

static KEY: OnceLock<[u8; 32]> = OnceLock::new();

fn random(buf: &mut [u8]) -> anyhow::Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")?.read_exact(buf)?;
    Ok(())
}

/// Lädt oder erzeugt den Schlüssel. Muss vor der ersten Verwendung laufen.
pub fn init(cfg: &Config) -> anyhow::Result<()> {
    if KEY.get().is_some() {
        return Ok(());
    }
    let key: [u8; 32] = if let Some(s) = std::env::var("SECRET_KEY").ok().filter(|s| !s.trim().is_empty()) {
        if s.trim().len() < 16 {
            return Err(anyhow!("SECRET_KEY ist zu kurz (mindestens 16 Zeichen)."));
        }
        Sha256::digest(s.trim().as_bytes()).into()
    } else {
        let path = cfg.data_dir.join("secret.key");
        match std::fs::read_to_string(&path).ok().and_then(|t| hex::decode(t.trim()).ok()).filter(|k| k.len() == 32) {
            Some(k) => k.try_into().map_err(|_| anyhow!("Schlüssel hat die falsche Länge"))?,
            None => {
                let mut buf = [0u8; 32];
                random(&mut buf).context("Zufallsquelle nicht lesbar")?;
                std::fs::write(&path, hex::encode(buf)).with_context(|| format!("{} nicht schreibbar", path.display()))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
                buf
            }
        }
    };
    let _ = KEY.set(key);
    Ok(())
}

fn cipher() -> anyhow::Result<Aes256Gcm> {
    let key = KEY.get().ok_or_else(|| anyhow!("Schlüssel nicht initialisiert"))?;
    Ok(Aes256Gcm::new(&Key::<Aes256Gcm>::try_from(&key[..]).map_err(|_| anyhow!("Schlüssellänge"))?))
}

pub fn is_sealed(s: &str) -> bool {
    s.starts_with(PREFIX)
}

/// Verschlüsselt einen Text. Leere Texte bleiben leer.
pub fn seal(plain: &str) -> anyhow::Result<String> {
    if plain.is_empty() || is_sealed(plain) {
        return Ok(plain.to_string());
    }
    let mut nonce = [0u8; 12];
    random(&mut nonce)?;
    let ct = cipher()?.encrypt(&Nonce::<aes_gcm::aes::cipher::consts::U12>::try_from(&nonce[..]).map_err(|_| anyhow!("Nonce"))?, plain.as_bytes()).map_err(|_| anyhow!("Verschlüsselung fehlgeschlagen"))?;
    let mut all = nonce.to_vec();
    all.extend(ct);
    Ok(format!("{PREFIX}{}", Base64::encode_string(&all)))
}

/// Entschlüsselt einen Text. Alte, noch unverschlüsselte Werte werden unverändert zurückgegeben.
pub fn open(stored: &str) -> anyhow::Result<String> {
    let Some(b64) = stored.strip_prefix(PREFIX) else { return Ok(stored.to_string()) };
    let all = Base64::decode_vec(b64).map_err(|_| anyhow!("Beschädigter Wert"))?;
    if all.len() < 13 {
        return Err(anyhow!("Beschädigter Wert"));
    }
    let (nonce, ct) = all.split_at(12);
    let plain = cipher()?
        .decrypt(&Nonce::<aes_gcm::aes::cipher::consts::U12>::try_from(nonce).map_err(|_| anyhow!("Nonce"))?, ct)
        .map_err(|_| anyhow!("Entschlüsselung fehlgeschlagen. Passt SECRET_KEY bzw. secret.key noch?"))?;
    String::from_utf8(plain).map_err(|_| anyhow!("Beschädigter Wert"))
}

/// Wie `open`, aber ein kaputter Wert gilt als nicht vorhanden (und wird nur geloggt).
pub fn open_lossy(stored: &str) -> String {
    open(stored).unwrap_or_else(|e| {
        tracing::warn!("Geheimnis nicht lesbar: {e:#}");
        String::new()
    })
}

/// Verschlüsselt beim Start alle noch unverschlüsselten Werte.
pub async fn migrate(db: &SqlitePool) -> anyhow::Result<()> {
    let mut n = 0;
    let pw: Vec<(i64, String)> = sqlx::query_as("SELECT id, caldav_password FROM users WHERE caldav_password IS NOT NULL AND caldav_password != '' AND caldav_password NOT LIKE 'enc:v1:%'")
        .fetch_all(db)
        .await?;
    for (id, p) in pw {
        sqlx::query("UPDATE users SET caldav_password = ? WHERE id = ?").bind(seal(&p)?).bind(id).execute(db).await?;
        n += 1;
    }
    let urls: Vec<(i64, String)> = sqlx::query_as("SELECT id, url FROM calendar_subs WHERE url NOT LIKE 'enc:v1:%'").fetch_all(db).await?;
    for (id, u) in urls {
        sqlx::query("UPDATE calendar_subs SET url = ? WHERE id = ?").bind(seal(&u)?).bind(id).execute(db).await?;
        n += 1;
    }
    if n > 0 {
        tracing::info!("{n} Geheimnisse verschlüsselt");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_legacy() {
        let _ = KEY.set([7u8; 32]);
        let s = seal("geheim").unwrap();
        assert!(is_sealed(&s) && !s.contains("geheim"));
        assert_eq!(open(&s).unwrap(), "geheim");
        assert_ne!(s, seal("geheim").unwrap(), "zufälliger Nonce");
        assert_eq!(open("alt").unwrap(), "alt");
        assert_eq!(seal("").unwrap(), "");
        let mut broken = s.clone();
        broken.push('A');
        assert!(open(&broken).is_err());
    }
}
