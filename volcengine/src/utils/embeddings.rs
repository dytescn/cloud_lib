use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::utils::common::Usage;

pub const EMBEDDING_ENCODING_FLOAT: &str = "float";
pub const EMBEDDING_ENCODING_BASE64: &str = "base64";

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum EmbeddingInput {
    Strings(Vec<String>),
    Tokens(Vec<Vec<i64>>),
}

impl From<Vec<String>> for EmbeddingInput {
    fn from(value: Vec<String>) -> Self {
        Self::Strings(value)
    }
}

impl From<Vec<&str>> for EmbeddingInput {
    fn from(value: Vec<&str>) -> Self {
        Self::Strings(value.into_iter().map(str::to_string).collect())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EmbeddingRequest {
    pub input: EmbeddingInput,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<i64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl EmbeddingRequest {
    pub fn strings(model: impl Into<String>, input: Vec<impl Into<String>>) -> Self {
        Self {
            input: EmbeddingInput::Strings(input.into_iter().map(Into::into).collect()),
            model: model.into(),
            user: None,
            encoding_format: None,
            dimensions: None,
            extra: BTreeMap::new(),
        }
    }

    pub fn tokens(model: impl Into<String>, input: Vec<Vec<i64>>) -> Self {
        Self {
            input: EmbeddingInput::Tokens(input),
            model: model.into(),
            user: None,
            encoding_format: None,
            dimensions: None,
            extra: BTreeMap::new(),
        }
    }

    pub fn encoding_format(mut self, format: impl Into<String>) -> Self {
        self.encoding_format = Some(format.into());
        self
    }

    pub fn dimensions(mut self, dimensions: i64) -> Self {
        self.dimensions = Some(dimensions);
        self
    }

    pub fn user(mut self, user: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self
    }
}

/// 兼容 float 数组和 base64（小端 f32）两种返回格式。
pub(crate) fn deserialize_embedding<'de, D>(deserializer: D) -> Result<Vec<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use base64::Engine;
    use serde::de::Error as _;

    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let n = item
                    .as_f64()
                    .ok_or_else(|| D::Error::custom("embedding item is not a number"))?;
                out.push(n as f32);
            }
            Ok(out)
        }
        Value::String(encoded) => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded.as_bytes())
                .map_err(D::Error::custom)?;
            if bytes.len() % 4 != 0 {
                return Err(D::Error::custom(
                    "base64 embedding length is not a multiple of 4",
                ));
            }
            let mut out = Vec::with_capacity(bytes.len() / 4);
            for chunk in bytes.chunks_exact(4) {
                out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
            Ok(out)
        }
        Value::Null => Ok(Vec::new()),
        _ => Err(D::Error::custom(
            "embedding must be an array or base64 string",
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Embedding {
    #[serde(default)]
    pub object: String,
    #[serde(default, deserialize_with = "deserialize_embedding")]
    pub embedding: Vec<f32>,
    #[serde(default)]
    pub index: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmbeddingResponse {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub object: String,
    #[serde(default)]
    pub data: Vec<Embedding>,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub usage: Usage,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
