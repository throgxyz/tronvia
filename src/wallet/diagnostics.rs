//! FullNode historical balance changes and operator metrics.

use serde::Deserialize;
use tron_primitives::{Address, B256, TxId};

use super::Wallet;
use crate::{Error, Result, node::wire::hex_bytes};

/// TRX balance changes recorded by a FullNode for one block.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockBalanceTrace {
    /// Block height.
    pub number: i64,
    /// Block identifier.
    pub hash: B256,
    /// Block time in milliseconds since the Unix epoch.
    pub timestamp_ms: i64,
    /// Traces supplied by the node, in response order.
    pub transactions: Vec<TransactionBalanceTrace>,
}

/// Native balance changes associated with one transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TransactionBalanceTrace {
    /// Transaction identifier.
    pub tx_id: TxId,
    /// Native contract type as reported by the node.
    pub contract_type: String,
    /// Execution status as reported by the trace store.
    pub status: String,
    /// Balance changes in trace order.
    pub operations: Vec<BalanceOperation>,
}

/// A signed change to a single account balance.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BalanceOperation {
    /// Operation identifier within the transaction.
    pub id: u64,
    /// Account affected by the change.
    pub address: Address,
    /// Delta in sun. A negative value is a debit.
    pub amount_sun: i64,
}

/// Selected fields from the legacy java-tron monitor endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NodeMetrics {
    /// Elapsed seconds since the node initialized its metrics service.
    pub interval_seconds: u64,
    /// Node software version when supplied.
    pub version: Option<String>,
    /// Local chain head height when supplied.
    pub head_block_number: Option<u64>,
    /// Connected peer count when supplied.
    pub connection_count: Option<u64>,
}

#[derive(Deserialize)]
struct Trace {
    block_identifier: Identifier,
    timestamp: i64,
    #[serde(default)]
    transaction_balance_trace: Vec<TransactionTrace>,
}

#[derive(Deserialize)]
struct Identifier {
    hash: B256,
    #[serde(default)]
    number: i64,
}

#[derive(Deserialize)]
struct TransactionTrace {
    transaction_identifier: TxId,
    r#type: String,
    status: String,
    #[serde(default)]
    operation: Vec<Operation>,
}

#[derive(Deserialize)]
struct Operation {
    #[serde(default)]
    operation_identifier: u64,
    #[serde(deserialize_with = "hex_bytes")]
    address: Vec<u8>,
    #[serde(default)]
    amount: i64,
}

#[derive(Deserialize)]
struct Metrics {
    interval: u64,
    node: Option<Node>,
    blockchain: Option<Chain>,
    net: Option<Network>,
}

#[derive(Deserialize)]
struct Node {
    version: Option<String>,
}

#[derive(Deserialize)]
struct Chain {
    #[serde(rename = "headBlockNum")]
    height: Option<u64>,
}

#[derive(Deserialize)]
struct Network {
    #[serde(rename = "connectionCount")]
    connections: Option<u64>,
}

impl Wallet {
    /// Read /wallet/getblockbalance from a FullNode with historical balance lookup enabled.
    /// The height must be nonnegative and match the block ID's first eight bytes.
    /// Missing history or a mismatched response is an error. An empty trace has no
    /// transaction entries. Query a confirmed block separately if finality matters.
    pub async fn get_block_balance(&self, number: i64, hash: B256) -> Result<BlockBalanceTrace> {
        if number < 0 || !hash.as_slice().starts_with(&number.to_be_bytes()) {
            return Err(Error::invalid("invalid block height or inconsistent block ID"));
        }
        let trace: Trace = serde_json::from_value(self.node.get_block_balance(number, hash).await?)
            .map_err(Error::malformed)?;
        if trace.block_identifier.hash != hash
            || trace.block_identifier.number != number
            || trace.timestamp < 0
        {
            return Err(Error::malformed("invalid balance trace block identity or time"));
        }
        let mut transactions = Vec::with_capacity(trace.transaction_balance_trace.len());
        for tx in trace.transaction_balance_trace {
            let mut operations = Vec::with_capacity(tx.operation.len());
            for op in tx.operation {
                operations.push(BalanceOperation {
                    id: op.operation_identifier,
                    address: Address::from_slice(&op.address).map_err(Error::malformed)?,
                    amount_sun: op.amount,
                });
            }
            transactions.push(TransactionBalanceTrace {
                tx_id: tx.transaction_identifier,
                contract_type: tx.r#type,
                status: tx.status,
                operations,
            });
        }
        Ok(BlockBalanceTrace { number, hash, timestamp_ms: trace.timestamp, transactions })
    }

    /// Read a summary from /monitor/getstatsinfo on nodes exposing this legacy endpoint.
    /// An empty object yields None. HTTP and node errors propagate. The local head
    /// is a diagnostic observation without a confirmation guarantee.
    pub async fn metrics(&self) -> Result<Option<NodeMetrics>> {
        let response = self.node.metrics().await?;
        if response.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(None);
        }
        let metrics: Metrics = serde_json::from_value(response).map_err(Error::malformed)?;
        Ok(Some(NodeMetrics {
            interval_seconds: metrics.interval,
            version: metrics.node.and_then(|node| node.version),
            head_block_number: metrics.blockchain.and_then(|chain| chain.height),
            connection_count: metrics.net.and_then(|net| net.connections),
        }))
    }
}
