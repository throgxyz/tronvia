use std::marker::PhantomData;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::JsonRpc;
use crate::{Error, Result};

/// Log selection using JSON-RPC hex strings and block tags.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LogFilter {
    /// Inclusive lower block bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_block: Option<String>,
    /// Inclusive upper block bound.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_block: Option<String>,
    /// A single block, mutually exclusive with range bounds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_hash: Option<String>,
    /// Allowed contract addresses. Empty matches all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub address: Vec<String>,
    /// Alternatives at each position. None matches any topic at that position.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<Option<Vec<String>>>,
}

impl LogFilter {
    fn validate(&self) -> Result<()> {
        if self.block_hash.is_some() && (self.from_block.is_some() || self.to_block.is_some()) {
            return Err(Error::invalid("blockHash cannot be combined with a block range"));
        }
        Ok(())
    }
}

/// An event log with the endpoint's original hexadecimal encodings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct RpcLog {
    /// Emitting contract.
    pub address: String,
    /// Indexed event topics.
    pub topics: Vec<String>,
    /// Unindexed event data.
    pub data: String,
    /// Whether the log was removed by a chain reorganization.
    pub removed: bool,
    /// Block hash when mined.
    pub block_hash: Option<String>,
    /// Block height when mined.
    pub block_number: Option<String>,
    /// Block timestamp when supplied by the node.
    pub block_timestamp: Option<String>,
    /// Transaction containing the log.
    pub transaction_hash: Option<String>,
    /// Transaction position within the block.
    pub transaction_index: Option<String>,
    /// Log position within the block.
    pub log_index: Option<String>,
}

/// Node-assigned filter identifier carrying its expected change type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterId<T>(String, PhantomData<T>);

impl<T> FilterId<T> {
    /// Pass this value to [JsonRpc::uninstall_filter] on the same endpoint.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl JsonRpc {
    /// Install a filter whose changes are block hashes.
    pub async fn install_block_filter(&self) -> Result<FilterId<String>> {
        Ok(FilterId(self.new_block_filter().await?, PhantomData))
    }

    /// Install a filter whose changes are event logs.
    pub async fn install_log_filter(&self, filter: &LogFilter) -> Result<FilterId<RpcLog>> {
        filter.validate()?;
        Ok(FilterId(self.call("eth_newFilter", [filter]).await?, PhantomData))
    }

    /// Read block hashes or logs since the last poll.
    pub async fn filter_changes<T: DeserializeOwned>(&self, id: &FilterId<T>) -> Result<Vec<T>> {
        self.call("eth_getFilterChanges", [id.as_str()]).await
    }

    /// Read retained logs for an installed log filter.
    pub async fn filter_logs(&self, id: &FilterId<RpcLog>) -> Result<Vec<RpcLog>> {
        self.call("eth_getFilterLogs", [id.as_str()]).await
    }

    /// Query matching event logs without installing a filter.
    pub async fn logs(&self, filter: &LogFilter) -> Result<Vec<RpcLog>> {
        filter.validate()?;
        self.call("eth_getLogs", [filter]).await
    }
}
