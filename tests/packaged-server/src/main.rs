#![forbid(unsafe_code)]

mod fixtures;
mod protocol;
mod readiness;
mod request;
mod run;
mod server;
mod upstream;
mod web;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match execute().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("runtime fixture failed: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
async fn execute() -> anyhow::Result<()> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [option, path] = arguments.as_slice() else {
        anyhow::bail!("expected --request PATH");
    };
    anyhow::ensure!(
        option.as_os_str() == std::ffi::OsStr::new("--request"),
        "expected --request PATH"
    );
    let request = request::Request::read(std::path::Path::new(path))?;
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("cannot select fixture TLS provider"))?;
    run::check(&request).await
}
