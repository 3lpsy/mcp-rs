use crate::http::secure;
use axum::{
    Json,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use mcp_wire_meta::{ApiError, ErrorCode, ErrorResponse};
use serde::Serialize;

pub(crate) fn is_json_accepted(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|mime| mime.trim().split(';').next() == Some("application/json"))
        })
}

pub(crate) fn success<T: Serialize>(data: T, next: Option<String>) -> Response {
    secure(Json(mcp_wire_meta::Response::paged(data, next)).into_response())
}
pub(crate) fn failure(status: StatusCode) -> Response {
    let (code, message) = match status {
        StatusCode::UNAUTHORIZED => (ErrorCode::Unauthorized, "Sign in to continue."),
        StatusCode::FORBIDDEN => (
            ErrorCode::Forbidden,
            "Operator access or form verification failed.",
        ),
        StatusCode::NOT_FOUND => (ErrorCode::NotFound, "Unknown management operation."),
        StatusCode::CONFLICT => (
            ErrorCode::Conflict,
            "The record changed or the form was already used.",
        ),
        StatusCode::SERVICE_UNAVAILABLE => (ErrorCode::Unavailable, "The service is unavailable."),
        _ => (ErrorCode::InvalidRequest, "Invalid request."),
    };
    secure(
        (
            status,
            Json(ErrorResponse {
                error: ApiError {
                    code,
                    message: message.into(),
                },
            }),
        )
            .into_response(),
    )
}
