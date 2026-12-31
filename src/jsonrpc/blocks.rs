use serde::Deserialize;
use serde_json::json;
use tron_primitives::{Address, B256, Bytes, TxId};

use super::{
    BlockSelector, JsonRpc, RpcTransaction, parse_quantity,
    transactions::{TransactionWire, address, data, fixed, hash},
};
use crate::{Error, Result};

impl BlockSelector {
    pub(super) fn wire(self) -> String {
        match self {
            Self::Hash(h) => format!("{h:#x}"),
            Self::Number(n) => format!("{n:#x}"),
            Self::Latest => "latest".into(),
            Self::Earliest => "earliest".into(),
            Self::Finalized => "finalized".into(),
        }
    }

    pub(super) fn matches(self, hash: B256, number: u64) -> bool {
        match self {
            Self::Hash(h) => h == hash,
            Self::Number(n) => n == number,
            Self::Earliest | Self::Latest | Self::Finalized => true,
        }
    }

    fn number_or_tag(self) -> Result<Self> {
        if matches!(self, Self::Hash(_)) {
            return Err(Error::invalid("expected a block number or tag"));
        }
        Ok(self)
    }
}

/// Block contents in the requested representation, including for an empty block.
#[derive(Clone, Debug)]
pub enum RpcBlockTransactions {
    /// Ordered transaction IDs.
    Hashes(Vec<TxId>),
    /// Ordered transactions with verified block identity and positions.
    Full(Vec<RpcTransaction>),
}

/// A mined block from the JSON-RPC endpoint. Inclusion does not imply solidification.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RpcBlock {
    /// Block hash.
    pub hash: B256,
    /// Block height.
    pub number: u64,
    /// Hash of the preceding block.
    pub parent_hash: B256,
    /// Unix time in seconds.
    pub timestamp: u64,
    /// Block producer when reported.
    pub miner: Option<Address>,
    /// Gas limit in RPC units.
    pub gas_limit: u64,
    /// Gas used in RPC units.
    pub gas_used: u64,
    /// Base fee per gas unit when reported.
    pub base_fee_per_gas: Option<u64>,
    /// Block size in bytes when reported.
    pub size: Option<u64>,
    /// Transaction root when reported.
    pub transactions_root: Option<B256>,
    /// Receipt root when reported.
    pub receipts_root: Option<B256>,
    /// State root, absent when the endpoint returns empty bytes.
    pub state_root: Option<B256>,
    /// Block bloom when reported.
    pub logs_bloom: Option<Bytes>,
    /// Extra header data when reported.
    pub extra_data: Option<Bytes>,
    /// Block transactions in wire order.
    pub transactions: RpcBlockTransactions,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockWire<T> {
    hash: String,
    number: String,
    parent_hash: String,
    timestamp: String,
    miner: Option<String>,
    gas_limit: String,
    gas_used: String,
    base_fee_per_gas: Option<String>,
    size: Option<String>,
    transactions_root: Option<String>,
    receipts_root: Option<String>,
    state_root: Option<String>,
    logs_bloom: Option<String>,
    extra_data: Option<String>,
    transactions: Vec<T>,
}

impl<T> BlockWire<T> {
    fn decode(
        self,
        selector: BlockSelector,
        decode_transactions: impl FnOnce(Vec<T>, B256, u64) -> Result<RpcBlockTransactions>,
    ) -> Result<RpcBlock> {
        let id = hash(&self.hash)?;
        let number = parse_quantity(&self.number)?;
        if !selector.matches(id, number) {
            return Err(Error::malformed("unexpected block identity"));
        }
        Ok(RpcBlock {
            hash: id,
            number,
            parent_hash: hash(&self.parent_hash)?,
            timestamp: parse_quantity(&self.timestamp)?,
            miner: self.miner.as_deref().map(address).transpose()?,
            gas_limit: parse_quantity(&self.gas_limit)?,
            gas_used: parse_quantity(&self.gas_used)?,
            base_fee_per_gas: self.base_fee_per_gas.as_deref().map(parse_quantity).transpose()?,
            size: self.size.as_deref().map(parse_quantity).transpose()?,
            transactions_root: self.transactions_root.as_deref().map(hash).transpose()?,
            receipts_root: self.receipts_root.as_deref().map(hash).transpose()?,
            state_root: self
                .state_root
                .as_deref()
                .filter(|root| *root != "0x")
                .map(hash)
                .transpose()?,
            logs_bloom: self
                .logs_bloom
                .as_deref()
                .map(fixed::<256>)
                .transpose()?
                .map(|bytes| Bytes::copy_from_slice(&bytes)),
            extra_data: self.extra_data.as_deref().map(data).transpose()?,
            transactions: decode_transactions(self.transactions, id, number)?,
        })
    }
}

impl JsonRpc {
    /// Query eth_getBlockByHash with the jsonrpc feature. Request full transactions
    /// with `full = true`. Null yields None. A different hash or representation is an error.
    /// This query does not establish solidification.
    ///
    /// ```no_run
    /// # async fn read(rpc: &tronvia::jsonrpc::JsonRpc) -> tronvia::Result<()> {
    /// use tronvia::jsonrpc::BlockSelector;
    /// if let Some(head) = rpc.get_block_by_number(BlockSelector::Latest, false).await? {
    ///     let block = rpc.get_block_by_hash(head.hash, true).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_block_by_hash(&self, hash: B256, full: bool) -> Result<Option<RpcBlock>> {
        self.block("eth_getBlockByHash", BlockSelector::Hash(hash), full).await
    }

    /// Query eth_getBlockByNumber with the jsonrpc feature. Accept a height or tag,
    /// rejecting hashes and mismatched heights. Null yields None. Set `full` for
    /// transaction objects. This query does not establish solidification.
    pub async fn get_block_by_number(
        &self,
        block: BlockSelector,
        full: bool,
    ) -> Result<Option<RpcBlock>> {
        self.block("eth_getBlockByNumber", block.number_or_tag()?, full).await
    }

    async fn block(
        &self,
        method: &str,
        block: BlockSelector,
        full: bool,
    ) -> Result<Option<RpcBlock>> {
        let params = json!([block.wire(), full]);
        if full {
            let row: Option<BlockWire<TransactionWire>> = self.call(method, params).await?;
            row.map(|row| {
                row.decode(block, |rows, id, number| {
                    let mut transactions = Vec::with_capacity(rows.len());
                    for (i, row) in rows.into_iter().enumerate() {
                        let tx = row.decode(None)?;
                        if tx.block_hash != id
                            || tx.block_number != number
                            || usize::try_from(tx.transaction_index) != Ok(i)
                        {
                            return Err(Error::malformed(
                                "unexpected transaction position in block",
                            ));
                        }
                        transactions.push(tx);
                    }
                    Ok(RpcBlockTransactions::Full(transactions))
                })
            })
            .transpose()
        } else {
            let row: Option<BlockWire<String>> = self.call(method, params).await?;
            row.map(|row| {
                row.decode(block, |ids, _, _| {
                    ids.into_iter()
                        .map(|s| hash(&s))
                        .collect::<Result<_>>()
                        .map(RpcBlockTransactions::Hashes)
                })
            })
            .transpose()
        }
    }

    /// Query eth_getTransactionByBlockHashAndIndex with the jsonrpc feature.
    /// Indexes start at zero. Null yields None. A mismatched block hash or index
    /// is an error. Inclusion does not establish solidification.
    pub async fn get_transaction_by_block_hash_and_index(
        &self,
        hash: B256,
        index: u64,
    ) -> Result<Option<RpcTransaction>> {
        self.indexed_transaction(
            "eth_getTransactionByBlockHashAndIndex",
            BlockSelector::Hash(hash),
            index,
        )
        .await
    }

    /// Query eth_getTransactionByBlockNumberAndIndex with the jsonrpc feature.
    /// Accept a height or tag and zero-based index. Null yields None. Reject hashes
    /// and mismatched positions. Inclusion does not establish solidification.
    pub async fn get_transaction_by_block_number_and_index(
        &self,
        block: BlockSelector,
        index: u64,
    ) -> Result<Option<RpcTransaction>> {
        self.indexed_transaction(
            "eth_getTransactionByBlockNumberAndIndex",
            block.number_or_tag()?,
            index,
        )
        .await
    }

    async fn indexed_transaction(
        &self,
        method: &str,
        block: BlockSelector,
        index: u64,
    ) -> Result<Option<RpcTransaction>> {
        let row: Option<TransactionWire> =
            self.call(method, [block.wire(), format!("{index:#x}")]).await?;
        let Some(row) = row else { return Ok(None) };
        let tx = row.decode(None)?;
        if !block.matches(tx.block_hash, tx.block_number) || tx.transaction_index != index {
            return Err(Error::malformed("unexpected transaction position"));
        }
        Ok(Some(tx))
    }
}
