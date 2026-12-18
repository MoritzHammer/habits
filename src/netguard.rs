//! Schutz vor SSRF: Adressen, die Nutzer setzen und der Server abruft, dürfen nicht auf
//! Loopback, Link-Local (Cloud-Metadaten), Multicast oder unspezifizierte Adressen zeigen.
//! Private Netze (RFC1918, ULA) bleiben erlaubt, weil Radicale und die Bibliothek meist im LAN liegen.
//! Ausnahmen: `OUTBOUND_ALLOW` sowie die Hosts aus `CALDAV_URL` und `NTFY_URL`.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use ipnet::IpNet;
use reqwest::{dns, redirect};
use url::{Host, Url};

use crate::config::Config;

const MAX_REDIRECTS: usize = 3;

/// Marker im Fehlerpfad, damit Aufrufer eine freundliche Meldung ohne interne Adressen bauen können.
#[derive(Debug)]
pub struct Denied(pub &'static str);

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Denied {}

const MSG_INTERNAL: &str = "Diese Adresse ist nicht erlaubt (interner oder lokaler Host)";
const MSG_UNRESOLVED: &str = "Der Host der Adresse ist nicht auflösbar";
const MSG_REDIRECTS: &str = "Zu viele Weiterleitungen";

/// Erlaubte Ausnahmen: Hostnamen und IP-Bereiche.
#[derive(Debug, Default, Clone)]
pub struct Allow {
    names: Vec<String>,
    nets: Vec<IpNet>,
}

impl Allow {
    pub fn parse(entries: &[String]) -> Self {
        let mut a = Self::default();
        for e in entries.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
            a.add(e);
        }
        a
    }

    pub fn from_config(cfg: &Config) -> Self {
        let mut a = Self::parse(&cfg.outbound_allow);
        for raw in [cfg.caldav_url.as_deref(), cfg.ntfy_url.as_deref()].into_iter().flatten() {
            if let Ok(u) = Url::parse(&raw.replace("{user}", "x")) {
                match u.host() {
                    Some(Host::Domain(d)) => a.add(d),
                    Some(Host::Ipv4(ip)) => a.nets.push(IpNet::from(IpAddr::V4(ip))),
                    Some(Host::Ipv6(ip)) => a.nets.push(IpNet::from(IpAddr::V6(ip))),
                    None => {}
                }
            }
        }
        a
    }

    fn add(&mut self, entry: &str) {
        let entry = entry.trim_matches(|c| c == '[' || c == ']');
        if let Ok(net) = entry.parse::<IpNet>() {
            self.nets.push(net);
        } else if let Ok(ip) = entry.parse::<IpAddr>() {
            self.nets.push(IpNet::from(ip));
        } else {
            self.names.push(entry.to_ascii_lowercase());
        }
    }

    fn permits_name(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.names.iter().any(|n| *n == host)
    }

    fn permits_ip(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        self.nets.iter().any(|n| n.contains(&ip))
    }
}

/// True, wenn die Adresse nie Ziel eines Abrufs sein darf (Loopback, unspezifiziert, Link-Local, Multicast, Broadcast).
pub fn blocked_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => blocked_v4(v4),
        IpAddr::V6(v6) => {
            // NAT64 (64:ff9b::/96) trägt eine IPv4-Adresse in den letzten 32 Bit.
            let s = v6.segments();
            if s[0] == 0x64 && s[1] == 0xff9b && s[2..6].iter().all(|x| *x == 0) {
                let o = v6.octets();
                if blocked_v4(Ipv4Addr::new(o[12], o[13], o[14], o[15])) {
                    return true;
                }
            }
            blocked_v6(v6)
        }
    }
}

fn blocked_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast() || ip.octets()[0] == 0
}

fn blocked_v6(ip: Ipv6Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || (ip.segments()[0] & 0xffc0) == 0xfe80
}

fn ip_denied(allow: &Allow, ip: IpAddr) -> bool {
    blocked_ip(ip) && !allow.permits_ip(ip)
}

/// Synchrone Prüfung ohne DNS: Schema, IP-Literale und offensichtlich lokale Namen.
pub fn check_sync(allow: &Allow, url: &Url) -> Result<(), Denied> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Denied("Die Adresse muss mit http oder https beginnen"));
    }
    match url.host() {
        None => Err(Denied(MSG_UNRESOLVED)),
        Some(Host::Ipv4(ip)) => (!ip_denied(allow, IpAddr::V4(ip))).then_some(()).ok_or(Denied(MSG_INTERNAL)),
        Some(Host::Ipv6(ip)) => (!ip_denied(allow, IpAddr::V6(ip))).then_some(()).ok_or(Denied(MSG_INTERNAL)),
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            if (d == "localhost" || d.ends_with(".localhost")) && !allow.permits_name(&d) {
                return Err(Denied(MSG_INTERNAL));
            }
            Ok(())
        }
    }
}

/// Voller Check vor dem ersten Request: synchrone Regeln plus Auflösung des Hosts.
pub async fn check(allow: &Allow, url: &Url) -> anyhow::Result<()> {
    check_sync(allow, url)?;
    if let Some(Host::Domain(d)) = url.host() {
        if allow.permits_name(d) {
            return Ok(());
        }
        let port = url.port_or_known_default().unwrap_or(80);
        let addrs: Vec<SocketAddr> = tokio::net::lookup_host((d, port)).await.map_err(|_| Denied(MSG_UNRESOLVED))?.collect();
        if addrs.is_empty() {
            return Err(Denied(MSG_UNRESOLVED).into());
        }
        if addrs.iter().any(|a| ip_denied(allow, a.ip())) {
            return Err(Denied(MSG_INTERNAL).into());
        }
    }
    Ok(())
}

pub async fn check_str(allow: &Allow, url: &str) -> anyhow::Result<()> {
    let u = Url::parse(url.trim()).map_err(|_| anyhow::anyhow!("Die Adresse ist ungültig"))?;
    check(allow, &u).await
}

/// Weiterleitungen: höchstens drei, jedes Ziel wird wie die erste Adresse geprüft.
pub fn redirect_policy(allow: Arc<Allow>) -> redirect::Policy {
    redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error(Denied(MSG_REDIRECTS));
        }
        match check_sync(&allow, attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(e) => attempt.error(e),
        }
    })
}

/// DNS-Auflösung des HTTP-Clients: filtert auch bei Weiterleitungen und gegen DNS-Rebinding.
pub struct GuardedResolver(pub Arc<Allow>);

impl dns::Resolve for GuardedResolver {
    fn resolve(&self, name: dns::Name) -> dns::Resolving {
        let allow = self.0.clone();
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if !allow.permits_name(&host) && addrs.iter().any(|a| ip_denied(&allow, a.ip())) {
                return Err(Box::new(Denied(MSG_INTERNAL)) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(addrs.into_iter()) as dns::Addrs)
        })
    }
}

/// Fehlertext für den Nutzer: nennt Ursache grob, aber nie URL, IP oder Upstream-Inhalt.
pub fn net_err(what: &str, e: reqwest::Error) -> anyhow::Error {
    let mut src: Option<&(dyn std::error::Error + 'static)> = Some(&e);
    while let Some(s) = src {
        if let Some(d) = s.downcast_ref::<Denied>() {
            return anyhow::anyhow!("{what}: {d}");
        }
        src = s.source();
    }
    let why = if e.is_timeout() {
        "Zeitüberschreitung"
    } else if e.is_connect() {
        "Verbindung fehlgeschlagen"
    } else if e.is_redirect() {
        "Weiterleitung nicht möglich"
    } else {
        "Anfrage fehlgeschlagen"
    };
    anyhow::anyhow!("{what} ({why})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn blocks_loopback_linklocal_and_friends() {
        for s in ["127.0.0.1", "127.9.9.9", "0.0.0.0", "169.254.169.254", "224.0.0.1", "255.255.255.255", "::1", "::", "fe80::1", "febf::1", "ff02::1", "::ffff:127.0.0.1", "::ffff:169.254.169.254", "64:ff9b::7f00:1"] {
            assert!(blocked_ip(ip(s)), "{s} muss blockiert sein");
        }
    }

    #[test]
    fn allows_public_and_private_lan() {
        for s in ["10.0.0.5", "192.168.1.20", "172.16.3.4", "8.8.8.8", "fd00::1", "2606:4700::1111", "::ffff:192.168.1.1"] {
            assert!(!blocked_ip(ip(s)), "{s} muss erlaubt sein");
        }
    }

    #[test]
    fn sync_check_handles_literals_names_and_schemes() {
        let none = Allow::default();
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(check_sync(&none, &u("http://127.0.0.1:5232/x")).is_err());
        assert!(check_sync(&none, &u("http://[::1]/x")).is_err());
        assert!(check_sync(&none, &u("http://2130706433/")).is_err());
        assert!(check_sync(&none, &u("http://localhost/")).is_err());
        assert!(check_sync(&none, &u("http://a.localhost/")).is_err());
        assert!(check_sync(&none, &u("ftp://example.org/")).is_err());
        assert!(check_sync(&none, &u("http://192.168.1.5/")).is_ok());
        assert!(check_sync(&none, &u("https://example.org/")).is_ok());
    }

    #[test]
    fn allow_list_lifts_exceptions() {
        let a = Allow::parse(&["radicale".into(), "127.0.0.1".into(), "169.254.10.0/24".into(), "Local.Test".into()]);
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(check_sync(&a, &u("http://127.0.0.1:5232/")).is_ok());
        assert!(check_sync(&a, &u("http://169.254.10.7/")).is_ok());
        assert!(check_sync(&a, &u("http://169.254.169.254/")).is_err());
        assert!(a.permits_name("local.test"));
        assert!(a.permits_name("RADICALE"));
        assert!(!a.permits_name("other"));
    }

    #[test]
    fn caldav_and_ntfy_hosts_are_allowed() {
        let mut cfg = Config::test();
        cfg.caldav_url = Some("http://localhost:5232/{user}/cal".into());
        cfg.ntfy_url = Some("http://127.0.0.1:2586".into());
        let a = Allow::from_config(&cfg);
        assert!(check_sync(&a, &Url::parse("http://localhost:5232/x").unwrap()).is_ok());
        assert!(check_sync(&a, &Url::parse("http://127.0.0.1/x").unwrap()).is_ok());
        assert!(check_sync(&a, &Url::parse("http://[::1]/x").unwrap()).is_err());
    }

    #[tokio::test]
    async fn full_check_rejects_resolved_loopback() {
        let none = Allow::default();
        let err = check_str(&none, "http://localhost:8080/").await.unwrap_err().to_string();
        assert!(!err.contains("127.0.0.1"));
        assert!(check_str(&none, "http://127.0.0.1/").await.is_err());
        assert!(check_str(&Allow::parse(&["127.0.0.1".into()]), "http://127.0.0.1/").await.is_ok());
    }
}
