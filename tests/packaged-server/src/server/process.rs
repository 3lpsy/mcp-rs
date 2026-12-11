use anyhow::{Context, ensure};
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    collections::BTreeMap, os::unix::process::CommandExt, path::Path, process::Stdio,
    time::Duration,
};
use tokio::{
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};

use super::logs::{drain, finish_logs, log};

pub(crate) struct Server {
    pub(super) child: Child,
    // Reaping releases the numeric ID for reuse, so group cleanup must be disarmed then.
    pub(super) group: Option<Pid>,
    pub(super) logs: Vec<JoinHandle<anyhow::Result<()>>>,
}
impl Server {
    pub fn start(
        bins: &Path,
        root: &Path,
        environment: BTreeMap<String, String>,
    ) -> anyhow::Result<Self> {
        let stdout = log(&root.join("stdout.log"))?;
        let stderr = log(&root.join("stderr.log"))?;
        let mut command = Command::new(bins.join("mcp-server"));
        command
            .arg("--config")
            .arg(root.join("mcp.toml"))
            .current_dir(root)
            .env_clear()
            .envs(environment)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command.as_std_mut().process_group(0);
        let mut child = command.spawn().context("cannot start candidate server")?;
        let pid = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(Pid::from_raw)
            .context("owned server PID missing")?;
        ensure!(pid.as_raw_pid() > 1, "owned server PID is not isolated");
        let out = child.stdout.take().context("server stdout missing")?;
        let err = child.stderr.take().context("server stderr missing")?;
        Ok(Self {
            child,
            group: Some(pid),
            logs: vec![
                tokio::spawn(drain(out, stdout)),
                tokio::spawn(drain(err, stderr)),
            ],
        })
    }
    pub async fn ensure_running(&mut self, root: &Path) -> anyhow::Result<()> {
        if let Some(status) = self.child.try_wait()? {
            self.group = None;
            finish_logs(&mut self.logs, Duration::from_secs(2)).await?;
            anyhow::bail!(
                "server exited before readiness ({status}, {})",
                crate::readiness::startup_error(root)
            );
        }
        Ok(())
    }
    pub async fn stop(mut self) -> anyhow::Result<()> {
        let stopped = terminate(&mut self.child, &mut self.group).await;
        let logs = finish_logs(&mut self.logs, Duration::from_secs(2)).await;
        stopped?;
        logs
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if let Some(pid) = self.group.take() {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        for task in &self.logs {
            task.abort();
        }
    }
}
pub(super) async fn terminate(child: &mut Child, group: &mut Option<Pid>) -> anyhow::Result<()> {
    let mut signal_failed = false;
    if let Some(pid) = *group {
        let sent = kill_process_group(pid, Signal::TERM);
        signal_failed = !matches!(sent, Ok(()) | Err(rustix::io::Errno::SRCH));
    }
    match timeout(Duration::from_secs(15), child.wait()).await {
        Ok(status) => {
            let status = status.context("cannot reap server")?;
            *group = None;
            ensure!(status.success(), "server did not shut down cleanly");
            ensure!(!signal_failed, "cannot signal owned server group");
            Ok(())
        }
        Err(_) => {
            if let Some(pid) = *group {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            timeout(Duration::from_secs(5), child.wait())
                .await
                .context("server cleanup deadline exceeded")?
                .context("cannot reap killed server")?;
            *group = None;
            anyhow::bail!("server exceeded its shutdown deadline")
        }
    }
}
