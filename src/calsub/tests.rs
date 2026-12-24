use super::*;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}
fn hw() -> Vec<String> { words(None, HOLIDAY_WORDS) }
fn vw() -> Vec<String> { words(None, VACATION_WORDS) }

const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\nSUMMARY:Urlaub\\, Skifahren\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nSUMMARY:1. Weihnachtsfeiertag\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20261218T100000\r\nDTEND:20261218T110000\r\nSUMMARY:Urlaub besprechen\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20250101\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:Neujahr\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261230\r\nSUMMARY:Zahnarzt\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[test]
fn detects_holidays_and_vacation() {
    let evs = parse_events(ICS, d(2026, 12, 1), d(2027, 2, 1));
    let kinds: Vec<_> = evs.iter().map(|e| (e.title.as_str(), classify(e, &hw(), &vw()))).collect();
    assert!(kinds.contains(&("Urlaub, Skifahren", Some("vacation"))));
    assert!(kinds.contains(&("1. Weihnachtsfeiertag", Some("holiday"))));
    // Termin mit Uhrzeit zählt nicht als Urlaub
    assert!(kinds.contains(&("Urlaub besprechen", None)));
    assert!(kinds.contains(&("Zahnarzt", None)));
    // jährliche Wiederholung erzeugt Neujahr 2027
    assert!(evs.iter().any(|e| e.title == "Neujahr" && e.start == d(2027, 1, 1)));
    let ski = evs.iter().find(|e| e.title.starts_with("Urlaub, S")).unwrap();
    assert_eq!((ski.start, ski.end), (d(2026, 12, 24), d(2026, 12, 26)));
}

#[test]
fn custom_words_replace_defaults() {
    let w = words(Some(" Brücke , Sabbatical "), VACATION_WORDS);
    assert_eq!(w, vec!["brücke".to_string(), "sabbatical".to_string()]);
    assert_eq!(words(Some(""), VACATION_WORDS).len(), VACATION_WORDS.len());
}

#[test]
fn credentials_only_for_own_server() {
    let t = Target { url: "https://rad.example.org/u/habits".into(), user: Some("a".into()), password: Some("b".into()) };
    assert!(creds_for(&url::Url::parse("https://rad.example.org/u/feiertage").unwrap(), Some(&t)).is_some());
    assert!(creds_for(&url::Url::parse("https://evil.example.com/x.ics").unwrap(), Some(&t)).is_none());
    assert!(creds_for(&url::Url::parse("http://rad.example.org/u/x").unwrap(), Some(&t)).is_none());
}

#[test]
fn finds_calendars_in_propfind() {
    let xml = r#"<?xml version="1.0"?><multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><response><href>/u/</href><propstat><prop><resourcetype><collection /></resourcetype></prop></propstat></response>
<response><href>/u/feiertage/</href><propstat><prop><displayname>Feiertage</displayname><resourcetype><collection /><C:calendar /></resourcetype></prop></propstat></response></multistatus>"#;
    assert_eq!(parse_calendars(xml), vec![("/u/feiertage/".to_string(), "Feiertage".to_string())]);
}

#[test]
fn rejects_bad_urls() {
    assert!(check_url("ftp://x/y").is_err());
    assert!(check_url("nonsense").is_err());
    assert!(check_url("https://x.example/a.ics").is_ok());
}
