use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::utils::files::FileSource;

pub const RESPONSE_FORMAT_JSON: &str = "json";
pub const RESPONSE_FORMAT_TEXT: &str = "text";
pub const RESPONSE_FORMAT_SRT: &str = "srt";
pub const RESPONSE_FORMAT_VERBOSE_JSON: &str = "verbose_json";
pub const RESPONSE_FORMAT_VTT: &str = "vtt";

pub const SPEECH_FORMAT_MP3: &str = "mp3";
pub const SPEECH_FORMAT_OPUS: &str = "opus";
pub const SPEECH_FORMAT_AAC: &str = "aac";
pub const SPEECH_FORMAT_FLAC: &str = "flac";
pub const SPEECH_FORMAT_WAV: &str = "wav";
pub const SPEECH_FORMAT_PCM: &str = "pcm";

/// `POST /audio/speech` 请求：文本转语音。
#[derive(Debug, Clone, Serialize, Default)]
pub struct SpeechRequest {
    pub model: String,
    pub input: String,
    pub voice: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_format: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl SpeechRequest {
    pub fn new(
        model: impl Into<String>,
        input: impl Into<String>,
        voice: impl Into<String>,
    ) -> Self {
        Self {
            model: model.into(),
            input: input.into(),
            voice: voice.into(),
            ..Default::default()
        }
    }

    pub fn instructions(mut self, instructions: impl Into<String>) -> Self {
        self.instructions = Some(instructions.into());
        self
    }

    pub fn response_format(mut self, format: impl Into<String>) -> Self {
        self.response_format = Some(format.into());
        self
    }

    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = Some(speed);
        self
    }

    pub fn stream_format(mut self, stream_format: impl Into<String>) -> Self {
        self.stream_format = Some(stream_format.into());
        self
    }
}

/// `POST /audio/transcriptions` 请求。
#[derive(Debug, Clone, Default)]
pub struct TranscriptionRequest {
    pub file: Option<FileSource>,
    pub model: String,
    pub language: Option<String>,
    pub prompt: Option<String>,
    pub response_format: Option<String>,
    pub temperature: Option<f32>,
    /// 例如 `["segment", "word"]`，仅在部分 `response_format` 下生效。
    pub timestamp_granularities: Vec<String>,
    /// 额外的文本表单字段。
    pub extra_fields: BTreeMap<String, String>,
}

impl TranscriptionRequest {
    pub fn new(model: impl Into<String>, file: FileSource) -> Self {
        Self {
            file: Some(file),
            model: model.into(),
            ..Default::default()
        }
    }

    pub fn bytes(
        model: impl Into<String>,
        file_name: impl Into<String>,
        data: impl Into<Vec<u8>>,
    ) -> Self {
        Self::new(model, FileSource::bytes(file_name, data.into()))
    }

    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    pub fn prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = Some(prompt.into());
        self
    }

    pub fn response_format(mut self, format: impl Into<String>) -> Self {
        self.response_format = Some(format.into());
        self
    }

    pub fn temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn timestamp_granularity(mut self, granularity: impl Into<String>) -> Self {
        self.timestamp_granularities.push(granularity.into());
        self
    }
}

/// `POST /audio/translations` 请求：把音频翻译为英文文本。
#[derive(Debug, Clone, Default)]
pub struct TranslationRequest {
    pub file: Option<FileSource>,
    pub model: String,
    pub prompt: Option<String>,
    pub response_format: Option<String>,
    pub temperature: Option<f32>,
    pub extra_fields: BTreeMap<String, String>,
}

impl TranslationRequest {
    pub fn new(model: impl Into<String>, file: FileSource) -> Self {
        Self {
            file: Some(file),
            model: model.into(),
            ..Default::default()
        }
    }

    pub fn bytes(
        model: impl Into<String>,
        file_name: impl Into<String>,
        data: impl Into<Vec<u8>>,
    ) -> Self {
        Self::new(model, FileSource::bytes(file_name, data.into()))
    }

    pub fn prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = Some(prompt.into());
        self
    }

    pub fn response_format(mut self, format: impl Into<String>) -> Self {
        self.response_format = Some(format.into());
        self
    }

    pub fn temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TranscriptionSegment {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub seek: i64,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_logprob: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compression_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_speech_prob: Option<f64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TranscriptionWord {
    #[serde(default)]
    pub word: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TranscriptionResponse {
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<TranscriptionSegment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<TranscriptionWord>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl TranscriptionResponse {
    pub fn from_body(body: &[u8]) -> Result<Self, crate::Error> {
        match serde_json::from_slice::<TranscriptionResponse>(body) {
            Ok(response) => Ok(response),
            Err(_) => Ok(TranscriptionResponse {
                text: String::from_utf8_lossy(body).into_owned(),
                ..Default::default()
            }),
        }
    }
}
