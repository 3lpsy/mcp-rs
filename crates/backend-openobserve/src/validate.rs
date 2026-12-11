use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;

pub fn segment(value: &str) -> Result<(), ErrorData> {
    if value.is_empty()
        || value.len() > 512
        || matches!(value, "." | "..")
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '%'))
    {
        return Err(tool_invalid(
            "identifier must be a nonempty single path segment",
        ));
    }
    Ok(())
}

pub fn text(value: &str, name: &str, maximum: usize) -> Result<(), ErrorData> {
    if value.trim().is_empty() || value.len() > maximum || value.contains('\0') {
        return Err(tool_invalid(format!(
            "{name} is empty or exceeds {maximum} bytes"
        )));
    }
    Ok(())
}

pub fn window(start: i64, end: i64) -> Result<(), ErrorData> {
    if start < 0 || end <= start {
        return Err(tool_invalid(
            "time range must satisfy 0 <= start_time < end_time",
        ));
    }
    Ok(())
}

pub fn rows(requested: usize, maximum: usize) -> Result<(), ErrorData> {
    if requested == 0 || requested > maximum {
        return Err(tool_invalid(format!(
            "limit must be between 1 and {maximum}; paginate larger reads"
        )));
    }
    Ok(())
}
