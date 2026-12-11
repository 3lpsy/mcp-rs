use crate::{
    fixtures,
    protocol::Protocol,
    request::{CASES, Request},
    server::Server,
};
use anyhow::{Context, ensure};
use serde_json::json;
use std::{
    fs::{OpenOptions, Permissions},
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::Path,
    time::Duration,
};
use tokio::time::{Instant, sleep, timeout_at};

pub(crate) async fn check(request: &Request) -> anyhow::Result<()> {
    ensure!(
        rustix::process::geteuid().as_raw() == 777 && rustix::process::getegid().as_raw() == 777,
        "runtime fixture requires UID/GID 777"
    );
    let bins = request.bins();
    let info = std::fs::symlink_metadata(bins.join("mcp-server"))
        .context("candidate server is missing")?;
    ensure!(
        info.is_file() && info.mode() & 0o111 != 0 && (1..=160 * 1024 * 1024).contains(&info.len()),
        "candidate server differs from bundle contract"
    );
    crate::web::verify(&bins.join("mcp-server"))?;
    check_server(&bins, &request.work_root, Mode::KeyOnly).await?;
    check_server(&bins, &request.work_root, Mode::Management).await?;
    let cases: Vec<_> = CASES
        .into_iter()
        .map(|id| json!({"id":id,"status":"passed"}))
        .collect();
    let report = serde_json::to_vec(&json!({"schema":1,"cases":cases,"is_cleanup_complete":true}))?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC).bits() as i32)
        .open(&request.results_path)
        .context("cannot create fixture result")?
        .write_all(&report)
        .context("cannot write fixture result")?;
    Ok(())
}
#[derive(Clone, Copy)]
enum Mode {
    KeyOnly,
    Management,
}
async fn check_server(bins: &Path, work: &Path, mode: Mode) -> anyhow::Result<()> {
    let temporary = tempfile::Builder::new()
        .prefix("unified")
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(work)
        .context("cannot create private backend state")?;
    let upstream;
    let environment = match mode {
        Mode::KeyOnly => {
            upstream = crate::upstream::Upstream::start().await?;
            fixtures::environment(temporary.path(), upstream.port)?
        }
        Mode::Management => fixtures::management(temporary.path())?,
    };
    let mut server = Server::start(bins, temporary.path(), environment)?;
    let result = async {
        let protocol = ready(temporary.path(), &mut server).await?;
        match mode {
            Mode::KeyOnly => protocol.ensure_protocol().await,
            Mode::Management => protocol.ensure_management().await,
        }
    }
    .await;
    let stopped = server.stop().await;
    let result = result.map_err(|error| {
        let name = match mode {
            Mode::KeyOnly => "key-only",
            Mode::Management => "management",
        };
        anyhow::anyhow!("{name} fixture: {error}")
    });
    let removed = temporary
        .close()
        .context("cannot remove owned backend state");
    result?;
    stopped?;
    removed?;
    Ok(())
}
async fn ready(root: &Path, server: &mut Server) -> anyhow::Result<Protocol> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let protocol = loop {
        server.ensure_running(root).await?;
        if let Some(port) = crate::readiness::bound_port(root)? {
            break Protocol::new(port)?;
        }
        ensure!(
            Instant::now() < deadline,
            "server did not announce its listener"
        );
        sleep(Duration::from_millis(25)).await;
    };
    loop {
        server.ensure_running(root).await?;
        if timeout_at(deadline, protocol.is_healthy())
            .await
            .context("backend readiness deadline exceeded")?
        {
            return Ok(protocol);
        }
        ensure!(Instant::now() < deadline, "backend did not become ready");
        sleep(Duration::from_millis(50)).await;
    }
}
