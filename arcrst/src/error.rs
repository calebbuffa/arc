use thiserror::Error;

/// ArcGIS's JSON error payload.
#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq)]
pub struct ArcGisErrorEnvelope {
    /// Server-defined error code.
    pub code: Option<i64>,
    /// Primary error message.
    pub message: String,
    /// Additional error details.
    #[serde(default)]
    pub details: Vec<String>,
    /// Some endpoints use this instead of `message`.
    pub description: Option<String>,
}

/// Errors reported by arcrst.
#[derive(Debug, Error)]
pub enum Error {
    /// The shared authentication provider rejected or failed to authenticate a request.
    #[error("ArcGIS authentication failed: {0}")]
    Authentication(#[from] arcauth::provider::Error),
    /// Geometry-related error.
    #[error("Geometry error: {0}")]
    Geometry(String),
    /// Caller-supplied transport failed.
    #[error("ArcGIS transport failed: {0}")]
    Transport(String),
    /// The server returned an ArcGIS JSON error envelope.
    #[error("ArcGIS service error at HTTP status {status}: {error:?}")]
    Service {
        /// HTTP status returned with the ArcGIS envelope.
        status: u16,
        /// Service-defined error details.
        error: ArcGisErrorEnvelope,
    },
    /// A non-success HTTP response without an ArcGIS JSON error envelope.
    #[error("ArcGIS HTTP request failed with status {status}")]
    HttpStatus {
        /// HTTP status code.
        status: u16,
    },
    /// A successful response was not valid JSON for the requested operation.
    #[error("invalid ArcGIS JSON response: {0}")]
    Json(#[from] serde_json::Error),
    /// A request cannot be represented by the REST operation.
    #[error("invalid ArcGIS request: {0}")]
    InvalidRequest(&'static str),
    /// A syntactically valid response omitted a field required by the operation.
    #[error("invalid ArcGIS response: {0}")]
    InvalidResponse(&'static str),
}

impl From<arcauth::InvalidCredential> for Error {
    fn from(error: arcauth::InvalidCredential) -> Self {
        Self::InvalidRequest(error.0)
    }
}
