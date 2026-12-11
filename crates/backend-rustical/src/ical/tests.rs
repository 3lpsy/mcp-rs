use super::{Component, Input, Property, When, duration, parse_input, rrule, zone};

#[test]
fn text_cannot_inject_lines_and_long_lines_fold_on_char_boundaries() {
    let mut out = String::new();
    Property::text("SUMMARY", "a;b,c\\d\r\nEND:VEVENT\nBEGIN:VTODO").write(&mut out);
    assert_eq!(
        out,
        r"SUMMARY:a\;b\,c\\d\nEND:VEVENT\nBEGIN:VTODO".to_owned() + "\r\n"
    );
    let mut long = String::new();
    Property::text("DESCRIPTION", &"é".repeat(60)).write(&mut long);
    assert!(long.split("\r\n").all(|l| l.len() <= 75));
    let cal = Component::parse_calendar(&format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{long}END:VEVENT\r\nEND:VCALENDAR\r\n"
    ))
    .unwrap();
    assert_eq!(cal.children[0].text("DESCRIPTION").unwrap(), "é".repeat(60));
}

#[test]
fn parsing_refuses_mismatched_nesting_and_keeps_unknown_properties() {
    assert!(
        Component::parse_calendar("BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VTODO\nEND:VCALENDAR\n")
            .is_none()
    );
    assert!(
        Component::parse_calendar(
            "BEGIN:VCALENDAR\nEND:VCALENDAR\nBEGIN:VCALENDAR\nEND:VCALENDAR\n"
        )
        .is_none()
    );
    let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nX-APPLE;X-P=\"a:b\":v\nATTENDEE;CN=\"Doe, J\":mailto:j@example.test\nEND:VEVENT\nEND:VCALENDAR\n";
    let cal = Component::parse_calendar(text).unwrap();
    assert_eq!(
        cal.children[0].get("ATTENDEE").unwrap().param("cn"),
        Some("Doe, J")
    );
    let again = Component::parse_calendar(&cal.serialize()).unwrap();
    assert_eq!(again, cal);
}

#[test]
fn times_resolve_zones_dates_and_floating_values() {
    let chicago = zone("America/Chicago").unwrap();
    let at = |value: &str, tzid: Option<&str>| {
        let mut p = Property::new("DTSTART", value);
        if let Some(t) = tzid {
            p = p.with_param("TZID", t);
        }
        When::parse(&p).unwrap()
    };
    assert_eq!(
        at("20260701T120000Z", None).view(&chicago),
        "2026-07-01T07:00:00-05:00"
    );
    assert_eq!(
        at("20260701T120000", Some("Europe/Berlin")).view(&chicago),
        "2026-07-01T05:00:00-05:00"
    );
    assert_eq!(
        at("20260701T120000", None).view(&chicago),
        "2026-07-01T12:00:00-05:00"
    );
    assert_eq!(at("20260701", None).view(&chicago), "2026-07-01");
    assert_eq!(
        at("20260701T120000", Some("Custom Zone")).view(&chicago),
        "2026-07-01T12:00:00 Custom Zone"
    );
    assert_eq!(duration("PT1H30M").unwrap().as_secs(), 5400);
    assert_eq!(duration("-P1W").unwrap().as_secs(), -604800);
    assert!(duration("P1H").is_none() && duration("PT").is_some());
    assert!(zone("../../etc/passwd").is_err());
}

#[test]
fn inputs_store_as_dates_zoned_references_or_utc() {
    let chicago = zone("America/Chicago").unwrap();
    let store = |value: &str, name: &str| {
        let p = parse_input(value, "start")
            .unwrap()
            .property("DTSTART", &zone(name).unwrap(), name)
            .unwrap();
        (p.params, p.value)
    };
    assert_eq!(store("2026-12-01", "America/Chicago").1, "20261201");
    let zoned = store("2026-12-01T09:30", "America/Chicago");
    assert_eq!(
        zoned,
        (
            vec![("TZID".into(), "America/Chicago".into())],
            "20261201T093000".into()
        )
    );
    assert_eq!(
        store("2026-12-01T15:30:00Z", "America/Chicago").1,
        "20261201T093000"
    );
    assert_eq!(store("2026-12-01T09:30", "UTC").1, "20261201T093000Z");
    assert!(parse_input("2026-12-01T09:30+99", "start").is_err());
    assert!(matches!(
        parse_input("2026-12-01", "x").unwrap(),
        Input::Date(_)
    ));
    assert!(
        parse_input("2026-12-01", "x")
            .unwrap()
            .instant(&chicago)
            .is_ok()
    );
}

#[test]
fn rules_accept_rfc_parts_only() {
    assert_eq!(
        rrule("rrule:freq=weekly;byday=mo,we").unwrap(),
        "FREQ=WEEKLY;BYDAY=MO,WE"
    );
    for bad in [
        "",
        "COUNT=3",
        "FREQ=SECONDLY",
        "FREQ=DAILY;FREQ=DAILY",
        "FREQ=DAILY;X=1",
        "FREQ=DAILY\r\nX:1",
    ] {
        assert!(rrule(bad).is_err(), "{bad}");
    }
}

#[test]
fn quoted_and_multi_valued_parameters_survive_a_rewrite_unchanged() {
    let line = r#"ATTENDEE;MEMBER="mailto:a@x","mailto:b@x";CN="Doe, J";ROLE=CHAIR:mailto:j@x"#;
    let prop = Property::parse(line).unwrap();
    assert_eq!(prop.param("cn"), Some("Doe, J"));
    assert_eq!(prop.param("role"), Some("CHAIR"));
    let mut out = String::new();
    prop.write(&mut out);
    assert_eq!(out, format!("{line}\r\n"));
    let mut built = String::new();
    Property::new("DTSTART", "20261201T090000")
        .with_param("TZID", "Zone \"A\", B")
        .write(&mut built);
    assert_eq!(built, "DTSTART;TZID=\"Zone A, B\":20261201T090000\r\n");
}
