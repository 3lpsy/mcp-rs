//! The chromedriver child: its own process group, so a stop also ends every browser it started.
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    io::{self, BufRead, BufReader},
    os::unix::process::CommandExt,
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc,
    thread::{self, sleep},
    time::{Duration, Instant},
};

pub struct ChromeDriver {
    child: Child,
    port: u16,
}

/// The port in chromedriver's "started successfully on port N." line.
fn started_port(line: &str) -> Option<u16> {
    let (_, port) = line.split_once("started successfully on port ")?;
    port.trim().trim_end_matches('.').parse().ok()
}

/// Reads the driver's output to its end, so its pipe never fills, and hands over the port
/// it says it listens on.
fn watch(stdout: ChildStdout) -> mpsc::Receiver<u16> {
    let (found, port) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(port) = started_port(&line) {
                let _ = found.send(port);
            }
        }
    });
    port
}

impl ChromeDriver {
    /// Starts `chromedriver` (CHROMEDRIVER overrides it); `NotFound` means none is installed.
    /// The driver binds a port of the kernel's choosing and names it: a port picked here
    /// first could go to another journey's server before the driver took it.
    pub fn start() -> io::Result<Self> {
        let program = std::env::var("CHROMEDRIVER").unwrap_or_else(|_| "chromedriver".into());
        match Self::start_once(&program) {
            // A port collision can end the driver before it announces its port.
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Self::start_once(&program),
            result => result,
        }
    }

    fn start_once(program: &str) -> io::Result<Self> {
        let child = Command::new(program)
            .args(["--port=0", "--log-level=SEVERE"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .process_group(0)
            .spawn()?;
        let mut driver = Self { child, port: 0 };
        let stdout = driver
            .child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("missing chromedriver stdout"))?;
        driver.port = match watch(stdout).recv_timeout(Duration::from_secs(20)) {
            Ok(port) => port,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "chromedriver did not say its port",
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let reason = driver.child.try_wait()?.map_or_else(
                    || "closed stdout".to_owned(),
                    |status| format!("exited with {status}"),
                );
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    format!("chromedriver {reason} before reporting its port"),
                ));
            }
        };
        Ok(driver)
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for ChromeDriver {
    fn drop(&mut self) {
        let group = i32::try_from(self.child.id()).ok().and_then(Pid::from_raw);
        if let Some(group) = group {
            let _ = kill_process_group(group, Signal::TERM);
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && matches!(self.child.try_wait(), Ok(None)) {
                sleep(Duration::from_millis(50));
            }
            let _ = kill_process_group(group, Signal::KILL);
        }
        let _ = self.child.wait();
    }
}
