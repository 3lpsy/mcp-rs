use mcp_wire::{
    ConsentData, GrantsData, IssuedKey, KeysData, LogsData, RumConfigData, WorkspacesData,
};
use mcp_wire_meta::Response as Envelope;
use serde_json::Value;
use url::form_urlencoded;

use crate::{
    ApiClient, ApiClientError, ApiRequest, Method, Transport, is_valid_cursor, is_valid_id,
};

/// State-changing form actions offered by the management UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    CreateKey,
    CreateWorkspace,
    RevokeKey(String),
    RevokeGrant(String),
    Rename(String),
    Archive(String),
}

impl Action {
    /// Concrete request path and its redacted route template (`{id}`), validating any ID.
    fn path(&self) -> Result<(String, String), ApiClientError> {
        let (kind, id, verb) = match self {
            Self::CreateKey => return Ok(("/manage/keys".into(), "/manage/keys".into())),
            Self::CreateWorkspace => {
                return Ok(("/manage/workspaces".into(), "/manage/workspaces".into()));
            }
            Self::RevokeKey(id) => ("keys", id, "revoke"),
            Self::RevokeGrant(id) => ("grants", id, "revoke"),
            Self::Rename(id) => ("workspaces", id, "rename"),
            Self::Archive(id) => ("workspaces", id, "archive"),
        };
        if !is_valid_id(id) {
            return Err(ApiClientError::Request("invalid identifier"));
        }
        Ok((
            format!("/manage/{kind}/{id}/{verb}"),
            format!("/manage/{kind}/{{id}}/{verb}"),
        ))
    }
}

impl<T: Transport> ApiClient<T> {
    pub async fn keys(
        &self,
        workspace_id: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<Envelope<KeysData>, ApiClientError> {
        let query = encode_query(workspace_id, cursor, None)?;
        let request = ApiRequest::new(Method::Get, "/api/manage/keys").with_query(query);
        self.send_envelope(request).await
    }

    pub async fn grants(
        &self,
        workspace_id: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<Envelope<GrantsData>, ApiClientError> {
        let query = encode_query(workspace_id, cursor, None)?;
        let request = ApiRequest::new(Method::Get, "/api/manage/grants").with_query(query);
        self.send_envelope(request).await
    }

    pub async fn workspaces(
        &self,
        cursor: Option<&str>,
    ) -> Result<Envelope<WorkspacesData>, ApiClientError> {
        let query = encode_query(None, cursor, None)?;
        let request = ApiRequest::new(Method::Get, "/api/manage/workspaces").with_query(query);
        self.send_envelope(request).await
    }

    pub async fn logs(&self, cursor: Option<&str>) -> Result<Envelope<LogsData>, ApiClientError> {
        let query = encode_query(None, cursor, None)?;
        let request = ApiRequest::new(Method::Get, "/api/manage/logs").with_query(query);
        self.send_envelope(request).await
    }

    pub async fn consent(
        &self,
        request_id: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<Envelope<ConsentData>, ApiClientError> {
        let query = encode_query(None, cursor, request_id)?;
        let request = ApiRequest::new(Method::Get, "/api/manage/consent").with_query(query);
        self.send_envelope(request).await
    }

    pub async fn rum(&self) -> Result<RumConfigData, ApiClientError> {
        let request = ApiRequest::new(Method::Get, "/api/manage/rum");
        self.send_envelope::<RumConfigData>(request)
            .await
            .map(|envelope| envelope.data)
    }

    /// Submits a management form action; returns the one-time issued key on `CreateKey`.
    pub async fn submit(
        &self,
        action: &Action,
        values: Vec<(String, String)>,
    ) -> Result<Option<IssuedKey>, ApiClientError> {
        let (path, route) = action.path()?;
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(values)
            .finish();
        let request = ApiRequest::new(Method::Post, path)
            .with_route(route)
            .with_form_body(body);
        if matches!(action, Action::CreateKey) {
            self.send_envelope::<IssuedKey>(request)
                .await
                .map(|envelope| Some(envelope.data))
        } else {
            self.send_envelope::<Value>(request).await.map(|_| None)
        }
    }
}

fn encode_query(
    workspace_id: Option<&str>,
    cursor: Option<&str>,
    request_id: Option<&str>,
) -> Result<String, ApiClientError> {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    if let Some(workspace_id) = workspace_id {
        if !is_valid_id(workspace_id) {
            return Err(ApiClientError::Request("invalid workspace identifier"));
        }
        serializer.append_pair("workspace_id", workspace_id);
    }
    if let Some(cursor) = cursor {
        if !is_valid_cursor(cursor) {
            return Err(ApiClientError::Request("invalid pagination cursor"));
        }
        serializer.append_pair("cursor", cursor);
    }
    if let Some(request_id) = request_id {
        if !is_valid_id(request_id) {
            return Err(ApiClientError::Request("invalid request identifier"));
        }
        serializer.append_pair("request_id", request_id);
    }
    Ok(serializer.finish())
}
