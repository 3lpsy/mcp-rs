//! Resource scopes a backend defines beyond its on/off scope, and the account link behind them.
mod access;
mod error;
mod linker;
mod scope;

pub use access::Access;
pub use error::{GrantError, LinkError};
pub use linker::{Begun, Linked, Linker, Pending};
pub use scope::{Choice, Grant, Item, MAX_OFFERS, Offer, Scope, is_kind, select};
