use anyhow::{Context, ensure};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub(crate) fn environment(
    root: &Path,
    upstream_port: u16,
) -> anyhow::Result<BTreeMap<String, String>> {
    let ca = if let Some(path) = std::env::var_os("SSL_CERT_FILE") {
        let path = PathBuf::from(path);
        ensure!(path.is_absolute(), "fixture CA path must be absolute");
        path
    } else {
        [
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .context("runtime CA roots are missing")?
    };
    let ca_info = std::fs::metadata(&ca).context("cannot inspect fixture CA roots")?;
    ensure!(
        ca_info.is_file() && ca_info.len() > 0 && ca_info.len() <= 1024 * 1024,
        "runtime CA bundle is missing or exceeds fixture bound"
    );
    ensure!(
        Path::new("/usr/share/zoneinfo/America/Chicago").is_file(),
        "non-UTC timezone data is missing"
    );
    let password = root.join("upstream-password");
    write(&password, b"smoke-only-upstream-password")?;
    let kubeconfig = root.join("kubeconfig");
    write(
        &kubeconfig,
        &serde_json::to_vec(
            &json!({"apiVersion":"v1","kind":"Config","current-context":"smoke",
        "clusters":[{"name":"smoke","cluster":{"server":format!("http://127.0.0.1:{upstream_port}")}}],
        "contexts":[{"name":"smoke","context":{"cluster":"smoke","user":"smoke"}}],
        "users":[{"name":"smoke","user":{"token":"smoke-only-token"}}]}),
        )?,
    )?;
    let address = format!("http://127.0.0.1:{upstream_port}");
    let scopes = serde_json::to_string(&crate::request::CASES)?;
    let config = format!(
        r#"
[server]
bind = "127.0.0.1:0"
public_origin = "https://localhost"
log_level = "mcp_server=info"
[storage]
workspace_root = {workspaces}
database = {database}
[[auth.seeds]]
user = "fixture-one"
label = "primary"
env = "MCP_SEED_PRIMARY"
scopes = {scopes}
[[auth.seeds]]
user = "fixture-two"
label = "other workspace"
env = "MCP_SEED_SECOND"
scopes = ["memory", "filesystem"]
[backends.filesystem]
enabled = true
[backends.memory]
enabled = true
[backends.k8s]
enabled = true
allowed_namespaces = ["fixture"]
kubeconfig_file = {kube}
[backends.litellm]
enabled = true
url = "{address}"
master_key_file = {secret}
[backends.prometheus]
enabled = true
url = "{address}"
[backends.openobserve]
enabled = true
url = "https://127.0.0.1:1"
username = "fixture"
password_file = {secret}
[backends.searxng]
enabled = true
url = "{address}"
[backends.time]
enabled = true
default_timezone = "America/Chicago"
"#,
        workspaces = serde_json::to_string(&root.join("workspaces"))?,
        database = serde_json::to_string(&root.join("mcp.sqlite"))?,
        kube = serde_json::to_string(&kubeconfig)?,
        secret = serde_json::to_string(&password)?,
    );
    write(&root.join("mcp.toml"), config.as_bytes())?;
    let env = [
        ("SSL_CERT_FILE".into(), path_string(ca)?),
        ("MCP_SEED_PRIMARY".into(), crate::protocol::PRIMARY.into()),
        ("MCP_SEED_SECOND".into(), crate::protocol::SECOND.into()),
    ]
    .into_iter()
    .collect();
    Ok(env)
}
fn path_string(path: PathBuf) -> anyhow::Result<String> {
    path.into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("fixture path encoding"))
}
fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .context("cannot create private fixture input")?
        .write_all(bytes)
        .context("cannot write private fixture input")
}

pub(crate) fn management(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let credential = root.join("oidc-fixture");
    write(&credential, b"local-fixture")?;
    let config = format!(
        r#"
[server]
bind = "127.0.0.1:0"
public_origin = "https://localhost"
log_level = "mcp_server=info"
[storage]
workspace_root = {workspaces}
database = {database}
[auth.oidc]
issuer = "https://127.0.0.1:1"
client_id_file = {credential}
project_id_file = {credential}
client_secret_file = {credential}
operator_role = "operator"
[backends.time]
enabled = true
"#,
        credential = serde_json::to_string(&credential)?,
        workspaces = serde_json::to_string(&root.join("workspaces"))?,
        database = serde_json::to_string(&root.join("mcp.sqlite"))?,
    );
    write(&root.join("mcp.toml"), config.as_bytes())?;
    Ok(BTreeMap::new())
}
