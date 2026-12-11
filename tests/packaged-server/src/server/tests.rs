use std::{
    os::unix::process::CommandExt,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rustix::process::Pid;
use tokio::{
    process::Command,
    time::{Instant, sleep},
};

use super::{Server, logs::finish_logs, process::terminate};

#[tokio::test]
async fn child_fixture() {
    let Some(marker) = std::env::var_os("MCP_RUNTIME_CHECK_CHILD") else {
        return;
    };
    let mut terminate =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
    std::fs::write(marker, b"ready").unwrap();
    if std::env::var_os("MCP_RUNTIME_CHECK_WAIT").is_some() {
        terminate.recv().await;
    }
}

async fn owned_child(wait: bool) -> (tempfile::TempDir, Server) {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("ready");
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "server::tests::child_fixture", "--nocapture"])
        .env_clear()
        .env("MCP_RUNTIME_CHECK_CHILD", &marker)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if wait {
        command.env("MCP_RUNTIME_CHECK_WAIT", "1");
    }
    command.as_std_mut().process_group(0);
    let child = command.spawn().unwrap();
    let pid = Pid::from_raw(i32::try_from(child.id().unwrap()).unwrap()).unwrap();
    let server = Server {
        child,
        group: Some(pid),
        logs: vec![],
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        assert!(Instant::now() < deadline, "fixture child did not start");
        sleep(Duration::from_millis(5)).await;
    }
    (directory, server)
}

#[tokio::test]
async fn awaited_reap_disarms_process_group_before_drop() {
    let (_directory, mut server) = owned_child(true).await;
    terminate(&mut server.child, &mut server.group)
        .await
        .unwrap();
    assert!(server.group.is_none());
    drop(server);
}

#[tokio::test]
async fn readiness_reap_disarms_process_group_before_stop() {
    let (directory, mut server) = owned_child(false).await;
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.ensure_running(directory.path()).await.is_ok() {
        assert!(Instant::now() < deadline, "fixture child did not exit");
        sleep(Duration::from_millis(5)).await;
    }
    assert!(server.group.is_none());
    server.stop().await.unwrap();
}

#[tokio::test]
async fn log_error_still_joins_later_tasks() {
    let complete = Arc::new(AtomicBool::new(false));
    let mark = complete.clone();
    let first = tokio::spawn(async { Err(anyhow::anyhow!("fixture capture error")) });
    let later = tokio::spawn(async move {
        sleep(Duration::from_millis(5)).await;
        mark.store(true, Ordering::SeqCst);
        Ok(())
    });
    let mut tasks = vec![first, later];
    assert!(
        finish_logs(&mut tasks, Duration::from_secs(1))
            .await
            .is_err()
    );
    assert!(tasks.is_empty());
    assert!(complete.load(Ordering::SeqCst));
}

struct Aborted(Arc<AtomicBool>);
impl Drop for Aborted {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn log_timeout_aborts_and_joins_before_returning() {
    let complete = Arc::new(AtomicBool::new(false));
    let mark = complete.clone();
    let (started, ready) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let _aborted = Aborted(mark);
        started.send(()).unwrap();
        std::future::pending::<anyhow::Result<()>>().await
    });
    ready.await.unwrap();
    let mut tasks = vec![task];
    assert!(
        finish_logs(&mut tasks, Duration::from_millis(1))
            .await
            .is_err()
    );
    assert!(tasks.is_empty());
    assert!(complete.load(Ordering::SeqCst));
}
