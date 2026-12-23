use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PURPOSE_USER_DATA: &str = "user_data";
pub const PURPOSE_AGENT: &str = "agent";
pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_PROCESSING: &str = "processing";
pub const STATUS_FAILED: &str = "failed";
pub const ORDER_ASC: &str = "asc";
pub const ORDER_DESC: &str = "desc";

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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoPreprocess {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_video_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frame_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_frame_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frames: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PreprocessConfigs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoPreprocess>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TosStorage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_key: Option<String>,
}

/// 文件上传请求。文件来源可以是内存字节或本地路径。
#[derive(Debug, Clone, Default)]
pub struct UploadFileRequest {
    pub file: Option<FileSource>,
    pub purpose: String,
    pub preprocess_configs: Option<PreprocessConfigs>,
    pub expire_at: Option<i64>,
    pub url: Option<String>,
    pub tos: Option<TosStorage>,
}

impl UploadFileRequest {
    pub fn bytes(
        file_name: impl Into<String>,
        data: impl Into<Vec<u8>>,
        purpose: impl Into<String>,
    ) -> Self {
        Self {
            file: Some(FileSource::bytes(file_name, data)),
            purpose: purpose.into(),
            ..Default::default()
        }
    }

    pub fn path(path: impl Into<PathBuf>, purpose: impl Into<String>) -> Self {
        Self {
            file: Some(FileSource::path(path)),
            purpose: purpose.into(),
            ..Default::default()
        }
    }

    pub fn url(url: impl Into<String>, purpose: impl Into<String>) -> Self {
        Self {
            file: None,
            purpose: purpose.into(),
            url: Some(url.into()),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FileError {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub param: String,
    #[serde(rename = "type", default)]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FileMeta {
    #[serde(rename = "object", default)]
    pub object_type: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub expire_at: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<FileError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preprocess_configs: Option<PreprocessConfigs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tos: Option<TosStorage>,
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
    pub object_type: String,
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
    pub object_type: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
