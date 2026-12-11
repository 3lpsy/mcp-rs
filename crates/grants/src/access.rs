use crate::GrantError;
use serde::{Deserialize, Serialize};

/// Ordered so a write grant also satisfies a read check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Read,
    Write,
}

impl Access {
    /// Parses a form choice; `none` grants nothing.
    pub fn choice(value: &str) -> Result<Option<Self>, GrantError> {
        Ok(match value {
            "none" => None,
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            _ => return Err(GrantError::Invalid("Invalid access level")),
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Access;

    #[test]
    fn write_satisfies_read_and_choices_parse_strictly() {
        assert!(Access::Write >= Access::Read);
        assert_eq!(Access::choice("none").unwrap(), None);
        assert_eq!(Access::choice("write").unwrap(), Some(Access::Write));
        assert!(Access::choice("Write").is_err());
    }
}
