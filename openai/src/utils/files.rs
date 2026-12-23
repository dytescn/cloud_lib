use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PURPOSE_FINE_TUNE: &str = "fine-tune";
pub const PURPOSE_BATCH: &str = "batch";
pub const PURPOSE_ASSISTANTS: &str = "assistants";
pub const PURPOSE_VISION: &str = "vision";
pub const PURPOSE_USER_DATA: &str = "user_data";
pub const PURPOSE_EVALS: &str = "evals";

#[derive(Debug, Clone)]
pub enum FileSource {
    Bytes {
        file_name: String,
        data: Vec<u8>,
    },
    Path {
        file_name: Option<String>,
        path: PathBuf,
    },
}

impl FileSource {
    pub fn bytes(file_name: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        Self::Bytes {
            file_name: file_name.into(),
            data: data.into(),
        }
    }

    pub fn path(path: impl Into<PathBuf>) -> Self {
        Self::Path {
            file_name: None,
            path: path.into(),
        }
    }

    pub fn read(&self) -> Result<(String, Vec<u8>), crate::Error> {
        match self {
            FileSource::Bytes { file_name, data } => Ok((file_name.clone(), data.clone())),
            FileSource::Path { file_name, path } => {
                let data = std::fs::read(path)?;
                let name = file_name.clone().unwrap_or_else(|| {
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("anonymous_file")
                        .to_string()
                });
                Ok((name, data))
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UploadFileRequest {
    pub file: Option<FileSource>,
    pub purpose: String,
}

impl UploadFileRequest {
    pub fn bytes(
        file_name: impl Into<String>,
        data: impl Into<Vec<u8>>,
        purpose: impl Into<String>,
    ) -> Self {
        Self {
            file: Some(FileSource::bytes(file_name, data.into())),
            purpose: purpose.into(),
        }
    }

    pub fn path(path: impl Into<PathBuf>, purpose: impl Into<String>) -> Self {
        Self {
            file: Some(FileSource::path(path)),
            purpose: purpose.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FileMeta {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "object", default)]
    pub object: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<i64>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_details: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListFilesRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListFilesResponse {
    #[serde(rename = "object", default)]
    pub object: String,
    #[serde(default)]
    pub data: Vec<FileMeta>,
    #[serde(default)]
    pub first_id: String,
    #[serde(default)]
    pub last_id: String,
    #[serde(default)]
    pub has_more: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeleteFileResponse {
    #[serde(rename = "object", default)]
    pub object: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
