mod address;
mod guard;
mod resolve;
#[cfg(test)]
mod tests;

pub use guard::Guard;
pub use resolve::resolve_and_validate;
