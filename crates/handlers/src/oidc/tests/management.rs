use crate::oidc::{Discovery, Provider};
use crate::{
    App, Config, PublicClient, api,
    browser::{self, session},
    denial::Denial,
    manage, protocol,
    state::{Pending, Session},
};
use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::State,
    http::{HeaderMap, Request, StatusCode},
    response::Response,
    routing::get,
};
use mcp_identity::{Store, secret_hash, service_id, unix_time};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tower::ServiceExt;

const TOKEN: &str = "synthetic-browser-session";
const CALLBACK: &str = "http://127.0.0.1:5002/callback";

struct Fixture {
    app: App,
    store: Store,
    user: String,
    role: Arc<AtomicBool>,
    issuer: tokio::task::JoinHandle<()>,
    _dir: tempfile::TempDir,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.issuer.abort();
    }
}
impl Fixture {
    fn sign_in(&self) {
        self.app
            .edit(|state| {
                state.sessions.insert(
                    secret_hash(TOKEN),
                    Session {
                        owner: self.user.clone(),
                        subject: "person".into(),
                        csrf: "form-token".into(),
                        access: "local-fixture-access".into(),
                        expires: unix_time() + 600,
                    },
                );
                Ok(())
            })
            .unwrap();
    }
    fn pending(&self, id: &str) {
        self.app
            .edit(|state| {
                state.consents.insert(
                    id.to_owned(),
                    Pending {
                        resource: "https://mcp.example/mcp".into(),
                        browser: secret_hash("browser"),
                        client: "public-client".into(),
                        redirect: CALLBACK.into(),
                        state: String::new(),
                        scopes: vec!["time".into()],
                        offline: false,
                        challenge: "challenge".into(),
                        expires: unix_time() + 600,
                    },
                );
                Ok(())
            })
            .unwrap();
    }
}

/// A signed-in operator whose role a local UserInfo endpoint grants until `role` is cleared.
async fn fixture() -> Fixture {
    let enabled = Arc::new(AtomicBool::new(true));
    let issuer = Router::new()
        .route(
            "/userinfo",
            get(
                |State(role): State<Arc<AtomicBool>>, h: HeaderMap| async move {
                    assert_eq!(h["authorization"], "Bearer local-fixture-access");
                    let grants = if role.load(Ordering::Acquire) {
                        json!({"operator":{"example":"example"}})
                    } else {
                        json!({})
                    };
                    Json(json!({"sub":"person","urn:zitadel:iam:org:project:project:roles":grants}))
                },
            ),
        )
        .with_state(enabled.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = url::Url::parse(&format!(
        "http://{}/userinfo",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let task = tokio::spawn(async move {
        axum::serve(listener, issuer).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("project");
    std::fs::write(&data, "project").unwrap();
    let store = Store::open(&dir.path().join("identity.sqlite"))
        .await
        .unwrap();
    let scope = vec!["time".into()];
    store
        .seed_named(
            &service_id("another-owner"),
            "another key",
            "private-existing-key",
            &scope,
        )
        .await
        .unwrap();
    let mut app = App::new(
        store.clone(),
        Config {
            public_origin: "https://mcp.example".into(),
            issuer: "https://identity.example".into(),
            project_id_file: data.clone(),
            client_id_file: data.clone(),
            client_secret_file: data,
            operator_role: "operator".into(),
            clients: vec![PublicClient {
                id: "public-client".into(),
                name: "Test client".into(),
                redirect_uris: vec![CALLBACK.into()],
                rotate_refresh_tokens: true,
            }],
            scopes: scope,
            linkers: Default::default(),
        },
        Default::default(),
    )
    .unwrap();
    // Bypass network discovery only: the real UserInfo client must recheck the role on each request.
    let provider = &mut Arc::get_mut(&mut app.0).unwrap().oidc;
    assert!(Provider::endpoints_fixture(provider, url));
    let fixture = Fixture {
        app,
        store,
        user: service_id("fixture-owner"),
        role: enabled,
        issuer: task,
        _dir: dir,
    };
    fixture.sign_in();
    fixture
}

async fn text(response: Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 65536)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

#[tokio::test]
async fn operator_reads_and_writes_use_a_live_role_and_single_use_forms() {
    let fx = fixture().await;
    let (app, store, user, enabled) = (&fx.app, &fx.store, &fx.user, &fx.role);
    let token = TOKEN;
    let router = Router::new()
        .route("/api/manage/{area}", get(api::read))
        .route("/manage/{area}", axum::routing::post(manage::create))
        .with_state(app.clone());
    let cookie = format!("__Host-mcp-session={token}");
    let get_keys = || {
        Request::get("/api/manage/keys")
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap()
    };
    let res = router.clone().oneshot(get_keys()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["cache-control"], "no-store");
    let raw = to_bytes(res.into_body(), 65536).await.unwrap();
    let keys: mcp_wire_meta::Response<mcp_wire::KeysData> = serde_json::from_slice(&raw).unwrap();
    assert!(
        keys.data
            .keys
            .iter()
            .any(|k| k.credential.label == "another key")
    );
    assert!(
        !std::str::from_utf8(&raw)
            .unwrap()
            .contains("private-existing-key")
    );
    assert_eq!(keys.data.workspaces.len(), 1);
    let ws = &keys.data.workspaces[0].id;
    let body = format!(
        "csrf={}&request_id={}&workspace_id={ws}&label=Fixture&scope=time&duration=1d",
        keys.data.token.csrf, keys.data.token.request_id
    );
    let post = |origin: &str, body: &str| {
        Request::post("/manage/keys")
            .header("cookie", &cookie)
            .header("origin", origin)
            .header("content-type", "application/x-www-form-urlencoded")
            .header("accept", "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let cross = router
        .clone()
        .oneshot(post("https://different.example", &body))
        .await
        .unwrap();
    assert_eq!(cross.status(), StatusCode::FORBIDDEN);
    let res = router
        .clone()
        .oneshot(post("https://mcp.example", &body))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let issued: mcp_wire_meta::Response<mcp_wire::IssuedKey> =
        serde_json::from_slice(&to_bytes(res.into_body(), 4096).await.unwrap()).unwrap();
    let principal = store.authenticate(&issued.data.key).await.unwrap().unwrap();
    assert_eq!(&principal.user_id, user);
    assert_eq!(&principal.workspace_id, ws);
    assert_eq!(
        router
            .clone()
            .oneshot(post("https://mcp.example", &body))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    enabled.store(false, Ordering::Release);
    let denied = router.oneshot(get_keys()).await.unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let denial: Value =
        serde_json::from_slice(&to_bytes(denied.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(denial["error"]["code"], "forbidden");
    let mut hdr = HeaderMap::new();
    hdr.insert("cookie", cookie.parse().unwrap());
    assert!(session(app, &hdr).await.unwrap().is_none());
}

#[tokio::test]
async fn consent_post_needs_this_origin_and_each_refusal_says_why() {
    let fx = fixture().await;
    let router = Router::new()
        .route("/oauth/consent", get(protocol::show).post(protocol::decide))
        .route("/auth/oidc/callback", get(browser::callback))
        .with_state(fx.app.clone());
    let signed_in = format!("__Host-mcp-session={TOKEN}; __Host-mcp-consent-first=browser");
    let post = |origin: Option<&str>, cookie: &str| {
        let mut request = Request::post("/oauth/consent")
            .header("cookie", cookie)
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/x-www-form-urlencoded");
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        request
            .body(Body::from("csrf=form-token&request_id=first&decision=deny"))
            .unwrap()
    };
    fx.pending("first");
    let page = Request::get("/oauth/consent?request_id=first")
        .header("cookie", &signed_in)
        .body(Body::empty())
        .unwrap();
    let page = router.clone().oneshot(page).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    // Either a `no-referrer` header or the same meta tag makes a browser post `Origin: null`.
    assert_eq!(page.headers()["referrer-policy"], "same-origin");
    assert!(!text(page).await.contains("no-referrer"));

    for origin in [Some("null"), Some("https://other.example"), None] {
        let refused = router
            .clone()
            .oneshot(post(origin, &signed_in))
            .await
            .unwrap();
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert!(text(refused).await.contains(Denial::Submission.message()));
    }
    let anonymous = router
        .clone()
        .oneshot(post(
            Some("https://mcp.example"),
            "__Host-mcp-consent-first=browser",
        ))
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::FORBIDDEN);
    assert!(text(anonymous).await.contains(Denial::NoSession.message()));

    let decided = router
        .clone()
        .oneshot(post(Some("https://mcp.example"), &signed_in))
        .await
        .unwrap();
    assert_eq!(decided.status(), StatusCode::SEE_OTHER);
    assert_eq!(decided.headers()["referrer-policy"], "no-referrer");
    let location = decided.headers()["location"].to_str().unwrap();
    assert!(location.starts_with(&format!("{CALLBACK}?error=access_denied")));

    fx.pending("first");
    fx.role.store(false, Ordering::Release);
    let demoted = router
        .clone()
        .oneshot(post(Some("https://mcp.example"), &signed_in))
        .await
        .unwrap();
    assert_eq!(demoted.status(), StatusCode::FORBIDDEN);
    assert!(text(demoted).await.contains(Denial::NotOperator.message()));

    for (query, cookie) in [
        ("state=s&code=c&iss=https://other.example", "a=b"),
        ("state=s&code=c", "__Host-mcp-login=unknown"),
    ] {
        let request = Request::get(format!("/auth/oidc/callback?{query}"))
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap();
        let failed = router.clone().oneshot(request).await.unwrap();
        assert_eq!(failed.status(), StatusCode::FORBIDDEN);
        assert!(
            text(failed)
                .await
                .contains(Denial::SignInExchange.message())
        );
    }
}

#[tokio::test]
async fn a_refused_consent_form_keeps_its_request_and_parallel_requests_coexist() {
    let fx = fixture().await;
    let router = Router::new()
        .route("/oauth/consent", get(protocol::show).post(protocol::decide))
        .with_state(fx.app.clone());
    fx.pending("first");
    fx.pending("second");
    let cookies = format!(
        "__Host-mcp-session={TOKEN}; __Host-mcp-consent-first=browser; __Host-mcp-consent-second=browser"
    );
    let post = |form: String| {
        Request::post("/oauth/consent")
            .header("cookie", cookies.as_str())
            .header("origin", "https://mcp.example")
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(form))
            .unwrap()
    };
    let no_scope = "csrf=form-token&request_id=first&decision=allow&workspace_id=w&duration=1d";
    let refused = router.clone().oneshot(post(no_scope.into())).await.unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    for id in ["second", "first"] {
        let form = format!("csrf=form-token&request_id={id}&decision=deny");
        let decided = router.clone().oneshot(post(form)).await.unwrap();
        assert_eq!(decided.status(), StatusCode::SEE_OTHER, "{id}");
        let location = decided.headers()["location"].to_str().unwrap();
        assert!(location.starts_with(&format!("{CALLBACK}?error=access_denied")));
    }
}

impl Provider {
    fn endpoints_fixture(&self, url: url::Url) -> bool {
        self.discovery
            .set(Discovery {
                issuer: "https://identity.example".into(),
                authorization_endpoint: url.clone(),
                token_endpoint: url.clone(),
                userinfo_endpoint: url.clone(),
                jwks_uri: url,
            })
            .is_ok()
    }
}
