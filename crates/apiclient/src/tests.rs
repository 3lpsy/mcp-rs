use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use mcp_wire::{
    AuditOutcome, AuditRow, ConsentData, FormToken, GrantsData, IssuedKey, KeysData, LinkData,
    LinkStarted, LogsData, RumConfigData, WorkspacesData,
};
use mcp_wire_meta::{ApiError, ErrorCode, ErrorResponse, Response};

use crate::{
    Action, ApiClient, ApiClientError, ApiFailure, ApiRequest, ApiResponse, HttpTransport, Method,
    Transport,
};

#[derive(Debug, PartialEq, Eq)]
struct RecordedFailure {
    kind: String,
    summary: String,
    url: String,
    status: Option<u16>,
    body: Option<String>,
}

struct MockTransport {
    replies: Mutex<VecDeque<Result<ApiResponse, ApiClientError>>>,
    requests: Mutex<Vec<ApiRequest>>,
    reports: Mutex<Vec<RecordedFailure>>,
}

impl MockTransport {
    fn from_replies(replies: Vec<Result<ApiResponse, ApiClientError>>) -> ApiClient<Self> {
        ApiClient::new(Self {
            replies: Mutex::new(replies.into()),
            requests: Mutex::new(Vec::new()),
            reports: Mutex::new(Vec::new()),
        })
    }

    fn json<T: serde::Serialize>(status: u16, value: &T) -> Result<ApiResponse, ApiClientError> {
        Ok(ApiResponse {
            status,
            body: serde_json::to_string(value).unwrap(),
        })
    }
}

impl Transport for MockTransport {
    async fn send(&self, request: ApiRequest) -> Result<ApiResponse, ApiClientError> {
        self.requests.lock().unwrap().push(request);
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("mock transport had no queued reply")
    }

    fn report(&self, failure: &ApiFailure<'_>) {
        self.reports.lock().unwrap().push(RecordedFailure {
            kind: failure.kind().to_owned(),
            summary: failure.summary(),
            url: failure.url(),
            status: failure.error.status(),
            body: failure.body.map(str::to_owned),
        });
    }
}

fn expect_err<T>(result: Result<T, ApiClientError>) -> ApiClientError {
    match result {
        Ok(_) => panic!("expected Err, got Ok"),
        Err(error) => error,
    }
}

fn sample_token() -> FormToken {
    FormToken {
        csrf: "csrf-1".into(),
        request_id: "req-1".into(),
    }
}

#[tokio::test]
async fn reads_decode_envelopes_and_forward_validated_queries() {
    let client = MockTransport::from_replies(vec![
        MockTransport::json(
            200,
            &Response::paged(
                KeysData {
                    keys: vec![],
                    scopes: vec!["time".into()],
                    linked: vec![],
                    workspaces: vec![],
                    token: sample_token(),
                    now: 100,
                },
                Some("next-1".into()),
            ),
        ),
        MockTransport::json(
            200,
            &Response::new(GrantsData {
                grants: vec![],
                csrf: "csrf-1".into(),
                now: 100,
            }),
        ),
        MockTransport::json(
            200,
            &Response::new(WorkspacesData {
                workspaces: vec![],
                token: sample_token(),
            }),
        ),
        MockTransport::json(
            200,
            &Response::paged(
                LogsData {
                    rows: vec![AuditRow {
                        at: 42,
                        operation: "read_clock".into(),
                        outcome: AuditOutcome::Allowed,
                        owner: None,
                        workspace: None,
                        credential: None,
                    }],
                },
                Some("99".into()),
            ),
        ),
        MockTransport::json(
            200,
            &Response::new(ConsentData {
                client_id: "cli-1".into(),
                client_name: Some("Demo".into()),
                scopes: vec!["time".into()],
                linked: vec![],
                workspaces: vec![],
                token: sample_token(),
            }),
        ),
        MockTransport::json(200, &Response::new(RumConfigData::default())),
    ]);

    let keys = client.keys(Some("ws_1"), Some("c=1")).await.unwrap();
    assert_eq!(keys.meta.next_cursor.as_deref(), Some("next-1"));
    assert_eq!(keys.data.scopes, ["time"]);

    let grants = client.grants(Some("ws_1"), None).await.unwrap();
    assert_eq!(grants.data.csrf, "csrf-1");

    let workspaces = client.workspaces(None).await.unwrap();
    assert!(workspaces.data.workspaces.is_empty());

    let logs = client.logs(Some("42")).await.unwrap();
    assert_eq!(logs.data.rows.len(), 1);
    assert_eq!(logs.meta.next_cursor.as_deref(), Some("99"));

    let consent = client.consent(Some("req_9"), None).await.unwrap();
    assert_eq!(consent.data.client_id, "cli-1");

    let rum = client.rum().await.unwrap();
    assert!(!rum.enabled);

    let sent = client.transport.requests.lock().unwrap();
    assert_eq!(sent[0].path, "/api/manage/keys");
    assert_eq!(
        sent[0].query.as_deref(),
        Some("workspace_id=ws_1&cursor=c%3D1")
    );
    assert_eq!(sent[1].path, "/api/manage/grants");
    assert_eq!(sent[1].query.as_deref(), Some("workspace_id=ws_1"));
    assert_eq!(sent[2].path, "/api/manage/workspaces");
    assert_eq!(sent[3].query.as_deref(), Some("cursor=42"));
    assert_eq!(sent[4].path, "/api/manage/consent");
    assert_eq!(sent[4].query.as_deref(), Some("request_id=req_9"));
    assert_eq!(sent[5].path, "/api/manage/rum");
}

#[tokio::test]
async fn submit_handles_issued_key_and_unit_actions() {
    let client = MockTransport::from_replies(vec![
        MockTransport::json(
            200,
            &Response::new(IssuedKey {
                label: "CI".into(),
                key: "secret-once".into(),
            }),
        ),
        MockTransport::json(200, &Response::new(())),
        Ok(ApiResponse {
            status: 200,
            body: r#"{"data":{},"meta":{}}"#.into(),
        }),
    ]);

    let created = client
        .submit(
            &Action::CreateKey,
            vec![("csrf".into(), "c1".into()), ("label".into(), "CI".into())],
        )
        .await
        .unwrap();
    assert!(
        created
            == Some(IssuedKey {
                label: "CI".into(),
                key: "secret-once".into()
            })
    );

    assert!(
        client
            .submit(
                &Action::RevokeKey("key_1".into()),
                vec![("csrf".into(), "c1".into())]
            )
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        client
            .submit(
                &Action::Archive("ws_1".into()),
                vec![("csrf".into(), "c1".into())]
            )
            .await
            .unwrap()
            .is_none()
    );

    let sent = client.transport.requests.lock().unwrap();
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(
        sent[0].content_type,
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(sent[1].path, "/manage/keys/key_1/revoke");
    assert_eq!(sent[1].route, "/manage/keys/{id}/revoke");
    assert_eq!(sent[2].path, "/manage/workspaces/ws_1/archive");
    assert_eq!(sent[2].route, "/manage/workspaces/{id}/archive");
}

#[tokio::test]
async fn failures_map_user_messages_and_report_redacted_routes() {
    let body = serde_json::to_string(&ErrorResponse {
        error: ApiError {
            code: ErrorCode::Forbidden,
            message: "Workspace ws1 is archived".into(),
        },
    })
    .unwrap();
    let client = MockTransport::from_replies(vec![
        Ok(ApiResponse {
            status: 403,
            body: body.clone(),
        }),
        Ok(ApiResponse {
            status: 401,
            body: "unauthorized".into(),
        }),
        Ok(ApiResponse {
            status: 200,
            body: "<html>sign in</html>".into(),
        }),
        Err(ApiClientError::Transport("no answer within 20 s".into())),
    ]);

    let forbidden = expect_err(client.submit(&Action::Archive("ws_1".into()), vec![]).await);
    assert_eq!(forbidden.status(), Some(403));
    assert_eq!(
        forbidden.user_message(),
        "You do not have access to this action."
    );

    let session = expect_err(client.logs(None).await);
    assert_eq!(session.status(), Some(401));
    assert_eq!(
        session.user_message(),
        "Your session expired. Sign in again."
    );

    let decode = expect_err(client.workspaces(None).await);
    assert!(matches!(decode, ApiClientError::Decode(_)));
    assert!(decode.user_message().contains("did not confirm"));

    let timeout = expect_err(client.rum().await);
    assert!(matches!(timeout, ApiClientError::Transport(_)));

    let reports = client.transport.reports.lock().unwrap();
    assert_eq!(reports.len(), 4);
    assert_eq!(reports[0].kind, "server");
    assert_eq!(
        reports[0].summary,
        "POST /manage/workspaces/{id}/archive returned 403: Workspace ws1 is archived"
    );
    assert_eq!(reports[0].url, "/manage/workspaces/ws_1/archive");
    assert_eq!(reports[0].status, Some(403));
    assert_eq!(reports[0].body.as_deref(), Some(body.as_str()));
    assert_eq!(reports[2].kind, "local");
    assert_eq!(reports[3].kind, "transport");
}

#[tokio::test]
async fn unsafe_identifiers_and_non_https_links_are_rejected() {
    let client = MockTransport::from_replies(vec![MockTransport::json(
        200,
        &Response::new(LinkStarted {
            link_id: "link1".into(),
            login_url: "http://insecure.example/flow".into(),
        }),
    )]);

    assert!(matches!(
        client.keys(Some("../etc"), None).await,
        Err(ApiClientError::Request(_))
    ));
    assert!(matches!(
        client
            .submit(&Action::RevokeKey("../x".into()), vec![])
            .await,
        Err(ApiClientError::Request(_))
    ));
    assert!(matches!(
        client.start_link("BAD!", "csrf").await,
        Err(ApiClientError::Request(_))
    ));
    // None of the local validation failures sent an HTTP request.
    assert!(client.transport.requests.lock().unwrap().is_empty());

    let insecure = expect_err(client.start_link("rustical", "csrf").await);
    assert!(matches!(insecure, ApiClientError::Decode(_)));
    assert_eq!(client.transport.reports.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn await_link_polls_until_account_is_present_or_expires() {
    let pending = LinkData {
        backend: "rustical".into(),
        credential_name: "MCP server 01".into(),
        account: None,
        offers: vec![],
    };
    let ready = LinkData {
        account: Some("alex".into()),
        ..pending.clone()
    };
    let client = MockTransport::from_replies(vec![
        MockTransport::json(200, &Response::new(pending.clone())),
        MockTransport::json(200, &Response::new(ready.clone())),
        MockTransport::json(200, &Response::new(pending)),
    ]);

    let done = client
        .await_link_with("link1", 5, || async {})
        .await
        .unwrap();
    assert_eq!(done.account.as_deref(), Some("alex"));

    let expired = expect_err(client.await_link_with("link1", 1, || async {}).await);
    assert_eq!(expired, ApiClientError::Expired);
    assert!(expired.user_message().contains("expired"));
}

#[tokio::test]
async fn native_http_transport_sends_accept_header_and_does_not_follow_redirects() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let app = Router::new().fallback(move |request: Request| {
        let record = record.clone();
        async move {
            let accept = request
                .headers()
                .get("accept")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("-")
                .to_owned();
            record
                .lock()
                .unwrap()
                .push(format!("{} {} {accept}", request.method(), request.uri()));
            if request.uri().path() == "/api/manage/rum" {
                (
                    StatusCode::OK,
                    r#"{"data":{"enabled":false},"meta":{}}"#.to_owned(),
                )
            } else {
                (StatusCode::FOUND, String::new())
            }
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}/", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await });

    let client = ApiClient::new(HttpTransport::new(&origin).unwrap());
    assert!(!client.rum().await.unwrap().enabled);
    let redirect = expect_err(client.logs(None).await);
    server.abort();

    assert_eq!(redirect.status(), Some(302));
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "GET /api/manage/rum application/json",
            "GET /api/manage/logs application/json",
        ]
    );
}
