mod provider;
#[cfg(test)]
mod tests;

pub(crate) use provider::{Discovery, Provider, fetch};
