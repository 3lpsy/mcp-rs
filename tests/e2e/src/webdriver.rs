use crate::driver::ChromeDriver;
use anyhow::{Context, Result, ensure};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{Instant, sleep};

pub struct Browser {
    client: Client,
    session: String,
    _driver: ChromeDriver,
    _profile: tempfile::TempDir,
}
impl Browser {
    pub async fn open(width: u32) -> Result<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let driver = ChromeDriver::start()?;
        let profile = tempfile::tempdir()?;
        let mut chrome = json!({
            "args": [
                "--headless=new",
                "--no-sandbox",
                "--disable-dev-shm-usage",
                "--disable-background-networking",
                "--disable-component-update",
                "--no-first-run",
                "--disable-default-apps",
                "--disable-sync",
                "--proxy-server=http://127.0.0.1:9",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]",
                "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1",
                format!("--user-data-dir={}", profile.path().display()),
                format!("--window-size={width},850"),
            ],
        });
        if let Ok(binary) = std::env::var("CHROME_BIN") {
            chrome["binary"] = binary.into();
        }
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(15))
            .build()?;
        let capabilities = json!({
            "capabilities": {"alwaysMatch": {"browserName": "chrome", "goog:chromeOptions": chrome}},
        });
        let response = client
            .post(format!("{}/session", driver.url()))
            .json(&capabilities)
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?;
        let id = response
            .pointer("/value/sessionId")
            .and_then(Value::as_str)
            .context("Chrome session missing")?;
        let session = format!("{}/session/{id}", driver.url());
        let browser = Self {
            client,
            session,
            _driver: driver,
            _profile: profile,
        };
        let viewport = json!({
            "cmd": "Emulation.setDeviceMetricsOverride",
            "params": {"width": width, "height": 850, "deviceScaleFactor": 1, "mobile": width < 600},
        });
        browser.post("/goog/cdp/execute", viewport).await?;
        Ok(browser)
    }
    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        let r = self
            .client
            .post(format!("{}{path}", self.session))
            .json(&body)
            .send()
            .await?;
        ensure!(
            r.status().is_success(),
            "WebDriver command {path} failed with {}",
            r.status()
        );
        Ok(r.json::<Value>().await?["value"].take())
    }
    pub async fn visit(&self, url: &str) -> Result<()> {
        self.post("/url", json!({"url":url})).await?;
        Ok(())
    }
    pub async fn js(&self, source: &str) -> Result<Value> {
        self.post("/execute/sync", json!({"script":source,"args":[]}))
            .await
    }
    pub async fn until(&self, condition: &str) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if self.js(condition).await? == true {
                return Ok(());
            }
            sleep(Duration::from_millis(100)).await;
        }
        anyhow::bail!("Browser condition timed out: {condition}")
    }
    pub async fn keys(&self, keys: &[&str]) -> Result<()> {
        let actions: Vec<_> = keys
            .iter()
            .flat_map(|key| {
                [
                    json!({"type":"keyDown","value":key}),
                    json!({"type":"keyUp","value":key}),
                ]
            })
            .collect();
        self.post(
            "/actions",
            json!({"actions":[{"type":"key","id":"keyboard","actions":actions}]}),
        )
        .await?;
        Ok(())
    }
    pub async fn close(self) -> Result<()> {
        // ChromeDriver rejects even a JSON null body on DELETE /session.
        self.client
            .delete(&self.session)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }
}
