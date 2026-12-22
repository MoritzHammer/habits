use std::{env, path::PathBuf};

use anyhow::Context;
use axum::http::HeaderName;
use ipnet::IpNet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    /// Identity headers set by the reverse proxy in front of Authelia.
    Authelia,
    /// Single user without authentication (local testing only).
    None,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub data_dir: PathBuf,
    pub auth_mode: AuthMode,
    pub header_user: HeaderName,
    pub header_name: HeaderName,
    pub header_email: HeaderName,
    pub default_user: String,
    pub trusted_proxies: Vec<IpNet>,
    pub logout_url: Option<String>,
    /// Defaults for the Radicale calendar. `{user}` in the URL is replaced by the username.
    pub caldav_url: Option<String>,
    pub caldav_user: Option<String>,
    pub caldav_password: Option<String>,
    /// Allowed embedders of /widget/* (CSP frame-ancestors).
    pub widget_frame_ancestors: String,
    /// ntfy-Server (Basis-URL) und Zugriffstoken zum Senden. Ohne NTFY_URL ist der Weg aus.
    pub ntfy_url: Option<String>,
    pub ntfy_token: Option<String>,
    /// Öffentliche Adresse der App, für den Link und den Knopf Erledigt in ntfy-Nachrichten.
    pub public_url: Option<String>,
    /// Zusätzlich erlaubte Ziele für serverseitige Abrufe (Hostnamen, IP, CIDR), siehe netguard.
    pub outbound_allow: Vec<String>,
    /// Benutzernamen mit Admin-Rechten (z. B. für /api/backup). Leer = erster Nutzer (id = 1).
    pub admin_users: Vec<String>,
    /// Nur lesend eingebundener Ordner der Backup-Skripte (BACKUP_DIR), für die Anzeige „letzte Sicherung“.
    pub backup_dir: Option<PathBuf>,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn header(name: &str, default: &str) -> anyhow::Result<HeaderName> {
    let raw = var(name).unwrap_or_else(|| default.to_string());
    HeaderName::try_from(raw.to_ascii_lowercase()).with_context(|| format!("{name} ist kein gültiger Header-Name"))
}

pub fn parse_trusted_proxies(raw: Option<&str>) -> anyhow::Result<Vec<IpNet>> {
    let Some(list) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    list.split(',')
        .map(|part| {
            let part = part.trim();
            part.parse::<IpNet>()
                .or_else(|_| part.parse::<std::net::IpAddr>().map(IpNet::from))
                .with_context(|| format!("TRUSTED_PROXIES: ungültiger Eintrag '{part}'"))
        })
        .collect()
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let auth_mode = match var("AUTH_MODE").as_deref().unwrap_or("authelia") {
            "none" => AuthMode::None,
            "authelia" => AuthMode::Authelia,
            other => anyhow::bail!("AUTH_MODE '{other}' unbekannt (authelia oder none)"),
        };
        for (name, value) in [("NTFY_URL", var("NTFY_URL")), ("PUBLIC_URL", var("PUBLIC_URL"))] {
            if let Some(v) = value {
                let ok = url::Url::parse(&v).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
                anyhow::ensure!(ok, "{name} muss eine http(s)-Adresse sein");
            }
        }
        Ok(Self {
            bind_addr: var("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            data_dir: PathBuf::from(var("DATA_DIR").unwrap_or_else(|| "./data".into())),
            auth_mode,
            header_user: header("AUTH_HEADER_USER", "Remote-User")?,
            header_name: header("AUTH_HEADER_NAME", "Remote-Name")?,
            header_email: header("AUTH_HEADER_EMAIL", "Remote-Email")?,
            default_user: var("DEFAULT_USER").unwrap_or_else(|| "local".into()),
            trusted_proxies: parse_trusted_proxies(var("TRUSTED_PROXIES").as_deref().or(Some("127.0.0.1/32")))?,
            // Beispieladressen aus .env.example zählen als nicht gesetzt, dann leitet die App die Adresse selbst ab.
            logout_url: var("LOGOUT_URL").or_else(|| var("AUTHELIA_LOGOUT_URL")).filter(|u| !u.contains("example.com")),
            caldav_url: var("CALDAV_URL"),
            caldav_user: var("CALDAV_USER"),
            caldav_password: var("CALDAV_PASSWORD"),
            widget_frame_ancestors: var("WIDGET_FRAME_ANCESTORS").unwrap_or_else(|| "'self'".into()),
            ntfy_url: var("NTFY_URL").map(|u| u.trim_end_matches('/').to_string()),
            ntfy_token: var("NTFY_TOKEN"),
            public_url: var("PUBLIC_URL").map(|u| u.trim_end_matches('/').to_string()),
            outbound_allow: var("OUTBOUND_ALLOW").map(|v| v.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()).unwrap_or_default(),
            admin_users: var("ADMIN_USERS").map(|v| v.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()).unwrap_or_default(),
            backup_dir: var("BACKUP_DIR").map(PathBuf::from),
        })
    }

    pub fn test() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".into(),
            data_dir: std::env::temp_dir(),
            auth_mode: AuthMode::None,
            header_user: HeaderName::from_static("remote-user"),
            header_name: HeaderName::from_static("remote-name"),
            header_email: HeaderName::from_static("remote-email"),
            default_user: "tester".into(),
            trusted_proxies: vec![],
            logout_url: None,
            caldav_url: None,
            caldav_user: None,
            caldav_password: None,
            widget_frame_ancestors: "'self'".into(),
            ntfy_url: None,
            ntfy_token: None,
            public_url: None,
            outbound_allow: vec![],
            admin_users: vec![],
            backup_dir: None,
        }
    }
}
