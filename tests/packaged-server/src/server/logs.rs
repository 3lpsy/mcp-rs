use anyhow::Context;
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    task::JoinHandle,
    time::timeout,
};

pub(super) async fn finish_logs(
    tasks: &mut Vec<JoinHandle<anyhow::Result<()>>>,
    deadline: Duration,
) -> anyhow::Result<()> {
    let mut first_error = None;
    for task in tasks.iter_mut() {
        let result = match timeout(deadline, &mut *task).await {
            Ok(joined) => joined.context("server log capture failed").and_then(|v| v),
            Err(_) => {
                task.abort();
                let _ = task.await;
                Err(anyhow::anyhow!(
                    "server log pipe remained open after cleanup"
                ))
            }
        };
        if let Err(error) = result {
            first_error.get_or_insert(error);
        }
    }
    tasks.clear();
    first_error.map_or(Ok(()), Err)
}
pub(super) fn log(path: &Path) -> anyhow::Result<File> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .context("cannot create private server log")
}
pub(super) async fn drain(
    mut input: impl AsyncRead + Unpin,
    mut output: File,
) -> anyhow::Result<()> {
    let mut remaining = 65536;
    let mut bytes = [0; 8192];
    loop {
        let count = input
            .read(&mut bytes)
            .await
            .context("cannot drain server log")?;
        if count == 0 {
            return Ok(());
        }
        let keep = remaining.min(count);
        output
            .write_all(&bytes[..keep])
            .context("cannot capture bounded server log")?;
        remaining -= keep;
    }
}
