use std::future::Future;

use super::{Ai, AiResponse, Prompt, culture_body};
use crate::Error;

/// ArcGIS image AI operations.
#[derive(Clone)]
pub struct Image {
    ai: Ai,
}

impl Image {
    pub(super) fn new(ai: Ai) -> Self {
        Self { ai }
    }

    /// Analyzes an image with AI models (object detection, description,
    /// segmentation).
    ///
    /// A hosted image URL or Base64 payload, one or more prompts, and optional language cultures.
    pub fn analyze(
        &self,
        image: impl Into<String>,
        prompts: impl IntoIterator<Item = impl Into<Prompt>>,
        from_language: Option<&str>,
        to_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let prompts: Vec<Prompt> = prompts.into_iter().map(Into::into).collect();
        let input = image.into();
        let ai = self.ai.clone();
        async move {
            let body = culture_body(
                super::analysis_body(input, &prompts)?,
                from_language,
                to_language,
            );
            ai.endpoint("image_analyze").post_json("", &body).await
        }
    }

    /// Extracts text from an image using organization AI OCR.
    pub fn extract_text(
        &self,
        image: impl Into<String>,
        prompts: impl IntoIterator<Item = impl Into<Prompt>>,
        from_language: Option<&str>,
        to_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let prompts: Vec<Prompt> = prompts.into_iter().map(Into::into).collect();
        let input = image.into();
        let ai = self.ai.clone();
        async move {
            let body = culture_body(
                super::analysis_body(input, &prompts)?,
                from_language,
                to_language,
            );
            ai.endpoint("image_extract").post_json("", &body).await
        }
    }
}
