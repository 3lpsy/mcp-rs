mod read;
mod ustar;
pub(crate) use read::{MAX_ARCHIVE, decode};
#[cfg(test)]
mod tests;
