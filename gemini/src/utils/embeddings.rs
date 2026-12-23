use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::utils::generative::Content;

pub const TASK_RETRIEVAL_QUERY: &str = "RETRIEVAL_QUERY";
pub const TASK_RETRIEVAL_DOCUMENT: &str = "RETRIEVAL_DOCUMENT";
pub const TASK_SEMANTIC_SIMILARITY: &str = "SEMANTIC_SIMILARITY";
pub const TASK_CLASSIFICATION: &str = "CLASSIFICATION";
pub const TASK_CLUSTERING: &str = "CLUSTERING";
pub const TASK_QUESTION_ANSWERING: &str = "QUESTION_ANSWERING";
pub const TASK_FACT_VERIFICATION: &str = "FACT_VERIFICATION";
pub const TASK_CODE_RETRIEVAL_QUERY: &str = "CODE_RETRIEVAL_QUERY";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EmbedContentRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub content: Content,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dimensionality: Option<i64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl EmbedContentRequest {
    pub fn new(content: Content) -> Self {
        Self {
            content,
            ..Default::default()
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new(Content::text(text))
    }

    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn task_type(mut self, task_type: impl Into<String>) -> Self {
        self.task_type = Some(task_type.into());
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn output_dimensionality(mut self, dim: i64) -> Self {
        self.output_dimensionality = Some(dim);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ContentEmbedding {
    #[serde(default)]
    pub values: Vec<f32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ContentEmbedding {
    pub fn values(&self) -> &[f32] {
        &self.values
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EmbedContentUsageMetadata {
    #[serde(default)]
    pub prompt_token_count: i64,
    #[serde(default)]
    pub total_token_count: i64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EmbedContentResponse {
    #[serde(default)]
    pub embedding: ContentEmbedding,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_metadata: Option<EmbedContentUsageMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_version: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchEmbedContentsRequest {
    pub requests: Vec<EmbedContentRequest>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl BatchEmbedContentsRequest {
    pub fn new(requests: Vec<EmbedContentRequest>) -> Self {
        Self {
            requests,
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BatchEmbedContentsResponse {
    #[serde(default)]
    pub embeddings: Vec<ContentEmbedding>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
