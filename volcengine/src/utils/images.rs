use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RESPONSE_FORMAT_B64_JSON: &str = "b64_json";
pub const RESPONSE_FORMAT_URL: &str = "url";
pub const SIZE_ADAPTIVE: &str = "adaptive";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct OptimizePromptOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SequentialImageGenerationOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_images: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct BoundingBox {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absolute: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normalized: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Image {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b64_json: Option<String>,
    #[serde(default)]
    pub size: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounding_box: Option<BoundingBox>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ToolUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_search: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GenerateImagesUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_images: Option<i64>,
    #[serde(default)]
    pub generated_images: i64,
    #[serde(default)]
    pub output_tokens: i64,
    #[serde(default)]
    pub total_tokens: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_usage: Option<ToolUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GenerateImagesError {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ContentGenerationTool {
    #[serde(rename = "type")]
    pub kind: String,
}

/// 图片生成请求。`image` 支持字符串 URL / base64、字符串数组或 `Image` 对象数组。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GenerateImagesRequest {
    pub model: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guidance_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimize_prompt: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimize_prompt_options: Option<OptimizePromptOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequential_image_generation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequential_image_generation_options: Option<SequentialImageGenerationOptions>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ContentGenerationTool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_decomposition: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl GenerateImagesRequest {
    pub fn new(model: impl Into<String>, prompt: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            prompt: prompt.into(),
            ..Default::default()
        }
    }

    pub fn image_url(mut self, url: impl Into<String>) -> Self {
        self.image = Some(Value::String(url.into()));
        self
    }

    pub fn image(mut self, image: Value) -> Self {
        self.image = Some(image);
        self
    }

    pub fn response_format(mut self, format: impl Into<String>) -> Self {
        self.response_format = Some(format.into());
        self
    }

    pub fn size(mut self, size: impl Into<String>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn seed(mut self, seed: i64) -> Self {
        self.seed = Some(seed);
        self
    }

    pub fn watermark(mut self, watermark: bool) -> Self {
        self.watermark = Some(watermark);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImagesResponse {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub data: Vec<Image>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<GenerateImagesUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<GenerateImagesError>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ContentGenerationTool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImagesStreamResponse {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub image_index: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b64_json: Option<String>,
    #[serde(default)]
    pub size: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<GenerateImagesUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<GenerateImagesError>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ContentGenerationTool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// 图片生成流式响应读取器。
pub struct ImageGenerationStream {
    inner: crate::utils::stream::SseReader,
    done: bool,
    empty_messages_limit: usize,
    pub request_id: String,
}

impl ImageGenerationStream {
    pub(crate) fn new(
        reader: crate::utils::stream::SseReader,
        empty_messages_limit: usize,
        request_id: String,
    ) -> Self {
        Self {
            inner: reader,
            done: false,
            empty_messages_limit,
            request_id,
        }
    }

    pub fn from_reader(reader: impl std::io::Read + Send + Sync + 'static) -> Self {
        Self::new(crate::utils::stream::SseReader::new(reader), 300, String::new())
    }

    pub fn is_finished(&self) -> bool {
        self.done
    }

    pub fn recv(&mut self) -> Result<Option<ImagesStreamResponse>, crate::Error> {
        if self.done {
            return Ok(None);
        }
        let mut empty = 0usize;
        loop {
            let event = match self.inner.next_event()? {
                Some(event) => event,
                None => {
                    self.done = true;
                    return Ok(None);
                }
            };
            let data = event.data.trim();
            if data.is_empty() {
                empty += 1;
                if empty > self.empty_messages_limit {
                    return Err(crate::Error::InvalidRequest(
                        "stream has sent too many empty messages".into(),
                    ));
                }
                continue;
            }
            if data == "[DONE]" {
                self.done = true;
                return Ok(None);
            }
            if let Some(api_err) = crate::utils::stream::extract_stream_error(data, &self.request_id)? {
                self.done = true;
                return Err(crate::Error::Api(api_err));
            }
            let chunk: ImagesStreamResponse = serde_json::from_str(data)?;
            return Ok(Some(chunk));
        }
    }
}

impl Iterator for ImageGenerationStream {
    type Item = Result<ImagesStreamResponse, crate::Error>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.recv() {
            Ok(Some(chunk)) => Some(Ok(chunk)),
            Ok(None) => None,
            Err(err) => {
                self.done = true;
                Some(Err(err))
            }
        }
    }
}
