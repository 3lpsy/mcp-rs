//! Browser diagnostics and opt-in monitoring. Monitoring runs the shared RUM loader (`src/rum.js`),
//! which redacts credentials, session tokens and GPS coordinates before any event leaves the page.
mod diagnostics;
mod report;
mod rum;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use diagnostics::init;
pub use report::{ClientError, ErrorKind, report_error};
pub use rum::start;
