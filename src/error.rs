use std::{fmt::Display, time::Duration};

use reqwest::StatusCode;
use thiserror::Error;
use tron_primitives::TxId;
use tron_rpc_types::ResponseError;

/// Failure returned by a TRON HTTP endpoint or by the client.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The request parameters or client configuration are invalid.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The HTTP request failed before a usable response was received.
    #[error(transparent)]
    Request(reqwest::Error),
    /// The endpoint returned an unsuccessful HTTP status.
    #[error("HTTP {status}")]
    Http {
        /// Status received from the endpoint.
        status: StatusCode,
        /// Server-provided retry delay when available in seconds.
        retry_after: Option<Duration>,
    },
    /// The node or indexer rejected the request in its response body.
    #[error("node rejected the request: {0}")]
    NodeError(String),
    /// The response could not be decoded or does not match the request.
    #[error("malformed response: {0}")]
    Malformed(String),
    /// The requested operation is unsupported by the client or node.
    #[error("unsupported operation: {0}")]
    Unsupported(String),
    /// Both the dedicated estimator and constant call failed.
    #[error("energy estimation failed ({estimator}), constant call failed ({source})")]
    EnergyEstimation {
        /// Original failure of the dedicated estimator.
        estimator: Box<Self>,
        /// Failure of the fallback simulation.
        #[source]
        source: Box<Self>,
    },
    /// Broadcast may have reached the node. The transaction should be looked up by ID.
    #[error("broadcast of {tx_id} was not acknowledged: {source}")]
    BroadcastUnconfirmed {
        /// Locally computed ID of the signed transaction.
        tx_id: TxId,
        /// Failure to obtain a trustworthy acknowledgement.
        #[source]
        source: Box<Self>,
    },
    /// The signer could not sign the transaction.
    #[error(transparent)]
    Signer(#[from] tron_signer::SignerError),
    /// The first receipt did not arrive before the polling deadline.
    #[error("timed out waiting for receipt of {tx_id}")]
    ConfirmationTimeout {
        /// Transaction to look up again.
        tx_id: TxId,
        /// Latest transient polling failure, if any.
        #[source]
        last_error: Option<Box<Self>>,
    },
    /// The JSON-RPC server returned a protocol error.
    #[cfg(feature = "jsonrpc")]
    #[error("JSON-RPC {code}: {message}")]
    JsonRpc {
        /// JSON-RPC error code.
        code: i64,
        /// Server-provided message.
        message: String,
    },
}

impl Error {
    /// The transaction ID available for recovery after an uncertain outcome.
    pub const fn tx_id(&self) -> Option<TxId> {
        match self {
            Self::BroadcastUnconfirmed { tx_id, .. } => Some(*tx_id),
            Self::ConfirmationTimeout { tx_id, .. } => Some(*tx_id),
            _ => None,
        }
    }

    /// HTTP status, when the server returned an unsuccessful status.
    pub const fn status_code(&self) -> Option<StatusCode> {
        match self {
            Self::Http { status, .. } => Some(*status),
            Self::EnergyEstimation { source, .. } => source.status_code(),
            _ => None,
        }
    }

    /// Whether a read may succeed when attempted again.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Http { status, .. } => {
                matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
            }
            Self::EnergyEstimation { source, .. } => source.is_retryable(),
            Self::Request(error) => error.is_connect() || error.is_timeout() || error.is_body(),
            _ => false,
        }
    }

    pub(crate) fn malformed(message: impl Display) -> Self {
        Self::Malformed(message.to_string())
    }

    pub(crate) fn invalid(message: impl Display) -> Self {
        Self::InvalidInput(message.to_string())
    }
}

impl From<ResponseError> for Error {
    fn from(error: ResponseError) -> Self {
        match error {
            ResponseError::NodeError(message) => Self::NodeError(message),
            _ => Self::malformed(error),
        }
    }
}

impl From<prost::DecodeError> for Error {
    fn from(error: prost::DecodeError) -> Self {
        Self::malformed(error)
    }
}

/// Result returned by the client and its component APIs.
pub type Result<T> = std::result::Result<T, Error>;
