//! Zähler für die Endpunkte ohne Anmeldung: je Klasse (Profil, ntfy-Erledigt) und je Client-IP.

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{extract::ConnectInfo, http::{Extensions, HeaderMap}};
use ipnet::IpNet;

const WINDOW: Duration = Duration::from_secs(60);
/// Pro Klasse insgesamt.
const MAX_CLASS: u32 = 240;
/// Pro Klasse und Client-IP.
const MAX_IP: u32 = 60;
/// Obergrenze für gemerkte Einträge, danach zählt nur noch die Klasse.
const MAX_ENTRIES: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Profile,
    NtfyDone,
    DemoNew,
}

type Key = (Class, Option<IpAddr>);

#[derive(Default)]
struct Inner {
    map: HashMap<Key, (Instant, u32)>,
    last_prune: Option<Instant>,
}

#[derive(Default)]
pub struct Limiter {
    inner: Mutex<Inner>,
}

impl Limiter {
    pub fn allow(&self, class: Class, ip: Option<IpAddr>) -> bool {
        self.allow_at(class, ip, Instant::now())
    }

    pub(crate) fn allow_at(&self, class: Class, ip: Option<IpAddr>, now: Instant) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.last_prune.is_none_or(|t| now.duration_since(t) > WINDOW) {
            g.map.retain(|_, (start, _)| now.duration_since(*start) <= WINDOW);
            g.last_prune = Some(now);
        }
        // Erst die IP: wer sein Limit sprengt, verbraucht nichts vom Zähler der Klasse.
        if let Some(ip) = ip {
            let key = (class, Some(ip));
            if g.map.contains_key(&key) || g.map.len() < MAX_ENTRIES {
                if !bump(&mut g.map, key, MAX_IP, now) {
                    return false;
                }
            }
        }
        bump(&mut g.map, (class, None), MAX_CLASS, now)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.inner.lock().unwrap().map.len()
    }
}

fn bump(map: &mut HashMap<Key, (Instant, u32)>, key: Key, max: u32, now: Instant) -> bool {
    let e = map.entry(key).or_insert((now, 0));
    if now.duration_since(e.0) > WINDOW {
        *e = (now, 0);
    }
    e.1 += 1;
    e.1 <= max
}

pub fn peer_ip(ext: &Extensions) -> Option<IpAddr> {
    ext.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_canonical())
}

/// Zählt eine Anfrage an einen öffentlichen Endpunkt. False heißt: zu viele Anfragen.
pub fn hit(s: &crate::state::AppState, class: Class, parts: &axum::http::request::Parts) -> bool {
    let ip = client_ip(&s.config.trusted_proxies, &parts.extensions, &parts.headers);
    s.limiter.allow(class, ip)
}

pub fn is_trusted(proxies: &[IpNet], ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    proxies.iter().any(|n| n.contains(&ip))
}

/// Client-Adresse: der Peer, bei vertrauenswürdigem Proxy der erste nicht vertrauenswürdige Eintrag
/// von rechts in X-Forwarded-For.
pub fn client_ip(proxies: &[IpNet], ext: &Extensions, headers: &HeaderMap) -> Option<IpAddr> {
    let peer = peer_ip(ext)?;
    if !is_trusted(proxies, peer) {
        return Some(peer);
    }
    let xff = headers.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(','));
    let chain: Vec<IpAddr> = xff.filter_map(|p| p.trim().parse::<IpAddr>().ok().map(|i| i.to_canonical())).collect();
    Some(chain.iter().rev().find(|ip| !is_trusted(proxies, **ip)).copied().or_else(|| chain.first().copied()).unwrap_or(peer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn classes_are_independent() {
        let l = Limiter::default();
        let now = Instant::now();
        for i in 0..MAX_CLASS {
            // Viele verschiedene IPs füllen die Klasse Profil.
            let a = IpAddr::from([10, 0, (i / 250) as u8, (i % 250) as u8]);
            assert!(l.allow_at(Class::Profile, Some(a), now));
        }
        assert!(!l.allow_at(Class::Profile, Some(ip("10.9.9.9")), now));
        assert!(l.allow_at(Class::NtfyDone, Some(ip("10.9.9.9")), now));
    }

    #[test]
    fn one_ip_cannot_exhaust_the_class() {
        let l = Limiter::default();
        let now = Instant::now();
        let bad = ip("203.0.113.9");
        for _ in 0..MAX_IP {
            assert!(l.allow_at(Class::Profile, Some(bad), now));
        }
        for _ in 0..500 {
            assert!(!l.allow_at(Class::Profile, Some(bad), now));
        }
        assert!(l.allow_at(Class::Profile, Some(ip("203.0.113.10")), now));
    }

    #[test]
    fn window_resets_and_old_entries_are_dropped() {
        let l = Limiter::default();
        let t0 = Instant::now();
        for i in 0..100u8 {
            l.allow_at(Class::Profile, Some(IpAddr::from([10, 0, 0, i])), t0);
        }
        assert!(l.len() > 100);
        let later = t0 + WINDOW + Duration::from_secs(1);
        assert!(l.allow_at(Class::Profile, Some(ip("10.0.0.1")), later));
        assert_eq!(l.len(), 2);
    }

    #[test]
    fn forwarded_for_only_counts_from_trusted_peer() {
        let proxies: Vec<IpNet> = vec!["127.0.0.1/32".parse().unwrap()];
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "9.9.9.9, 198.51.100.7".parse().unwrap());
        let mut ext = Extensions::new();
        ext.insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1234))));
        assert_eq!(client_ip(&proxies, &ext, &headers), Some(ip("198.51.100.7")));
        let mut ext = Extensions::new();
        ext.insert(ConnectInfo(SocketAddr::from(([203, 0, 113, 5], 1234))));
        assert_eq!(client_ip(&proxies, &ext, &headers), Some(ip("203.0.113.5")));
        assert_eq!(client_ip(&proxies, &Extensions::new(), &headers), None);
    }
}
