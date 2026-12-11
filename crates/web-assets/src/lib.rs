//! Validated assets from the forge-ci web bundle appended to the standalone executable.
mod archive;
mod bundle;
mod error;
mod trailer;
pub use bundle::{Asset, get, preload, read_file, shell};
pub use error::BundleError;
