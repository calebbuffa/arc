use std::future::Future;

use serde_json::json;

use super::{Ai, AiResponse, Prompt, culture_body};
use crate::Error;

/// ArcGIS text AI operations.
#[derive(Clone)]
pub struct Text {
    ai: Ai,
}

impl Text {
    pub(super) fn new(ai: Ai) -> Self {
        Self { ai }
    }

    /// Analyzes text using the organization-configured AI service.
    ///
    /// One input text plus one or more
    /// prompts, with optional input and output language cultures.
    pub fn analyze(
        &self,
        text: impl Into<String>,
        prompts: impl IntoIterator<Item = impl Into<Prompt>>,
        from_language: Option<&str>,
        to_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let prompts: Vec<Prompt> = prompts.into_iter().map(Into::into).collect();
        let input = text.into();
        let ai = self.ai.clone();
        async move {
            let body = culture_body(
                super::analysis_body(input, &prompts)?,
                from_language,
                to_language,
            );
            ai.endpoint("text_analyze").post_json("", &body).await
        }
    }

    /// Translates text records with the organization-configured AI service.
    ///
    /// One or more input texts translated into
    /// each output language, with an optional source culture.
    pub fn translate(
        &self,
        texts: impl IntoIterator<Item = impl Into<String>>,
        output_languages: Vec<String>,
        from_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let texts: Vec<String> = texts.into_iter().map(Into::into).collect();
        let input = if texts.len() == 1 {
            json!(texts[0])
        } else {
            json!(texts)
        };
        let mut body = json!({
            "input": input,
            "outputCultures": output_languages,
        });
        if let Some(language) = from_language {
            body["inputCulture"] = json!(language);
        }
        self.ai.endpoint("text_translate").post_json("", &body)
    }
}
