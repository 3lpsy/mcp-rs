use super::RusticalLinker;
use crate::{dav::Dav, server::Config};
use mcp_grants::{Access, Linked, Linker};
use std::sync::Arc;
use wiremock::matchers::{body_string, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn linker(server: &MockServer) -> RusticalLinker {
    RusticalLinker(Arc::new(Config {
        dav: Dav::new(
            server.uri().parse().unwrap(),
            mcp_transport_client::http_client(),
            1 << 20,
        ),
        default_timezone: "UTC".into(),
        max_results: 10,
        max_range_days: 10,
    }))
}

#[tokio::test]
async fn the_flow_accepts_only_this_origin_and_returns_the_approved_account() {
    let server = MockServer::start().await;
    let origin = server.uri();
    Mock::given(method("POST"))
        .and(path("/index.php/login/v2"))
        .and(header("user-agent", "MCP server 0a1b2c3d"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "login": format!("{origin}/index.php/login/v2/flow/f-1"),
            "poll": {"token": "t-1", "endpoint": "https://elsewhere.example/poll"}
        })))
        .mount(&server)
        .await;
    let poll = || {
        Mock::given(method("POST"))
            .and(path("/index.php/login/v2/poll/f-1"))
            .and(body_string("token=t-1"))
    };
    poll()
        .respond_with(ResponseTemplate::new(404))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    poll()
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "server": origin, "loginName": "alex", "appPassword": "minted"
        })))
        .mount(&server)
        .await;
    let linker = linker(&server);
    let begun = linker.begin("MCP server 0a1b2c3d").await.unwrap();
    assert_eq!(
        begun.login_url,
        format!("{origin}/index.php/login/v2/flow/f-1")
    );
    assert!(linker.poll(&begun.state).await.unwrap().is_none());
    let linked = linker.poll(&begun.state).await.unwrap().unwrap();
    assert_eq!(
        (linked.account.as_str(), linked.secret()),
        ("alex", "minted")
    );
    assert!(linker.poll("../x:t").await.is_err());
}

#[tokio::test]
async fn a_login_page_on_another_origin_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/index.php/login/v2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "login": "https://phish.example/index.php/login/v2/flow/f-1",
            "poll": {"token": "t-1", "endpoint": "x"}
        })))
        .mount(&server)
        .await;
    assert!(linker(&server).begin("MCP server 0a1b2c3d").await.is_err());
}

#[tokio::test]
async fn discovery_offers_owned_and_group_calendars_with_their_ceilings() {
    let server = MockServer::start().await;
    let auth = || header("authorization", "Basic YWxleDptaW50ZWQ=");
    Mock::given(method("PROPFIND"))
        .and(path("/caldav/principal/alex/"))
        .and(header("depth", "0"))
        .and(auth())
        .respond_with(ResponseTemplate::new(207).set_body_string(r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:response><d:href>/caldav/principal/alex/</d:href><d:propstat><d:prop><c:calendar-home-set><d:href>/caldav/principal/alex/</d:href><d:href>/caldav/principal/family/</d:href><d:href>https://elsewhere.example/caldav/principal/x/</d:href></c:calendar-home-set></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#))
        .mount(&server)
        .await;
    let calendar = |href: &str, name: &str, types: &str, comps: &str, privilege: &str| {
        format!(
            r#"<d:response><d:href>{href}</d:href><d:propstat><d:prop><d:displayname>{name}</d:displayname><d:resourcetype>{types}</d:resourcetype><c:supported-calendar-component-set>{comps}</c:supported-calendar-component-set><d:current-user-privilege-set><d:privilege>{privilege}</d:privilege></d:current-user-privilege-set></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#
        )
    };
    let both = r#"<c:comp name="VEVENT"/><c:comp name="VTODO"/>"#;
    let wrap = |body: String| {
        format!(
            r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{body}</d:multistatus>"#
        )
    };
    let own = [
        calendar(
            "/caldav/principal/alex/",
            "Alex",
            "<d:principal/>",
            "",
            "<d:read/>",
        ),
        calendar(
            "/caldav/principal/alex/personal/",
            "Personal",
            "<d:collection/><c:calendar/>",
            both,
            "<d:all/>",
        ),
        calendar(
            "/caldav/principal/alex/_birthdays_x/",
            "Birthdays",
            "<d:collection/><c:calendar/>",
            r#"<c:comp name="VEVENT"/>"#,
            "<d:read/>",
        ),
        calendar(
            "/caldav/principal/alex/holidays/",
            "Holidays",
            "<d:collection/><c:calendar/><d:subscribed/>",
            both,
            "<d:read/>",
        ),
    ];
    let family = [
        calendar(
            "/caldav/principal/family/",
            "Family",
            "<d:principal/>",
            "",
            "<d:read/>",
        ),
        calendar(
            "/caldav/principal/family/chores/",
            "Chores",
            "<d:collection/><c:calendar/>",
            r#"<c:comp name="VTODO"/>"#,
            "<d:write-content/>",
        ),
    ];
    for (home, body) in [
        ("/caldav/principal/alex/", own.concat()),
        ("/caldav/principal/family/", family.concat()),
    ] {
        Mock::given(method("PROPFIND"))
            .and(path(home))
            .and(header("depth", "1"))
            .respond_with(ResponseTemplate::new(207).set_body_string(wrap(body)))
            .mount(&server)
            .await;
    }
    let linked = Linked::new("alex", "minted").unwrap();
    let offers = linker(&server).offers(&linked).await.unwrap();
    let summary = offers
        .iter()
        .map(|o| {
            (
                o.id.as_str(),
                o.owner.as_deref(),
                o.kinds.get("events").copied(),
                o.kinds.get("tasks").copied(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        summary,
        [
            ("alex/_birthdays_x", None, Some(Access::Read), None),
            (
                "alex/personal",
                None,
                Some(Access::Write),
                Some(Access::Write)
            ),
            ("family/chores", Some("Family"), None, Some(Access::Write)),
        ]
    );
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|r| r.url.host_str() != Some("elsewhere.example"))
    );
}
