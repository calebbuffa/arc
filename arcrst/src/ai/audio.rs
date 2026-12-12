use std::future::Future;

use serde_json::json;

use super::{Ai, AiResponse, culture_body};
use crate::Error;

/// Output speech rate for [`Audio::generate_speech`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechRate {
    /// Extra slow speech rate.
    XSlow,
    /// Slow speech rate.
    Slow,
    /// Medium speech rate (service default).
    Medium,
    /// Fast speech rate.
    Fast,
    /// Extra fast speech rate.
    XFast,
}

impl SpeechRate {
    /// The wire value sent to the service.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::XSlow => "x-slow",
            Self::Slow => "slow",
            Self::Medium => "medium",
            Self::Fast => "fast",
            Self::XFast => "x-fast",
        }
    }
}

/// ArcGIS audio AI operations.
#[derive(Clone)]
pub struct Audio {
    ai: Ai,
}

impl Audio {
    pub(super) fn new(ai: Ai) -> Self {
        Self { ai }
    }

    /// Transcribes an audio URL or base64 payload.
    ///
    /// A hosted audio URL or Base64 payload with an optional source culture.
    pub fn transcribe(
        &self,
        audio: impl Into<String>,
        from_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let body = culture_body(json!({"input": audio.into()}), from_language, None);
        self.ai.endpoint("audio_transcribe").post_json("", &body)
    }

    /// Generates speech from text.
    ///
    /// The synthesized audio payload is
    /// returned in each result's `value` field.
    pub fn generate_speech(
        &self,
        text: impl Into<String>,
        from_language: Option<&str>,
        speech_rate: Option<SpeechRate>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let mut body = json!({"input": text.into()});
        if let Some(rate) = speech_rate {
            body["outputSpeechRate"] = json!(rate.as_str());
        }
        let body = culture_body(body, from_language, None);
        self.ai.endpoint("audio_speech").post_json("", &body)
    }
}
