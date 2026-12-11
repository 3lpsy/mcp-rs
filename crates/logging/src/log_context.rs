use std::fmt;

use tracing::{Event, Subscriber};
use tracing_subscriber::{
    fmt::{FmtContext, FormatEvent, FormatFields, FormattedFields, format::Writer},
    registry::LookupSpan,
};

/// The JSON line format: the event's fields, the fields of the spans it runs in (`op`, `tool`,
/// `backend` of a traced unit) and the trace ids of the current context.
pub struct JsonContext;

impl<S, N> FormatEvent<S, N> for JsonContext
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let format = tracing_subscriber::fmt::format()
            .json()
            .with_current_span(false)
            .with_span_list(false)
            .with_target(true)
            .flatten_event(true);
        let mut original = String::new();
        format.format_event(context, Writer::new(&mut original), event)?;
        let mut value: serde_json::Value =
            serde_json::from_str(&original).map_err(|_| fmt::Error)?;
        let fields = value.as_object_mut().ok_or(fmt::Error)?;
        // The event's own fields win, then the innermost span's, then those around it.
        if let Some(scope) = context.event_scope() {
            for span in scope {
                let extensions = span.extensions();
                let Some(recorded) = extensions.get::<FormattedFields<N>>() else {
                    continue;
                };
                let Ok(serde_json::Value::Object(span_fields)) =
                    serde_json::from_str::<serde_json::Value>(recorded.as_str())
                else {
                    continue;
                };
                for (key, field) in span_fields {
                    if !fields.contains_key(&key) {
                        fields.insert(key, field);
                    }
                }
            }
        }
        // Only the active context may supply correlation; similarly named fields cannot.
        fields.remove("trace_id");
        fields.remove("span_id");
        fields.remove("trace_flags");
        if let Some(identity) = mcp_trace_context::current_identity() {
            fields.insert("trace_id".into(), identity.trace_id.into());
            fields.insert("span_id".into(), identity.span_id.into());
            fields.insert("trace_flags".into(), identity.trace_flags.into());
        }
        writeln!(writer, "{value}")
    }
}
