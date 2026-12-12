use std::{future::Future, pin::Pin, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, RestEndpoint};

/// Lossless JSON used by version-dependent ArcGIS REST operations.
pub type Json = Value;

/// Standard ArcGIS operation acknowledgement.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct OperationResult {
    /// ArcGIS operation status, usually `"success"`.
    pub status: Option<String>,
    /// Preserves operation-specific fields.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// An asynchronously executing ArcGIS REST job.
#[derive(Clone)]
pub struct ArcGisJob {
    endpoint: RestEndpoint,
    job_id: String,
}

/// Asynchronous delay supplied by an application runtime.
pub trait JobSleeper: Send + Sync {
    /// Waits for one polling interval.
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// Bounds and configures an ArcGIS asynchronous job wait.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobWaitOptions {
    pub max_polls: u32,
    pub poll_interval: Duration,
}

impl Default for JobWaitOptions {
    fn default() -> Self {
        Self {
            max_polls: 1_000,
            poll_interval: Duration::from_secs(1),
        }
    }
}

impl ArcGisJob {
    /// Creates a handle for a job returned by an ArcGIS asynchronous operation.
    pub fn new(endpoint: RestEndpoint, job_id: impl Into<String>) -> Self {
        Self {
            endpoint,
            job_id: job_id.into(),
        }
    }

    /// Returns the service-assigned job identifier.
    pub fn id(&self) -> &str {
        &self.job_id
    }

    /// Retrieves the current job state without polling or sleeping.
    pub fn status<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        let endpoint = self.endpoint.clone();
        let operation = format!("jobs/{}", self.job_id);
        async move { endpoint.get_json(&operation, &[]).await }
    }

    /// Retrieves a named job result.
    pub fn result<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        let endpoint = self.endpoint.clone();
        let operation = format!("jobs/{}/results/{name}", self.job_id);
        async move { endpoint.get_json(&operation, &[]).await }
    }

    /// Cancels the remote job when its service supports cancellation.
    pub fn cancel(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        let endpoint = self.endpoint.clone();
        let operation = format!("jobs/{}/cancel", self.job_id);
        async move { endpoint.post_form_json(&operation, &[]).await }
    }

    /// Polls a job to a terminal ArcGIS state using an application-provided
    /// timer. It owns the ArcGIS status names and URL conventions, while the
    /// application retains runtime scheduling policy.
    pub async fn wait<'a, S: JobSleeper>(
        &'a self,
        sleeper: &'a S,
        options: JobWaitOptions,
    ) -> Result<Json, Error> {
        for poll in 0..options.max_polls {
            let status: Json = self.status().await?;
            match status.get("jobStatus").and_then(Value::as_str) {
                Some("esriJobSucceeded") => return Ok(status),
                Some("esriJobFailed") | Some("esriJobCancelled") | Some("esriJobTimedOut") => {
                    return Err(Error::InvalidResponse(
                        "ArcGIS asynchronous job reached a non-success terminal state",
                    ));
                }
                Some(_) => {
                    if poll + 1 < options.max_polls {
                        sleeper.sleep(options.poll_interval).await;
                    }
                }
                None => {
                    return Err(Error::InvalidResponse(
                        "ArcGIS asynchronous job response omitted jobStatus",
                    ));
                }
            }
        }
        Err(Error::InvalidResponse(
            "ArcGIS asynchronous job reached the configured polling limit",
        ))
    }
}

/// Builds a conventional ArcGIS parameter list from an open JSON object.
pub fn json_fields(parameters: &serde_json::Map<String, Value>) -> Vec<(String, String)> {
    parameters
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Value::String(value) => value.clone(),
                _ => value.to_string(),
            };
            (key.clone(), value)
        })
        .collect()
}
