//! Why a browser request is refused with 403: one truthful page message and one log field per cause.
use crate::{HandlerError, http::notice};
use axum::{http::StatusCode, response::Response};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Denial {
    Submission,
    NoSession,
    NotOperator,
    RoleUnconfirmed,
    SignInIssuer,
    SignInBinding,
    SignInExchange,
}

impl Denial {
    /// The `cause` log field. Searches and alerts match on it, so a value never changes meaning.
    pub(crate) fn cause(self) -> &'static str {
        match self {
            Self::Submission => "submission_origin",
            Self::NoSession => "no_session",
            Self::NotOperator => "role_missing",
            Self::RoleUnconfirmed => "role_unconfirmed",
            Self::SignInIssuer => "sign_in_issuer",
            Self::SignInBinding => "sign_in_binding",
            Self::SignInExchange => "sign_in_exchange",
        }
    }

    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Submission => {
                "The form did not arrive from this site's own page. Reload the page and try again."
            }
            Self::NoSession => {
                "Your sign-in is missing or has expired. Open the original link again to sign in."
            }
            Self::NotOperator => "This action requires the project operator role.",
            Self::RoleUnconfirmed => {
                "The identity service did not confirm your operator role. Sign in again."
            }
            Self::SignInIssuer | Self::SignInBinding | Self::SignInExchange => {
                "Sign-in could not be completed. Open the original link again to start over."
            }
        }
    }

    /// Tells a role the provider withheld from a lookup that never produced an answer.
    pub(crate) fn of_role(error: &HandlerError) -> Self {
        if matches!(error, HandlerError::RoleMissing) {
            Self::NotOperator
        } else {
            Self::RoleUnconfirmed
        }
    }

    /// Logs the cause where it is decided; the page alone cannot tell the operator which it was.
    pub(crate) fn refused(self) -> Refusal {
        tracing::warn!(cause = self.cause(), "browser request refused");
        Refusal::Denied(self)
    }

    pub(crate) fn page(self) -> Response {
        notice(StatusCode::FORBIDDEN, self.message())
    }
}

/// A browser request that goes no further: a 403 with its cause, or another status.
#[derive(Debug)]
pub(crate) enum Refusal {
    Denied(Denial),
    Status(StatusCode),
}
impl From<StatusCode> for Refusal {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
}
impl Refusal {
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::Denied(_) => StatusCode::FORBIDDEN,
            Self::Status(status) => *status,
        }
    }
    pub(crate) fn page(self) -> Response {
        match self {
            Self::Denied(denial) => denial.page(),
            Self::Status(status) => crate::http::problem(status),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Denial;
    use crate::HandlerError;
    use std::collections::BTreeSet;

    const ALL: [Denial; 7] = [
        Denial::Submission,
        Denial::NoSession,
        Denial::NotOperator,
        Denial::RoleUnconfirmed,
        Denial::SignInIssuer,
        Denial::SignInBinding,
        Denial::SignInExchange,
    ];

    #[test]
    fn every_cause_has_its_own_log_value_and_each_kind_its_own_message() {
        let causes: BTreeSet<_> = ALL.iter().map(|d| d.cause()).collect();
        assert_eq!(causes.len(), ALL.len());
        let kinds = [
            Denial::Submission,
            Denial::NoSession,
            Denial::NotOperator,
            Denial::RoleUnconfirmed,
            Denial::SignInExchange,
        ];
        let messages: BTreeSet<_> = kinds.iter().map(|d| d.message()).collect();
        assert_eq!(messages.len(), kinds.len());
    }

    #[test]
    fn only_a_withheld_role_is_reported_as_a_missing_role() {
        assert_eq!(
            Denial::of_role(&HandlerError::RoleMissing),
            Denial::NotOperator
        );
        assert_eq!(
            Denial::of_role(&HandlerError::Invalid(
                "Identity provider rejected the request"
            )),
            Denial::RoleUnconfirmed
        );
    }
}
