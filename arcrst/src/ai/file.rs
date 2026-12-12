use std::future::Future;

use super::{Ai, AiResponse, Prompt, culture_body};
use crate::Error;

/// ArcGIS file AI operations.
#[derive(Clone)]
pub struct File {
    ai: Ai,
}

impl File {
    pub(super) fn new(ai: Ai) -> Self {
        Self { ai }
    }

    /// Analyzes a file URL or base64 payload.
    ///
    /// A hosted PDF or Base64 payload, one or more prompts, and optional language cultures.
    pub fn analyze(
        &self,
        file: impl Into<String>,
        prompts: impl IntoIterator<Item = impl Into<Prompt>>,
        from_language: Option<&str>,
        to_language: Option<&str>,
    ) -> impl Future<Output = Result<AiResponse, Error>> + Send {
        let prompts: Vec<Prompt> = prompts.into_iter().map(Into::into).collect();
        let input = file.into();
        let ai = self.ai.clone();
        async move {
            let body = culture_body(
                super::analysis_body(input, &prompts)?,
                from_language,
                to_language,
            );
            ai.endpoint("file_analyze").post_json("", &body).await
        }
    }
}
