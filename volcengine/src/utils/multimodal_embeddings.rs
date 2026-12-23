use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::utils::embeddings::deserialize_embedding;
use crate::utils::error::Error;

pub const MULTIMODAL_INPUT_TEXT: &str = "text";
pub const MULTIMODAL_INPUT_IMAGE_URL: &str = "image_url";
pub const MULTIMODAL_INPUT_VIDEO_URL: &str = "video_url";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalImageUrl {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalVideoUrl {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_video_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frame_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_frame_tokens: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frames: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalEmbeddingInput {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<MultimodalImageUrl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_url: Option<MultimodalVideoUrl>,
}

impl MultimodalEmbeddingInput {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: MULTIMODAL_INPUT_TEXT.into(),
            text: Some(text.into()),
            ..Default::default()
        }
    }

    pub fn image_url(url: impl Into<String>) -> Self {
        Self {
            kind: MULTIMODAL_INPUT_IMAGE_URL.into(),
            image_url: Some(MultimodalImageUrl { url: url.into() }),
            ..Default::default()
        }
    }

    pub fn video_url(url: impl Into<String>) -> Self {
        Self {
            kind: MULTIMODAL_INPUT_VIDEO_URL.into(),
            video_url: Some(MultimodalVideoUrl {
                url: url.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SparseEmbeddingInput {
    #[serde(rename = "type")]
    pub kind: String,
}

impl SparseEmbeddingInput {
    pub fn enabled() -> Self {
        Self {
            kind: "enabled".into(),
        }
    }

    pub fn disabled() -> Self {
        Self {
            kind: "disabled".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultiEmbeddingConfig {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression: Option<String>,
}

impl MultiEmbeddingConfig {
    pub fn enabled() -> Self {
        Self {
            kind: "enabled".into(),
            compression: None,
        }
    }

    pub fn disabled() -> Self {
        Self {
            kind: "disabled".into(),
            compression: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MultiModalEmbeddingRequest {
    pub input: Vec<MultimodalEmbeddingInput>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparse_embedding: Option<SparseEmbeddingInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multi_embedding: Option<MultiEmbeddingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl MultiModalEmbeddingRequest {
    pub fn new(model: impl Into<String>, input: Vec<MultimodalEmbeddingInput>) -> Self {
        Self {
            input,
            model: model.into(),
            ..Default::default()
        }
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.model.is_empty() {
            return Err(Error::InvalidRequest("model is empty".into()));
        }
        if self.input.is_empty() {
            return Err(Error::InvalidRequest("input is empty".into()));
        }
        for (idx, item) in self.input.iter().enumerate() {
            match item.kind.as_str() {
                MULTIMODAL_INPUT_TEXT if item.text.is_none() => {
                    return Err(Error::InvalidRequest(format!(
                        "input[{idx}]: text is missing"
                    )))
                }
                MULTIMODAL_INPUT_IMAGE_URL if item.image_url.is_none() => {
                    return Err(Error::InvalidRequest(format!(
                        "input[{idx}]: image_url is missing"
                    )))
                }
                MULTIMODAL_INPUT_VIDEO_URL if item.video_url.is_none() => {
                    return Err(Error::InvalidRequest(format!(
                        "input[{idx}]: video_url is missing"
                    )))
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SparseEmbedding {
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalEmbedding {
    #[serde(default, deserialize_with = "deserialize_embedding")]
    pub embedding: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparse_embedding: Option<Vec<SparseEmbedding>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multi_embedding: Option<Value>,
    #[serde(default)]
    pub object: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalEmbeddingPromptTokensDetail {
    #[serde(default)]
    pub text_tokens: i64,
    #[serde(default)]
    pub image_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MultimodalEmbeddingUsage {
    #[serde(default)]
    pub prompt_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub prompt_tokens_details: MultimodalEmbeddingPromptTokensDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MultimodalEmbeddingResponse {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub object: String,
    #[serde(default)]
    pub data: MultimodalEmbedding,
    #[serde(default)]
    pub usage: MultimodalEmbeddingUsage,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
