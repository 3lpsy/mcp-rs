#[cfg(target_arch = "wasm32")]
use crate::report::{ClientError, ErrorKind, report_error};

/// Installs the console logger and the panic hook, which reports the panic's message and location.
pub fn init() {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = log::set_logger(&Console);
        log::set_max_level(log::LevelFilter::Warn);
        std::panic::set_hook(Box::new(report_panic));
    }
}

#[cfg(target_arch = "wasm32")]
fn report_panic(info: &std::panic::PanicHookInfo<'_>) {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("panic without a message");
    let at = info.location();
    let text = match at {
        Some(at) => format!("panicked at {at}: {message}"),
        None => format!("panicked: {message}"),
    };
    web_sys::console::error_1(&text.into());
    report_error(&ClientError {
        kind: ErrorKind::Panic,
        target: "mcp_webui_app",
        message,
        file: at.map(|at| at.file()),
        line: at.map(|at| at.line()),
        column: at.map(|at| at.column()),
        ..Default::default()
    });
}

#[cfg(target_arch = "wasm32")]
struct Console;
#[cfg(target_arch = "wasm32")]
impl log::Log for Console {
    fn enabled(&self, meta: &log::Metadata<'_>) -> bool {
        meta.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let text = format!("{}: {}", record.target(), record.args());
            web_sys::console::warn_1(&text.into());
        }
    }
    fn flush(&self) {}
}
