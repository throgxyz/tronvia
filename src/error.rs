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
        /// Delay from a Retry-After delta or HTTP date, when available.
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
    /// Execution failed while waiting with [`crate::PendingTransaction::require_success`].
    #[error("transaction {} failed during execution", .0.tx_id)]
    Reverted(Box<tron_rpc_types::TransactionInfo>),
    /// The first receipt did not arrive before the polling deadline.
    #[error("timed out waiting for receipt of {tx_id}")]
    ConfirmationTimeout {
        /// Transaction to look up again.
        tx_id: TxId,
        /// Latest transient polling failure, if any.
        #[source]
        last_error: Option<Box<Self>>,
    },
    /// A required block was absent from the RPC endpoint.
    #[cfg(feature = "jsonrpc")]
    #[error("JSON-RPC block not found")]
    RpcBlockNotFound,
    /// The RPC endpoint knows this transaction but cannot locate its block.
    #[cfg(feature = "jsonrpc")]
    #[error("JSON-RPC transaction {tx_id} has no known block")]
    RpcTransactionUnlocated {
        /// ID of the transaction being queried.
        tx_id: TxId,
    },
    /// An eth_call or eth_estimateGas failure with additional server data.
    #[cfg(feature = "jsonrpc")]
    #[error("JSON-RPC {code}: {message}")]
    JsonRpcExecution {
        /// JSON-RPC error code. java-tron uses 3 for a VM revert.
        code: i64,
        /// Server-provided message.
        message: String,
        /// Raw JSON-RPC error.data, retained for custom errors and gateway-specific details.
        data: Box<serde_json::Value>,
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
    /// Decode java-tron code 3 revert bytes, preserving an empty `0x` payload.
    /// Returns None for other errors or non-hex data. Raw data remains available
    /// on [`Error::JsonRpcExecution`].
    #[cfg(feature = "jsonrpc")]
    pub fn rpc_revert_data(&self) -> Option<tron_primitives::Bytes> {
        let Self::JsonRpcExecution { code: 3, data, .. } = self else {
            return None;
        };
        hex::decode(data.as_str()?.strip_prefix("0x")?).ok().map(Into::into)
    }

    /// The transaction ID associated with the failure, when known.
    pub const fn tx_id(&self) -> Option<TxId> {
        match self {
            #[cfg(feature = "jsonrpc")]
            Self::RpcTransactionUnlocated { tx_id } => Some(*tx_id),
            Self::BroadcastUnconfirmed { tx_id, .. } => Some(*tx_id),
            Self::ConfirmationTimeout { tx_id, .. } => Some(*tx_id),
            Self::Reverted(info) => Some(info.tx_id),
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
