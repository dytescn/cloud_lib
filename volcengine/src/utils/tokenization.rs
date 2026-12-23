use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum TokenizationText {
    Strings(Vec<String>),
    String(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenizationRequest {
    pub text: TokenizationText,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
}

impl TokenizationRequest {
    pub fn strings(model: impl Into<String>, text: Vec<impl Into<String>>) -> Self {
        Self {
            text: TokenizationText::Strings(text.into_iter().map(Into::into).collect()),
            model: model.into(),
            user: None,
        }
    }

    pub fn string(model: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            text: TokenizationText::String(text.into()),
            model: model.into(),
            user: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Tokenization {
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub object: String,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default)]
    pub token_ids: Vec<i64>,
    #[serde(default)]
    pub offset_mapping: Vec<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenizationResponse {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub object: String,
    #[serde(default)]
    pub data: Vec<Tokenization>,
}
