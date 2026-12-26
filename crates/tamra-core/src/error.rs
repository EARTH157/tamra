//! Structured machine-readable errors so the frontend renders 100% localized Thai/English copy
//! without leaking raw backend exception strings.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    WorkspaceNameTaken,
    WorkspaceNotFound,
    BadWorkspaceName,
    FolderMissing,
    FolderOverlap,
    FolderNotAllowed,
    LinkedFolderReadOnly,
    FileUnsupported,
    FileNameNotAllowed,
    FileTooLarge,
    FileAlreadyExists,
    ModelMissing,
    ApiKeyMissing,
    StreamBusy,
    InvalidSettings,
    Unauthorized,
    Internal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    #[serde(default)]
    pub params: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Error)]
#[error("{code:?}: {detail:?}")]
pub struct TamraError {
    pub code: ErrorCode,
    pub params: Value,
    pub detail: Option<String>,
}

impl TamraError {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            params: Value::Object(Default::default()),
            detail: None,
        }
    }

    pub fn with_detail(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            params: Value::Object(Default::default()),
            detail: Some(detail.into()),
        }
    }

    pub fn with_params(code: ErrorCode, params: Value) -> Self {
        Self {
            code,
            params,
            detail: None,
        }
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code,
            params: self.params.clone(),
            detail: self.detail.clone(),
        }
    }

    pub fn status_code(&self) -> u16 {
        match self.code {
            ErrorCode::WorkspaceNameTaken
            | ErrorCode::FolderOverlap
            | ErrorCode::FileAlreadyExists
            | ErrorCode::StreamBusy => 409,
            ErrorCode::WorkspaceNotFound => 404,
            ErrorCode::BadWorkspaceName
            | ErrorCode::FolderMissing
            | ErrorCode::FolderNotAllowed
            | ErrorCode::LinkedFolderReadOnly
            | ErrorCode::FileUnsupported
            | ErrorCode::FileNameNotAllowed
            | ErrorCode::InvalidSettings => 400,
            ErrorCode::FileTooLarge => 413,
            ErrorCode::Unauthorized => 401,
            ErrorCode::ModelMissing | ErrorCode::ApiKeyMissing => 424,
            ErrorCode::Internal => 500,
        }
    }
}

impl From<tamra_store::StoreError> for TamraError {
    fn from(err: tamra_store::StoreError) -> Self {
        match err {
            tamra_store::StoreError::NameTaken => Self::new(ErrorCode::WorkspaceNameTaken),
            tamra_store::StoreError::NotFound(d) => Self::with_detail(ErrorCode::WorkspaceNotFound, d),
            tamra_store::StoreError::Invalid(d) => Self::with_detail(ErrorCode::InvalidSettings, d),
            other => Self::with_detail(ErrorCode::Internal, other.to_string()),
        }
    }
}

impl From<std::io::Error> for TamraError {
    fn from(err: std::io::Error) -> Self {
        Self::with_detail(ErrorCode::Internal, err.to_string())
    }
}
