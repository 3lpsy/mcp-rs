use std::future::Future;

use opentelemetry::Context;
use opentelemetry::context::{FutureExt, WithContext};
use tracing::Instrument;
use tracing::instrument::Instrumented;

/// The trace and the `tracing` span a request was answered in, kept in its extensions. rmcp
/// polls each MCP handler in its own task, which runs inside both, so its units continue the
/// request's trace and its lines carry the same fields.
#[derive(Clone, Debug)]
pub struct Carried {
    context: Context,
    local: tracing::Span,
}

impl Carried {
    /// The trace and span of the current task.
    pub fn current() -> Self {
        Self {
            context: Context::current(),
            local: tracing::Span::current(),
        }
    }

    /// Runs `future` in the carried trace and span.
    pub fn run<F: Future>(self, future: F) -> Instrumented<WithContext<F>> {
        future.with_context(self.context).instrument(self.local)
    }
}
