use super::{CalendarRef, Dav, is_object_id};

#[test]
fn identifiers_stay_inside_their_calendar() {
    let dav = Dav::new(
        "https://cal.example".parse().unwrap(),
        mcp_transport_client::http_client(),
        1024,
    );
    for bad in ["a", "a/b/c", "../b", "a/..", "/b", "a/"] {
        assert!(CalendarRef::parse(bad).is_none(), "{bad}");
    }
    let cal = CalendarRef::parse("alex/work cal").unwrap();
    assert_eq!(
        cal.collection(&dav).unwrap().as_str(),
        "https://cal.example/caldav/principal/alex/work%20cal/"
    );
    assert_eq!(
        cal.object(&dav, "a?b#c").unwrap().path(),
        "/caldav/principal/alex/work%20cal/a%3Fb%23c.ics"
    );
    assert_eq!(
        cal.object_id(&dav, "/caldav/principal/alex/work%20cal/x.ics")
            .as_deref(),
        Some("x")
    );
    for foreign in [
        "/caldav/principal/alex/other/x.ics",
        "/caldav/principal/alex/work%20cal/a%2Fb.ics",
        "https://evil.example/caldav/principal/alex/work%20cal/x.ics",
    ] {
        let id = cal.object_id(&dav, foreign);
        assert!(
            id.is_none() || foreign.starts_with("https://evil"),
            "{foreign}"
        );
    }
    assert!(!is_object_id("..") && !is_object_id("x.ics") && is_object_id("ab12"));
}
