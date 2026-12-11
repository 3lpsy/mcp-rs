use super::{args::*, calendars, events, objects::delete, tasks};
use crate::{dav::Dav, server::Config};
use mcp_grants::{Access, Grant, Item, Scope};
use rmcp::model::CallToolResult;
use serde_json::Value;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PERSONAL: &str = "/caldav/principal/alex/personal/";

fn item(id: &str, access: &[(&str, Access)]) -> Item {
    Item {
        id: id.into(),
        label: id.rsplit('/').next().unwrap().into(),
        access: access.iter().map(|(k, a)| (k.to_string(), *a)).collect(),
    }
}

/// Personal: events write, tasks read. Shared: events read only.
fn grant() -> Grant {
    let items = vec![
        item(
            "alex/personal",
            &[("events", Access::Write), ("tasks", Access::Read)],
        ),
        item("family/shared", &[("events", Access::Read)]),
    ];
    let scope = Scope {
        account: "alex".into(),
        credential_name: None,
        items,
    };
    Grant::new(scope, "app-token".into()).unwrap()
}

fn config(server: &MockServer) -> Config {
    Config {
        dav: Dav::new(
            server.uri().parse().unwrap(),
            mcp_transport_client::http_client(),
            1 << 20,
        ),
        default_timezone: "America/Chicago".into(),
        max_results: 2,
        max_range_days: 366,
    }
}

fn json(result: CallToolResult) -> Value {
    let text = result.content[0].as_text().unwrap().text.clone();
    serde_json::from_str(&text).unwrap()
}

fn ics(component: &str, body: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//t//EN\r\nBEGIN:{component}\r\n{body}END:{component}\r\nEND:VCALENDAR\r\n"
    )
}

async fn object(server: &MockServer, file: &str, data: String) {
    Mock::given(method("GET"))
        .and(path(format!("{PERSONAL}{file}")))
        .and(header("authorization", "Basic YWxleDphcHAtdG9rZW4="))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"v1\"")
                .set_body_string(data),
        )
        .mount(server)
        .await;
}

fn get_args(calendar: &str, id: &str) -> GetArgs {
    GetArgs {
        calendar_id: calendar.into(),
        id: id.into(),
        timezone: None,
    }
}

fn new_event(calendar: &str) -> CreateEventArgs {
    CreateEventArgs {
        calendar_id: calendar.into(),
        summary: "Dentist".into(),
        start: "2026-12-01T09:30".into(),
        end: None,
        timezone: None,
        location: None,
        description: Some("line one\nBEGIN:VEVENT".into()),
        rrule: Some("FREQ=WEEKLY;COUNT=3".into()),
    }
}

#[tokio::test]
async fn calendars_outside_the_grant_read_as_missing_and_never_reach_rustical() {
    let server = MockServer::start().await;
    let cfg = config(&server);
    let grant = grant();
    for calendar in ["alex/hidden", "nobody/nothing", "../alex/personal", "alex"] {
        let err = events::get(&cfg, &grant, get_args(calendar, "x"))
            .await
            .unwrap_err();
        assert_eq!(err.message, format!("not found: calendar {calendar}"));
    }
    let listed = json(calendars::list(&grant).unwrap());
    assert_eq!(listed["calendars"].as_array().unwrap().len(), 2);
    assert_eq!(listed["calendars"][1]["tasks"], Value::Null);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn writes_need_write_access_for_that_kind_and_reads_need_the_kind() {
    let server = MockServer::start().await;
    let cfg = config(&server);
    let grant = grant();
    let err = events::create(&cfg, &grant, new_event("family/shared"))
        .await
        .unwrap_err();
    assert!(
        err.message
            .contains("write access to events is not granted")
    );
    let task = CreateTaskArgs {
        calendar_id: "alex/personal".into(),
        summary: "Groceries".into(),
        due: None,
        start: None,
        timezone: None,
        description: None,
        priority: None,
    };
    let err = tasks::create(&cfg, &grant, task).await.unwrap_err();
    assert!(err.message.contains("write access to tasks is not granted"));
    let err = tasks::get(&cfg, &grant, get_args("family/shared", "t"))
        .await
        .unwrap_err();
    assert!(
        err.message
            .contains("tasks are not granted for calendar family/shared")
    );
    let list = ListTasksArgs {
        calendar_ids: Some(vec!["family/shared".into()]),
        status: TaskStatus::Open,
        query: None,
        timezone: None,
        limit: None,
        cursor: None,
    };
    assert!(tasks::list(&cfg, &grant, list).await.is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_object_of_the_other_kind_is_not_found_and_never_deleted() {
    let server = MockServer::start().await;
    object(
        &server,
        "todo1.ics",
        ics("VTODO", "UID:todo1\r\nSUMMARY:Pay rent\r\n"),
    )
    .await;
    let cfg = config(&server);
    let grant = grant();
    let args = DeleteArgs {
        calendar_id: "alex/personal".into(),
        id: "todo1".into(),
        etag: None,
    };
    let err = delete(&cfg, &grant, args, crate::scope::EVENTS)
        .await
        .unwrap_err();
    assert_eq!(err.message, "not found: event todo1");
    let got = json(
        tasks::get(&cfg, &grant, get_args("alex/personal", "todo1"))
            .await
            .unwrap(),
    );
    assert_eq!(got["summary"], "Pay rent");
    assert_eq!(got["etag"], "\"v1\"");
    let methods = server.received_requests().await.unwrap();
    assert!(methods.iter().all(|r| r.method.as_str() == "GET"));
}

#[tokio::test]
async fn create_stores_a_zoned_event_with_escaped_text_and_no_overwrite() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(header("if-none-match", "*"))
        .and(body_string_contains(
            "DTSTART;TZID=America/Chicago:20261201T093000",
        ))
        .and(body_string_contains(
            "DTEND;TZID=America/Chicago:20261201T103000",
        ))
        .and(body_string_contains("DESCRIPTION:line one\\nBEGIN:VEVENT"))
        .and(body_string_contains("RRULE:FREQ=WEEKLY;COUNT=3"))
        .respond_with(ResponseTemplate::new(201).insert_header("etag", "\"new\""))
        .expect(1)
        .mount(&server)
        .await;
    let created = json(
        events::create(&config(&server), &grant(), new_event("alex/personal"))
            .await
            .unwrap(),
    );
    assert_eq!(created["start"], "2026-12-01T09:30:00-06:00");
    assert_eq!(created["timezone"], "America/Chicago");
    assert_eq!(created["etag"], "\"new\"");
    let mut bad = new_event("alex/personal");
    bad.rrule = Some("FREQ=MINUTELY".into());
    assert!(
        events::create(&config(&server), &grant(), bad)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn update_keeps_the_length_and_refuses_a_stale_etag() {
    let server = MockServer::start().await;
    let body = "UID:ev1\r\nDTSTART;TZID=America/Chicago:20261201T090000\r\nDTEND;TZID=America/Chicago:20261201T093000\r\nSUMMARY:Standup\r\nX-KEEP:yes\r\n";
    object(&server, "ev1.ics", ics("VEVENT", body)).await;
    Mock::given(method("PUT"))
        .and(header("if-match", "\"v1\""))
        .and(body_string_contains(
            "DTEND;TZID=America/Chicago:20261201T110000",
        ))
        .and(body_string_contains("X-KEEP:yes"))
        .and(body_string_contains("SEQUENCE:1"))
        .respond_with(ResponseTemplate::new(204).insert_header("etag", "\"v2\""))
        .expect(1)
        .mount(&server)
        .await;
    let args = |etag: &str| UpdateEventArgs {
        calendar_id: "alex/personal".into(),
        id: "ev1".into(),
        etag: Some(etag.into()),
        summary: None,
        start: Some("2026-12-01T10:30".into()),
        end: None,
        timezone: None,
        location: None,
        description: None,
        rrule: None,
    };
    let (cfg, grant) = (config(&server), grant());
    let err = events::update(&cfg, &grant, args("\"v0\""))
        .await
        .unwrap_err();
    assert!(err.message.contains("changed since it was read"));
    let updated = json(events::update(&cfg, &grant, args("v1")).await.unwrap());
    assert_eq!(updated["end"], "2026-12-01T11:00:00-06:00");
}

#[tokio::test]
async fn list_events_expands_in_range_sorts_pages_and_skips_foreign_hrefs() {
    let server = MockServer::start().await;
    let instance = |day: &str| {
        format!(
            "BEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID:202612{day}T150000Z\r\nDTSTART:202612{day}T150000Z\r\nDTEND:202612{day}T160000Z\r\nSUMMARY:Gym\r\nEND:VEVENT\r\n"
        )
    };
    let data = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//t//EN\r\n{}{}{}END:VCALENDAR\r\n",
        instance("03"),
        instance("01"),
        instance("02")
    );
    let multistatus = format!(
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:response><d:href>{PERSONAL}s.ics</d:href><d:propstat><d:prop><d:getetag>"e"</d:getetag><c:calendar-data>{data}</c:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/caldav/principal/other/x/s.ics</d:href><d:propstat><d:prop><c:calendar-data>{data}</c:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
</d:multistatus>"#
    );
    Mock::given(method("REPORT"))
        .and(path(PERSONAL))
        .and(header("depth", "1"))
        .and(body_string_contains(
            r#"<c:expand start="20261130T060000Z" end="20270101T060000Z"/>"#,
        ))
        .respond_with(ResponseTemplate::new(207).set_body_string(multistatus))
        .mount(&server)
        .await;
    let args = |cursor: Option<&str>| ListEventsArgs {
        start: "2026-12-01".into(),
        end: "2026-12-31".into(),
        calendar_ids: Some(vec!["alex/personal".into()]),
        query: Some("gym".into()),
        timezone: None,
        limit: None,
        cursor: cursor.map(str::to_owned),
    };
    let (cfg, grant) = (config(&server), grant());
    let first = json(events::list(&cfg, &grant, args(None)).await.unwrap());
    assert_eq!(first["total"], 3);
    assert_eq!(first["items"][0]["start"], "2026-12-01T09:00:00-06:00");
    assert_eq!(first["items"][1]["occurrence"], "2026-12-02T09:00:00-06:00");
    let second = json(events::list(&cfg, &grant, args(Some("2"))).await.unwrap());
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert!(second.get("next_cursor").is_none());
}

fn multistatus(objects: &[(&str, &str)]) -> String {
    let responses = objects.iter().map(|(file, data)| format!(
        r#"<d:response><d:href>{PERSONAL}{file}</d:href><d:propstat><d:prop><d:getetag>"e"</d:getetag><c:calendar-data>{data}</c:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#
    ));
    format!(
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{}</d:multistatus>"#,
        responses.collect::<String>()
    )
}

#[tokio::test]
async fn list_events_keeps_floating_and_all_day_events_that_utc_would_place_outside() {
    let server = MockServer::start().await;
    let floating = ics(
        "VEVENT",
        "UID:f\r\nDTSTART:20261124T020000\r\nDTEND:20261124T030000\r\nSUMMARY:Night\r\n",
    );
    let all_day = ics(
        "VEVENT",
        "UID:a\r\nDTSTART;VALUE=DATE:20261124\r\nDTEND;VALUE=DATE:20261125\r\nSUMMARY:Holiday\r\n",
    );
    let early = ics(
        "VEVENT",
        "UID:e\r\nDTSTART:20261123T100000\r\nDTEND:20261123T110000\r\nSUMMARY:Before\r\n",
    );
    let body = multistatus(&[("f.ics", &floating), ("a.ics", &all_day), ("e.ics", &early)]);
    // Each REPORT asks a day wider than the range on both sides.
    for (start, end) in [
        ("20261123T060000Z", "20261126T060000Z"),
        ("20261122T230000Z", "20261124T233000Z"),
    ] {
        Mock::given(method("REPORT"))
            .and(path(PERSONAL))
            .and(body_string_contains(format!(
                r#"<c:time-range start="{start}" end="{end}"/>"#
            )))
            .respond_with(ResponseTemplate::new(207).set_body_string(body.clone()))
            .expect(1)
            .mount(&server)
            .await;
    }
    let args = |start: &str, end: &str, timezone: Option<&str>| ListEventsArgs {
        start: start.into(),
        end: end.into(),
        calendar_ids: Some(vec!["alex/personal".into(), "alex/personal".into()]),
        query: None,
        timezone: timezone.map(str::to_owned),
        limit: None,
        cursor: None,
    };
    let (cfg, grant) = (config(&server), grant());
    let summaries = |listed: &Value| {
        let items = listed["items"].as_array().unwrap();
        items
            .iter()
            .map(|i| i["summary"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let chicago = json(
        events::list(&cfg, &grant, args("2026-11-24", "2026-11-25", None))
            .await
            .unwrap(),
    );
    assert_eq!(summaries(&chicago), ["Holiday", "Night"]);
    let berlin = args(
        "2026-11-24T00:00",
        "2026-11-24T00:30",
        Some("Europe/Berlin"),
    );
    let berlin = json(events::list(&cfg, &grant, berlin).await.unwrap());
    assert_eq!(summaries(&berlin), ["Holiday"]);
}

#[tokio::test]
async fn update_with_only_an_end_leaves_a_floating_or_foreign_start_as_stored() {
    let server = MockServer::start().await;
    let foreign = "UID:w\r\nDTSTART;TZID=W. Europe Standard Time:20261201T090000\r\nDTEND;TZID=W. Europe Standard Time:20261201T100000\r\nSUMMARY:Call\r\n";
    let floating = "UID:f\r\nDTSTART:20261202T090000\r\nDTEND:20261202T100000\r\nSUMMARY:Walk\r\n";
    object(&server, "w.ics", ics("VEVENT", foreign)).await;
    object(&server, "f.ics", ics("VEVENT", floating)).await;
    for (file, start, end) in [
        (
            "w.ics",
            "\r\nDTSTART;TZID=W. Europe Standard Time:20261201T090000\r\n",
            "\r\nDTEND;TZID=W. Europe Standard Time:20261201T110000\r\n",
        ),
        (
            "f.ics",
            "\r\nDTSTART:20261202T090000\r\n",
            "\r\nDTEND:20261202T120000\r\n",
        ),
    ] {
        Mock::given(method("PUT"))
            .and(path(format!("{PERSONAL}{file}")))
            .and(body_string_contains(start))
            .and(body_string_contains(end))
            .respond_with(ResponseTemplate::new(204).insert_header("etag", "\"v2\""))
            .expect(1)
            .mount(&server)
            .await;
    }
    let args = |id: &str, end: &str| UpdateEventArgs {
        calendar_id: "alex/personal".into(),
        id: id.into(),
        etag: None,
        summary: None,
        start: None,
        end: Some(end.into()),
        timezone: None,
        location: None,
        description: None,
        rrule: None,
    };
    let (cfg, grant) = (config(&server), grant());
    events::update(&cfg, &grant, args("w", "2026-12-01T11:00"))
        .await
        .unwrap();
    events::update(&cfg, &grant, args("f", "2026-12-02T12:00"))
        .await
        .unwrap();
    let err = events::update(&cfg, &grant, args("f", "2026-12-02T08:00"))
        .await
        .unwrap_err();
    assert_eq!(err.message, "end must be after start");
}
