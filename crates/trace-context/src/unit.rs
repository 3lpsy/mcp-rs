use std::fmt::Display;
use std::future::Future;
use std::sync::Arc;

use opentelemetry::context::FutureExt;
use opentelemetry::trace::{SpanKind, TraceContextExt, Tracer};
use opentelemetry::{Context, KeyValue, global};
use tracing::Instrument;

use crate::closing::Completion;
use crate::note::is_plain_id;
use crate::operation::{Operation, SCOPE};
use crate::outbound::{DESTINATION_ATTRIBUTE, Noted, NotedHandle};
use crate::statements::count_statements;

/// The tool a `tool.call` runs: a name the catalog registered, never one a caller sent.
pub const TOOL_ATTRIBUTE: &str = "gen_ai.tool.name";
/// The backend scope (`k8s`, `prometheus`, ...) a unit runs for.
pub const BACKEND_ATTRIBUTE: &str = "mcp.backend";

/// What a failure says on its line when the unit judged its own output failed.
const JUDGED_FAILED: &str = "the unit reported a failure";

/// One traced unit of work: a span named by its `Operation`, with at most the attributes
/// below. A value that is not a plain id is left out.
#[derive(Debug, Clone)]
pub struct Unit {
    operation: Operation,
    attributes: Vec<KeyValue>,
    /// What the unit's log lines carry besides `op`.
    tool: Option<String>,
    backend: Option<String>,
}

impl Unit {
    pub fn new(operation: Operation) -> Self {
        Self {
            operation,
            attributes: Vec::new(),
            tool: None,
            backend: None,
        }
    }

    /// The unit's name in the vocabulary.
    pub fn operation(&self) -> Operation {
        self.operation
    }

    /// Names the tool. Pass only a name the catalog resolved.
    pub fn with_tool(mut self, tool: &str) -> Self {
        if is_plain_id(tool) {
            self.tool = Some(tool.to_owned());
            self.attributes
                .push(KeyValue::new(TOOL_ATTRIBUTE, tool.to_owned()));
        }
        self
    }

    /// Names the backend scope.
    pub fn with_backend(mut self, backend: &str) -> Self {
        if is_plain_id(backend) {
            self.backend = Some(backend.to_owned());
            self.attributes
                .push(KeyValue::new(BACKEND_ATTRIBUTE, backend.to_owned()));
        }
        self
    }

    /// The `tracing` span every line inside the unit inherits its fields from.
    fn local_span(&self, context: &Context) -> tracing::Span {
        let local = tracing::info_span!(
            "operation",
            op = self.operation.name(),
            trace_id = tracing::field::Empty,
            tool = tracing::field::Empty,
            backend = tracing::field::Empty,
        );
        let span = context.span();
        let ids = span.span_context();
        if ids.is_valid() {
            local.record("trace_id", ids.trace_id().to_string().as_str());
        }
        if let Some(tool) = &self.tool {
            local.record("tool", tool.as_str());
        }
        if let Some(backend) = &self.backend {
            local.record("backend", backend.as_str());
        }
        local
    }

    fn start(&self) -> Completion {
        let tracer = global::tracer(SCOPE);
        let kind = if self.operation.is_outbound() {
            SpanKind::Client
        } else {
            SpanKind::Internal
        };
        let mut attributes = self.attributes.clone();
        if let Some(destination) = self.operation.destination() {
            attributes.push(KeyValue::new(DESTINATION_ATTRIBUTE, destination));
        }
        let span = tracer
            .span_builder(self.operation.name())
            .with_kind(kind)
            .with_attributes(attributes)
            .start(&tracer);
        let mut context = Context::current_with_span(span);
        let noted = self
            .operation
            .is_outbound()
            .then(|| Arc::new(Noted::default()));
        if let Some(noted) = &noted {
            context = context.with_value(NotedHandle(Arc::clone(noted)));
        }
        let local = self.local_span(&context);
        Completion::new(self.operation, context, local, noted)
    }

    /// Runs a unit and asks `is_failed` of its output. The work is boxed at once: wrapped by
    /// value, a large future would be carried several times over in its caller's.
    pub fn run_judged<F: Future>(
        self,
        future: F,
        is_failed: impl FnOnce(&F::Output) -> bool,
    ) -> impl Future<Output = F::Output> {
        let future = Box::pin(future);
        async move {
            let completion = self.start();
            let counted = count_statements(future).with_context(completion.context.clone());
            let (output, db) = counted.instrument(completion.local.clone()).await;
            let failed = is_failed(&output).then_some(JUDGED_FAILED);
            completion.finish(failed, db);
            output
        }
    }

    /// Runs a unit that cannot fail.
    pub fn run<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        self.run_judged(future, |_| false)
    }

    /// Runs a unit whose `Err` marks the span failed and is said on the unit's line. Boxed
    /// as `run_judged` boxes.
    pub fn run_result<F, T, E>(self, future: F) -> impl Future<Output = Result<T, E>>
    where
        F: Future<Output = Result<T, E>>,
        E: Display,
    {
        let future = Box::pin(future);
        async move {
            let completion = self.start();
            let counted = count_statements(future).with_context(completion.context.clone());
            let (result, db) = counted.instrument(completion.local.clone()).await;
            // The alternate form keeps the causes of an error type that prints them.
            let error = result.as_ref().err().map(|error| format!("{error:#}"));
            completion.finish(error.as_deref(), db);
            result
        }
    }
}

/// A span around a unit that cannot fail.
pub fn operation<F: Future>(name: Operation, future: F) -> impl Future<Output = F::Output> {
    Unit::new(name).run(future)
}

/// A span around a unit; `Err` marks it failed.
pub fn operation_result<F, T, E>(name: Operation, future: F) -> impl Future<Output = Result<T, E>>
where
    F: Future<Output = Result<T, E>>,
    E: Display,
{
    Unit::new(name).run_result(future)
}

/// Keeps the current trace context, and the `tracing` span that carries its fields, on a
/// future that is spawned or polled elsewhere.
pub fn in_current_context<F: Future>(
    future: F,
) -> tracing::instrument::Instrumented<opentelemetry::context::WithContext<F>> {
    future.with_current_context().in_current_span()
}
