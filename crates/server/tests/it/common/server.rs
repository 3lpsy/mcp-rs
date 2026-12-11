use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::Duration;
use std::{net::SocketAddr, process::Stdio};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, BufReader};

pub struct Server {
    _process: tokio::process::Child,
    _files: TempDir,
    pub port: u16,
    pub(super) key: String,
    pub(super) route: String,
}

impl Server {
    pub async fn store(&self) -> Result<mcp_identity::Store> {
        Ok(mcp_identity::Store::open(&self._files.path().join("identity.sqlite")).await?)
    }
}

pub async fn start(scope: &str, keys: &str, options: Value) -> Result<Server> {
    launch(scope, keys, options, &[], false).await
}

pub async fn start_oidc_time() -> Result<Server> {
    launch("time", "", json!({}), &[], true).await
}

pub async fn start_litellm(url: &str, hashes: &[&str], max_logs: usize) -> Result<Server> {
    launch(
        "litellm",
        "case-key",
        json!({"url":url,"max_logs":max_logs}),
        hashes,
        false,
    )
    .await
}

async fn launch(
    scope: &str,
    keys: &str,
    mut options: Value,
    hashes: &[&str],
    oidc: bool,
) -> Result<Server> {
    let files = tempfile::tempdir()?;
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_mcp-server"));
    options["enabled"] = true.into();
    if scope == "litellm" {
        let master = files.path().join("upstream");
        std::fs::write(&master, "mock-master")?;
        options["master_key_file"] = json!(master);
    }
    if !hashes.is_empty() {
        let acl = files.path().join("seed-grants.json");
        std::fs::write(&acl, serde_json::to_vec(&json!({(keys):hashes}))?)?;
        options["seed_grants_file"] = json!(acl);
    }
    let seeds = keys
        .split(',')
        .filter(|key| !key.is_empty())
        .enumerate()
        .map(|(i, key)| {
            let variable = format!("MCP_SEED_TEST_{i}");
            command.env(&variable, key);
            json!({"user":format!("fixture-{i}"),"label":"fixture","env":variable,"scopes":[scope]})
        })
        .collect::<Vec<_>>();
    let mut auth = json!({"seeds":seeds});
    if oidc {
        let placeholder = files.path().join("oidc-test");
        std::fs::write(&placeholder, "fixture-value")?;
        auth["oidc"] = json!({"issuer":"https://identity.example","operator_role":"operator",
            "project_id_file":placeholder,"client_id_file":placeholder,"client_secret_file":placeholder});
    }
    let doc = json!({"server":{"bind":"127.0.0.1:0","public_origin":"https://localhost"},
        "storage":{"database":files.path().join("identity.sqlite"),"workspace_root":files.path().join("workspaces")},
        "auth":auth,"backends":{(scope):options}});
    let path = files.path().join("server.toml");
    std::fs::write(&path, toml::to_string(&doc)?)?;
    let mut process = command
        .arg("--config")
        .arg(path)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut output = BufReader::new(process.stdout.take().context("server stdout")?).lines();
    // The kernel assigns the port to the actual server. Independent fixtures cannot race to bind it.
    let bind = tokio::time::timeout(Duration::from_secs(15), async {
        while let Some(line) = output.next_line().await? {
            let Ok(event) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if event["message"] == "listening" {
                return event["address"]
                    .as_str()
                    .context("missing listener address")?
                    .parse::<SocketAddr>()
                    .context("invalid listener address");
            }
        }
        anyhow::bail!("server exited before readiness: {}", process.wait().await?)
    })
    .await
    .context("server readiness deadline")??;
    ensure!(
        bind.ip().is_loopback() && bind.port() != 0,
        "invalid fixture address"
    );
    tokio::spawn(async move { while let Ok(Some(_)) = output.next_line().await {} });
    Ok(Server {
        _process: process,
        _files: files,
        port: bind.port(),
        key: keys.split(',').next().unwrap().to_owned(),
        route: format!("http://{bind}/mcp-{scope}/"),
    })
}
