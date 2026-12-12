//! ArcGIS Online organization AI utility-service handles.
//!
//! Text analysis and translation, image analysis and OCR, audio
//! transcription and speech synthesis, and document analysis. Prompts are
//! typed [`Prompt`] values and every operation returns a typed
//! [`AiResponse`].

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ArcGis, Error, Json, RestEndpoint};

mod audio;
mod file;
mod image;
mod text;

pub use audio::{Audio, SpeechRate};
pub use file::File;
pub use image::Image;
pub use text::Text;

/// One AI utility-service prompt.
///
/// `key` is **your own arbitrary label** - any string you choose. The service
/// echoes it back on the matching [`AiResponse`] entry so multi-prompt
/// requests can be correlated with their answers; it is not a service-defined
/// option. Construct from a `&str`/`String` for a keyless prompt (the service
/// auto-generates `key:1` / `unique_string_N`), or use [`Prompt::keyed`] to
/// name the result.
///
/// ```
/// use arcrst::ai::Prompt;
///
/// let sentiment = Prompt::keyed("sentiment", "Classify the sentiment of this text.");
/// let unnamed: Prompt = "List the colors in this image".into();
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    /// Optional key naming this prompt's result.
    pub key: Option<String>,
    /// The natural-language instruction.
    pub context: String,
}

impl Prompt {
    /// Creates a keyless prompt.
    pub fn new(context: impl Into<String>) -> Self {
        Self {
            key: None,
            context: context.into(),
        }
    }

    /// Creates a prompt whose result is keyed by `key`.
    pub fn keyed(key: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            key: Some(key.into()),
            context: context.into(),
        }
    }
}

impl From<&str> for Prompt {
    fn from(context: &str) -> Self {
        Self {
            key: None,
            context: context.to_owned(),
        }
    }
}

impl From<String> for Prompt {
    fn from(context: String) -> Self {
        Self { key: None, context }
    }
}

/// One entry of an [`AiResponse::results`] list.
#[derive(Clone, Debug, Deserialize)]
pub struct AiAnalysis {
    /// Whether this prompt's analysis succeeded.
    #[serde(default)]
    pub success: bool,
    /// The value returned by the service for this prompt.
    #[serde(default)]
    pub value: Option<Value>,
    /// The key of the prompt that produced this result.
    #[serde(default)]
    pub key: Option<String>,
    /// Additional service-specific fields, preserved losslessly.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// Typed response for every AI utility-service operation.
#[derive(Clone, Debug, Deserialize)]
pub struct AiResponse {
    /// One result per prompt submitted.
    #[serde(default)]
    pub results: Vec<AiAnalysis>,
    /// Additional service-specific fields, preserved losslessly.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// Organization-configured ArcGIS AI utility services.
#[derive(Clone)]
pub struct Ai {
    client: ArcGis,
    base_url: String,
    api: BTreeMap<String, String>,
}

impl Ai {
    pub(crate) fn new(client: ArcGis, base_url: String, api: BTreeMap<String, String>) -> Self {
        Self {
            client,
            base_url,
            api,
        }
    }

    /// Returns text analysis and translation operations.
    pub fn text(&self) -> Text {
        Text::new(self.clone())
    }

    /// Returns image analysis and OCR operations.
    pub fn image(&self) -> Image {
        Image::new(self.clone())
    }

    /// Returns audio transcription and speech synthesis operations.
    pub fn audio(&self) -> Audio {
        Audio::new(self.clone())
    }

    /// Returns document/file analysis operations.
    pub fn file(&self) -> File {
        File::new(self.clone())
    }

    pub(super) fn endpoint(&self, operation: &str) -> RestEndpoint {
        let path = self.api.get(operation).map_or(operation, String::as_str);
        let url = format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            path.trim_matches('/')
        );
        RestEndpoint::new(self.client.clone(), url)
    }
}

/// Builds the documented AI utility-service request body.
///
/// `input` is the analyzed text, image URL, audio URL, or file URL; `prompts
/// is the typed prompt list. Unkeyed prompts receive generated keys following
/// the Python API convention (`key:1` for a single prompt,
/// `unique_string_{index}` for lists).
///
/// Rejects empty prompt lists and empty prompt contexts client-side - the
/// service answers both with an opaque 400.
pub(super) fn analysis_body(input: String, prompts: &[Prompt]) -> Result<Json, Error> {
    if prompts.is_empty() {
        return Err(Error::InvalidRequest(
            "AI analysis requires at least one prompt",
        ));
    }
    if prompts
        .iter()
        .any(|prompt| prompt.context.trim().is_empty())
    {
        return Err(Error::InvalidRequest(
            "each AI prompt must have a non-empty context value",
        ));
    }
    let data: Vec<Value> = prompts
        .iter()
        .enumerate()
        .map(|(index, prompt)| {
            let key = prompt.key.clone().unwrap_or_else(|| {
                if prompts.len() == 1 {
                    "key:1".to_owned()
                } else {
                    format!("unique_string_{index}")
                }
            });
            json!({"key": key, "context": prompt.context})
        })
        .collect();
    Ok(json!({"input": input, "data": data}))
}

/// Serializes one culture field when present.
pub(super) fn culture_body(
    mut body: Json,
    from_language: Option<&str>,
    to_language: Option<&str>,
) -> Json {
    if let Some(language) = from_language {
        body["inputCulture"] = Value::String(language.to_owned());
    }
    if let Some(language) = to_language {
        body["outputCulture"] = Value::String(language.to_owned());
    }
    body
}
