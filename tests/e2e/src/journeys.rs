use crate::{fixture::Fixture, webdriver::Browser};
use anyhow::{Result, ensure};
use serde_json::Value;

/// True when every grid cell spans its row and each level sits on the name's first line,
/// and the account line centres its text and button.
const GRID_ALIGNED: &str = r#"
    const mid = r => (r.top + r.bottom) / 2;
    const line = e => { const r = document.createRange(); r.selectNodeContents(e); return r.getClientRects()[0]; };
    const near = (a, b) => Math.abs(a - b) <= 2;
    const rows = [...document.querySelectorAll('.grid tbody tr')];
    return rows.length > 0 && rows.every(tr => {
        const row = tr.getBoundingClientRect(), [name, ...levels] = tr.cells, at = mid(line(name));
        return [...tr.cells].every(c => { const b = c.getBoundingClientRect(); return near(b.top, row.top) && near(b.bottom, row.bottom); })
            && levels.every(c => { const s = c.querySelector('select'); return near(s ? mid(s.getBoundingClientRect()) : mid(line(c)), at); });
    }) && [...document.querySelectorAll('.account')].every(p => {
        const [text, control] = p.children;
        return near(mid(text.getBoundingClientRect()), mid(control.getBoundingClientRect()));
    });
"#;

#[tokio::test]
#[ignore = "requires the packaged production WASM and Chrome"]
async fn desktop_key_creation_is_one_time_and_keyboard_accessible() -> Result<()> {
    let f = Fixture::start().await?;
    let b = Browser::open(1280).await?;
    b.visit(&format!("{}/manage/keys", f.base)).await?;
    b.until("return document.querySelector('h1')?.textContent === 'API keys'")
        .await?;
    b.until("return !document.querySelector('#boot')").await?;
    b.js("document.querySelector('details.create summary').focus()")
        .await?;
    b.keys(&["\u{e007}"]).await?;
    b.until("return document.querySelector('details.create').open")
        .await?;
    b.js("document.querySelector('input[name=label]').value='Browser fixture'; document.querySelector('input[value=time]').click(); const f=document.querySelector('details.create form'); f.requestSubmit(); f.requestSubmit();").await?;
    b.until("return document.querySelector('#issued')?.value === 'fixture-display-value'")
        .await?;
    ensure!(
        f.submissions.lock().unwrap().len() == 1,
        "duplicate key request"
    );
    b.visit(&format!("{}/manage/grants", f.base)).await?;
    b.until("return document.querySelector('h1')?.textContent === 'OAuth grants'")
        .await?;
    ensure!(b.js("return !document.body.innerText.includes('fixture-display-value') && !JSON.stringify(localStorage).includes('fixture-display-value')").await?==Value::Bool(true));
    b.close().await
}
#[tokio::test]
#[ignore = "requires the packaged production WASM and Chrome"]
async fn phone_workspaces_logs_and_consent_preserve_form_choices() -> Result<()> {
    let f = Fixture::start().await?;
    let b = Browser::open(320).await?;
    for (path, heading) in [
        ("/manage/workspaces", "Workspaces"),
        ("/manage/logs", "Logs"),
        ("/oauth/consent", "Authorize MCP access"),
    ] {
        b.visit(&format!("{}{path}", f.base)).await?;
        b.until(&format!(
            "return document.querySelector('h1')?.textContent === '{heading}'"
        ))
        .await?;
        ensure!(
            b.js("return document.documentElement.scrollWidth <= innerWidth")
                .await?
                == true,
            "page overflows at 320 CSS pixels"
        );
    }
    ensure!(
        b.js("return document.querySelectorAll('input[name=scope]:checked').length")
            .await?
            == 2
    );
    b.js("document.querySelector('input[value=memory]').click(); document.querySelector('select[name=duration]').value='1d'; document.querySelector('button[value=allow]').focus();").await?;
    b.keys(&["\u{e007}"]).await?;
    b.until("return document.body.textContent.includes('Decision recorded')")
        .await?;
    {
        let events = f.submissions.lock().unwrap();
        ensure!(events.len() == 1 && events[0].0 == "/oauth/consent");
        let params = url::form_urlencoded::parse(events[0].1.as_bytes()).collect::<Vec<_>>();
        for pair in [
            ("decision", "allow"),
            ("workspace_id", "default1"),
            ("duration", "1d"),
            ("scope", "time"),
            ("request_id", "synthetic-once"),
        ] {
            ensure!(
                params.iter().any(|(k, v)| k == pair.0 && v == pair.1),
                "consent submission lacks {}={}: {params:?}",
                pair.0,
                pair.1
            );
        }
        ensure!(!params.iter().any(|(k, v)| k == "scope" && v == "memory"));
    }
    b.close().await
}

#[tokio::test]
#[ignore = "requires the packaged production WASM and Chrome"]
async fn phone_linked_consent_waits_for_a_choice_and_posts_the_chosen_levels() -> Result<()> {
    let f = Fixture::with_links().await?;
    let b = Browser::open(320).await?;
    b.visit(&format!("{}/oauth/consent", f.base)).await?;
    b.until("return document.querySelector('h1')?.textContent === 'Authorize MCP access'")
        .await?;
    let disabled = "return document.querySelector('button[value=allow]').disabled";
    ensure!(
        b.js("return [...document.querySelectorAll('input[name=scope]:checked')].map(i => i.value).join()")
            .await?
            == "time",
        "a linked scope must start unchecked"
    );
    b.js("document.querySelector('input[value=rustical]').click()")
        .await?;
    b.until(disabled).await?;
    b.js("[...document.querySelectorAll('button')].find(x => x.textContent === 'Connect rustical').click()")
        .await?;
    b.until("return document.querySelector('a[href=\"https://approve.example/flow\"]')?.textContent === 'Approve in rustical'")
        .await?;
    b.until("return document.querySelectorAll('select[name=\"access.rustical\"]').length === 3")
        .await?;
    ensure!(b.js(disabled).await? == true, "Allow needs a chosen level");
    ensure!(
        b.js("return [...document.querySelector('select[aria-label=\"Family events\"]').options].map(o => o.value).join()")
            .await?
            == "1.events.none,1.events.read",
        "a read-only calendar offers no write"
    );
    ensure!(
        b.js("return document.querySelector('.link').textContent.includes('app token \"MCP server 0a1b2c3d\" until you delete it there')")
            .await?
            == true,
        "the page names the upstream app token"
    );
    ensure!(
        b.js("return document.documentElement.scrollWidth <= innerWidth")
            .await?
            == true,
        "the grid overflows at 320 CSS pixels"
    );
    ensure!(
        b.js(GRID_ALIGNED).await? == true,
        "grid cells and the account line must share their row's line"
    );
    b.js("document.querySelector('select[name=duration]').value='1d'; for (const [label, value] of [['Personal events', '0.events.write'], ['Family events', '1.events.read']]) { const s = document.querySelector(`select[aria-label=\"${label}\"]`); s.value = value; s.dispatchEvent(new Event('change', {bubbles: true})); }")
        .await?;
    b.until("return !document.querySelector('button[value=allow]').disabled")
        .await?;
    b.js("document.querySelector('button[value=allow]').focus()")
        .await?;
    b.keys(&["\u{e007}"]).await?;
    b.until("return document.body.textContent.includes('Decision recorded')")
        .await?;
    let body = {
        let events = f.submissions.lock().unwrap();
        ensure!(events.len() == 2 && events[0].0 == "/manage/links/rustical");
        ensure!(events[1].0 == "/oauth/consent");
        events[1].1.clone()
    };
    let params = url::form_urlencoded::parse(body.as_bytes()).collect::<Vec<_>>();
    let mut chosen = params
        .iter()
        .filter(|(k, _)| k == "access.rustical")
        .map(|(_, v)| &**v)
        .collect::<Vec<_>>();
    chosen.sort_unstable();
    ensure!(
        chosen == ["0.events.write", "0.tasks.none", "1.events.read"],
        "chosen levels: {chosen:?}"
    );
    for pair in [
        ("decision", "allow"),
        ("duration", "1d"),
        ("scope", "time"),
        ("scope", "rustical"),
        ("link.rustical", "link1"),
    ] {
        ensure!(
            params.iter().any(|(k, v)| k == pair.0 && v == pair.1),
            "linked consent lacks {}={}: {params:?}",
            pair.0,
            pair.1
        );
    }
    b.close().await
}

#[tokio::test]
#[ignore = "requires the packaged production WASM and Chrome"]
async fn monitoring_is_off_unless_enabled_and_sends_causes_without_credentials() -> Result<()> {
    let off = Fixture::start().await?;
    let b = Browser::open(1280).await?;
    b.visit(&format!("{}/manage/logs", off.base)).await?;
    b.until("return document.querySelector('h1')?.textContent === 'Logs'")
        .await?;
    ensure!(
        b.js("return !document.querySelector('script[src*=openobserve-rum]')")
            .await?
            == true
    );
    let f = Fixture::with_monitoring(true).await?;
    b.visit(&format!("{}/manage/keys", f.base)).await?;
    b.until("return !!window.fixtureOptions").await?;
    ensure!(b.js(r#"
        const c = window.fixtureOptions;
        return c.sessionReplaySampleRate === 0 && c.site === location.host && c.service === 'mcp-management'
          && c.trackingConsent === 'not-granted' && c.propagateTraceBaggage === false
          && JSON.stringify(fixtureCalls.slice(0, 2)) === JSON.stringify([['user', '01234567-89ab-cdef-0123-456789abcdef'], ['consent', 'granted']]);
        "#).await? == true, "monitoring did not start for the signed-in operator");
    // Dispatched rather than thrown: a script injected by WebDriver reaches onerror as "Script error.".
    b.js(r#"
        const error = new Error('render failed for /api/manage/keys?id_token=synthetic-secret-0123 in ws1');
        window.dispatchEvent(new ErrorEvent('error', { error, message: error.message }));
        return true;
        "#).await?;
    b.until("return fixtureSent.some(e => e.error.message.startsWith('render failed'))")
        .await?;
    ensure!(b.js(r#"
        const secret = 'synthetic-secret-0123';
        const uncaught = fixtureSent.find(e => e.error.message.startsWith('render failed'));
        const c = window.fixtureOptions;
        const body = '{"error":{"code":"unavailable","message":"database busy"},"csrf":"'+secret+'"}';
        const error = {type:'error', view:{url:location.origin+'/manage/keys?cursor=c42&access_token='+secret},
          error:{source:'custom', message:'POST /manage/keys returned 503: Bearer '+secret, stack:'at mcpk_'+secret},
          context:{error_kind:'server', http_status:503, http_method:'POST', url:'/manage/keys', server_error:body}};
        const resource = {type:'resource', view:{url:location.origin+'/manage/keys'},
          resource:{type:'fetch', status_code:500, url:'/api/manage/keys?id_token='+secret}};
        const caused = {type:'error', view:{url:location.origin+'/manage/keys'}, context:{},
          error:{source:'source', type:'Error', message:'load failed', causes:[{message:'token='+secret, stack:''}]}};
        const kept = c.beforeSend(error) && c.beforeSend(resource) && c.beforeSend(caused) === false;
        const sent = JSON.stringify([uncaught, error, resource]);
        return kept && !sent.includes(secret)
          && uncaught.error.message === 'render failed for /api/manage/keys?id_token=[redacted] in ws1'
          && error.view.url.includes('cursor=c42') && error.context.server_error.includes('database busy')
          && error.error.message.startsWith('POST /manage/keys returned 503')
          && error.context.http_status === 503 && error.context.route === '/manage/keys';
        "#).await? == true, "an event lost its cause or kept a credential");
    b.until(
        "return fixtureCalls.some(call => call[0] === 'error' && call[2].rum_reemitted === true)",
    )
    .await?;
    ensure!(b.js(r#"
        const [, message, context] = fixtureCalls.find(call => call[0] === 'error' && call[2].rum_reemitted === true);
        return message === 'load failed' && context.causes[0].message === 'token=[redacted]';
        "#).await? == true, "an error with a credential in its causes was not re-sent redacted");
    b.close().await
}
