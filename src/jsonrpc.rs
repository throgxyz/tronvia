//! Ethereum-compatible JSON-RPC on TRON HTTP endpoints.

mod blocks;
mod calls;
mod filters;
mod transactions;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub use blocks::{RpcBlock, RpcBlockTransactions};
pub use calls::RpcCall;
pub use filters::{FilterId, LogFilter, RpcLog};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
pub use transactions::{BlockSelector, RpcReceipt, RpcTransaction};

use crate::{Error, Result, http::JsonClient};

/// Sync state reported by the endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    /// No progress reported. The node may be disconnected.
    Idle,
    /// Heights reported by the node.
    Progress {
        /// Height when synchronization began.
        starting_block: u64,
        /// Local head height.
        current_block: u64,
        /// Estimated network height.
        highest_block: u64,
    },
}

/// JSON-RPC client with a shared request ID sequence across clones.
#[derive(Clone)]
pub struct JsonRpc {
    http: JsonClient,
    id: Arc<AtomicU64>,
}

impl JsonRpc {
    pub(crate) fn from_http(http: JsonClient) -> Self {
        Self { http, id: Arc::new(AtomicU64::new(1)) }
    }

    /// Send a single method call. A JSON null result is decoded using the requested type.
    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        params: impl Serialize,
    ) -> Result<T> {
        let id = self.id.fetch_add(1, Ordering::Relaxed);
        let params = serde_json::to_value(params).map_err(Error::invalid)?;
        if !params.is_array() && !params.is_object() {
            return Err(Error::invalid("JSON-RPC parameters must be an array or object"));
        }
        let mut response = self
            .http
            .post(
                "jsonrpc",
                json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
            )
            .await?;
        let response = response
            .as_object_mut()
            .ok_or_else(|| Error::malformed("expected a JSON-RPC object"))?;
        if response.get("id").and_then(Value::as_u64) != Some(id)
            || response.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        {
            return Err(Error::malformed("unexpected JSON-RPC version or response ID"));
        }
        match (response.remove("result"), response.remove("error")) {
            (Some(result), None) => serde_json::from_value(result).map_err(Error::malformed),
            (None, Some(error)) => {
                let error: RpcFailure = serde_json::from_value(error).map_err(Error::malformed)?;
                if matches!(method, "eth_call" | "eth_estimateGas")
                    && let Some(data) = error.data
                {
                    return Err(Error::JsonRpcExecution {
                        code: error.code,
                        message: error.message,
                        data,
                    });
                }
                Err(Error::JsonRpc { code: error.code, message: error.message })
            }
            _ => Err(Error::malformed("expected exactly one of JSON-RPC result or error")),
        }
    }

    /// Read the latest block number using eth_blockNumber.
    pub async fn block_number(&self) -> Result<u64> {
        self.quantity("eth_blockNumber", json!([])).await
    }

    /// Read the node client version.
    pub async fn client_version(&self) -> Result<String> {
        self.call("web3_clientVersion", json!([])).await
    }

    /// Hash hex data with Keccak-256.
    pub async fn sha3(&self, data: &str) -> Result<String> {
        self.call("web3_sha3", json!([data])).await
    }

    /// Read the hex chain id.
    pub async fn chain_id(&self) -> Result<u64> {
        self.quantity("eth_chainId", json!([])).await
    }

    /// Read the network version string.
    pub async fn net_version(&self) -> Result<String> {
        self.call("net_version", json!([])).await
    }

    /// Read whether the node is listening for peers.
    pub async fn net_listening(&self) -> Result<bool> {
        self.call("net_listening", json!([])).await
    }

    /// Read the protocol version.
    pub async fn protocol_version(&self) -> Result<String> {
        self.call("eth_protocolVersion", json!([])).await
    }

    /// Read the connected peer count.
    pub async fn peer_count(&self) -> Result<u64> {
        self.quantity("net_peerCount", json!([])).await
    }

    /// Read the current Energy price as a hex quantity, in sun.
    pub async fn gas_price(&self) -> Result<u64> {
        self.quantity("eth_gasPrice", json!([])).await
    }

    /// Read an account balance at a block tag such as `"latest"`.
    pub async fn get_balance(&self, address: &str, block: &str) -> Result<u64> {
        self.quantity("eth_getBalance", json!([address, block])).await
    }

    /// Read one storage slot.
    pub async fn get_storage_at(&self, address: &str, slot: &str, block: &str) -> Result<String> {
        self.call("eth_getStorageAt", json!([address, slot, block])).await
    }

    /// Read contract code, which TRON returns as the ABI payload.
    pub async fn get_code(&self, address: &str, block: &str) -> Result<String> {
        self.call("eth_getCode", json!([address, block])).await
    }

    /// Count transactions by hash. Null yields [`Error::RpcBlockNotFound`].
    /// Use [`Self::get_block_transaction_count`] to preserve a nullable result.
    pub async fn get_block_transaction_count_by_hash(&self, hash: &str) -> Result<u64> {
        self.block_count("eth_getBlockTransactionCountByHash", hash)
            .await?
            .ok_or(Error::RpcBlockNotFound)
    }

    /// Count transactions by height or tag. Null yields [`Error::RpcBlockNotFound`].
    /// Use [`Self::get_block_transaction_count`] to preserve a nullable result.
    pub async fn get_block_transaction_count_by_number(&self, block: &str) -> Result<u64> {
        self.block_count("eth_getBlockTransactionCountByNumber", block)
            .await?
            .ok_or(Error::RpcBlockNotFound)
    }

    /// Query eth_getBlockTransactionCountByHash or eth_getBlockTransactionCountByNumber
    /// with the jsonrpc feature. Unknown blocks yield None, empty blocks yield Some(0).
    /// Invalid quantities are malformed. The count alone does not establish finality.
    pub async fn get_block_transaction_count(&self, block: BlockSelector) -> Result<Option<u64>> {
        let method = match block {
            BlockSelector::Hash(_) => "eth_getBlockTransactionCountByHash",
            _ => "eth_getBlockTransactionCountByNumber",
        };
        self.block_count(method, &block.wire()).await
    }

    async fn block_count(&self, method: &str, selector: &str) -> Result<Option<u64>> {
        let result: Option<String> = self.call(method, [selector]).await?;
        result.as_deref().map(parse_quantity).transpose()
    }

    /// Query eth_syncing with the jsonrpc feature. Heights are block numbers.
    /// Idle can mean no connected peers. This observation gives no finality guarantee.
    /// Missing, malformed or inconsistent progress fields return a malformed response error.
    pub async fn syncing(&self) -> Result<SyncStatus> {
        let result: Value = self.call("eth_syncing", json!([])).await?;
        if result == false {
            return Ok(SyncStatus::Idle);
        }
        let height = |field| {
            parse_quantity(
                result
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::malformed("invalid sync progress"))?,
            )
        };
        let starting_block = height("startingBlock")?;
        let current_block = height("currentBlock")?;
        let highest_block = height("highestBlock")?;
        if starting_block > current_block || current_block > highest_block {
            return Err(Error::malformed("inconsistent sync heights"));
        }
        Ok(SyncStatus::Progress { starting_block, current_block, highest_block })
    }

    /// Read accounts the node holds. TRON full nodes usually return an empty list.
    pub async fn accounts(&self) -> Result<Vec<String>> {
        self.call("eth_accounts", json!([])).await
    }

    /// Ask the node to build a transaction from JSON-RPC build arguments.
    #[expect(dead_code)]
    pub(crate) async fn build_transaction(&self, arguments: &Value) -> Result<Value> {
        self.call("buildTransaction", json!([arguments])).await
    }

    /// Install a log filter and return its id.
    pub async fn new_filter(&self, filter: &Value) -> Result<String> {
        self.call("eth_newFilter", json!([filter])).await
    }

    /// Install a block filter and return its id.
    pub async fn new_block_filter(&self) -> Result<String> {
        self.call("eth_newBlockFilter", json!([])).await
    }

    /// Remove a filter.
    pub async fn uninstall_filter(&self, id: &str) -> Result<bool> {
        self.call("eth_uninstallFilter", json!([id])).await
    }

    /// Read changes since the last poll of a filter.
    pub async fn get_filter_changes(&self, id: &str) -> Result<Vec<Value>> {
        self.call("eth_getFilterChanges", json!([id])).await
    }

    /// Read logs retained by a filter.
    pub async fn get_filter_logs(&self, id: &str) -> Result<Vec<Value>> {
        self.call("eth_getFilterLogs", json!([id])).await
    }

    /// Read logs matching a filter object.
    pub async fn get_logs(&self, filter: &Value) -> Result<Vec<Value>> {
        self.call("eth_getLogs", json!([filter])).await
    }

    async fn quantity(&self, method: &str, params: Value) -> Result<u64> {
        let value: String = self.call(method, params).await?;
        parse_quantity(&value)
    }
}

fn parse_quantity(value: &str) -> Result<u64> {
    let quantity =
        value.strip_prefix("0x").ok_or_else(|| Error::malformed("invalid JSON-RPC quantity"))?;
    if !quantity.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::malformed("invalid quantity digits"));
    }
    if quantity.len() > 1 && quantity.starts_with('0') {
        return Err(Error::malformed("leading zero in JSON-RPC quantity"));
    }
    u64::from_str_radix(quantity, 16).map_err(Error::malformed)
}

#[derive(Deserialize)]
struct RpcFailure {
    data: Option<Box<Value>>,
    code: i64,
    message: String,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::JsonRpc;
    use crate::{Error, http::JsonClient};

    #[tokio::test]
    async fn call_rejects_a_scalar_parameter_list() {
        let http = JsonClient::new(
            "http://127.0.0.1:9",
            None,
            Duration::from_secs(1),
            Duration::from_secs(1),
            0,
        )
        .unwrap();
        let error = JsonRpc::from_http(http).call::<String>("eth_blockNumber", json!(1)).await;
        assert!(matches!(error, Err(Error::InvalidInput(_))));
    }
}
