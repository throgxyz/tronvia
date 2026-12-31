use std::collections::HashSet;

use serde::Deserialize;
use tron_primitives::{Address, B256, Bytes, TxId, U256};

use super::{JsonRpc, RpcLog, parse_quantity};
use crate::{Error, Result};

/// JSON-RPC block selector for blocks, receipts and indexed transactions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockSelector {
    /// A block identified by its 32-byte hash.
    Hash(B256),
    /// An explicit height.
    Number(u64),
    /// Latest block known to this endpoint.
    Latest,
    /// Earliest retained height on this node. Use `Number(0)` for genesis.
    Earliest,
    /// Latest solidified block reported by the node.
    Finalized,
}

/// A mined JSON-RPC transaction. Inclusion does not imply solidification.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RpcTransaction {
    /// Transaction ID.
    pub hash: TxId,
    /// Containing block.
    pub block_hash: B256,
    /// Block height.
    pub block_number: u64,
    /// Zero-based position in the block.
    pub transaction_index: u64,
    /// Sender.
    pub from: Address,
    /// Destination, absent for creation.
    pub to: Option<Address>,
    /// Raw RPC value in endpoint units.
    pub value: U256,
    /// Input bytes.
    pub input: Bytes,
    /// Gas reported by the RPC endpoint.
    pub gas: u64,
    /// RPC price per gas unit.
    pub gas_price: u64,
    /// RPC nonce.
    pub nonce: u64,
    /// Transaction type when reported.
    pub transaction_type: Option<u64>,
    /// Signature components in original RPC encoding, when supplied.
    pub signature: Option<[String; 3]>,
}

/// JSON-RPC execution receipt. Gas charges omit native bandwidth fees.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RpcReceipt {
    /// Transaction ID.
    pub transaction_hash: TxId,
    /// Containing block.
    pub block_hash: B256,
    /// Block height.
    pub block_number: u64,
    /// Zero-based position in the block.
    pub transaction_index: u64,
    /// Sender.
    pub from: Address,
    /// Destination when present.
    pub to: Option<Address>,
    /// Created contract, if any.
    pub contract_address: Option<Address>,
    /// Whether execution succeeded.
    pub success: bool,
    /// Gas consumed by this transaction.
    pub gas_used: u64,
    /// Cumulative gas through this transaction.
    pub cumulative_gas_used: u64,
    /// Effective price per gas unit when reported.
    pub effective_gas_price: Option<u64>,
    /// Transaction type when reported.
    pub transaction_type: Option<u64>,
    /// Log bloom, when provided.
    pub logs_bloom: Option<Bytes>,
    /// Events with their original RPC metadata.
    pub logs: Vec<RpcLog>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransactionWire {
    hash: String,
    block_hash: String,
    block_number: String,
    transaction_index: String,
    from: String,
    to: Option<String>,
    value: String,
    input: String,
    gas: String,
    gas_price: String,
    nonce: String,
    r#type: Option<String>,
    r: Option<String>,
    s: Option<String>,
    v: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReceiptWire {
    transaction_hash: String,
    block_hash: String,
    block_number: String,
    transaction_index: String,
    from: String,
    to: Option<String>,
    contract_address: Option<String>,
    status: String,
    gas_used: String,
    cumulative_gas_used: String,
    effective_gas_price: Option<String>,
    r#type: Option<String>,
    logs_bloom: Option<String>,
    logs: Vec<RpcLog>,
}

fn digits(value: &str) -> Result<&str> {
    value.strip_prefix("0x").ok_or_else(|| Error::malformed("missing RPC hex prefix"))
}

pub(super) fn fixed<const N: usize>(value: &str) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    hex::decode_to_slice(digits(value)?, &mut bytes).map_err(Error::malformed)?;
    Ok(bytes)
}

pub(super) fn address(value: &str) -> Result<Address> {
    Ok(Address::from_evm_bytes(fixed(value)?))
}

pub(super) fn hash(value: &str) -> Result<B256> {
    Ok(B256::from(fixed::<32>(value)?))
}

pub(super) fn data(value: &str) -> Result<Bytes> {
    hex::decode(digits(value)?).map(Bytes::from).map_err(Error::malformed)
}

impl TransactionWire {
    pub(super) fn decode(self, expected: Option<TxId>) -> Result<RpcTransaction> {
        let id = hash(&self.hash)?;
        if expected.is_some_and(|expected| id != expected) {
            return Err(Error::malformed("unexpected transaction hash"));
        }
        // java-tron returns this tuple when it knows the transaction but has no
        // containing block. An indexed or embedded transaction must be located.
        if expected.is_some()
            && self.block_hash == "0x"
            && self.block_number == "0x"
            && self.transaction_index == "0x"
            && self.gas_price == "0x"
        {
            return Err(Error::RpcTransactionUnlocated { tx_id: id });
        }
        let value = digits(&self.value)?;
        if value.is_empty()
            || value.len() > 64
            || (value.len() > 1 && value.starts_with('0'))
            || !value.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::malformed("invalid RPC transaction value"));
        }
        let signature = match (self.r, self.s, self.v) {
            (Some(r), Some(s), Some(v)) => Some([r, s, v]),
            (None, None, None) => None,
            _ => return Err(Error::malformed("incomplete RPC signature")),
        };
        Ok(RpcTransaction {
            hash: id,
            block_hash: hash(&self.block_hash)?,
            block_number: parse_quantity(&self.block_number)?,
            transaction_index: parse_quantity(&self.transaction_index)?,
            from: address(&self.from)?,
            to: self.to.as_deref().map(address).transpose()?,
            value: U256::from_str_radix(value, 16).map_err(Error::malformed)?,
            input: data(&self.input)?,
            gas: parse_quantity(&self.gas)?,
            gas_price: parse_quantity(&self.gas_price)?,
            nonce: parse_quantity(&self.nonce)?,
            transaction_type: self.r#type.as_deref().map(parse_quantity).transpose()?,
            signature,
        })
    }
}

impl ReceiptWire {
    fn decode(self) -> Result<RpcReceipt> {
        let transaction_hash = hash(&self.transaction_hash)?;
        let block_hash = hash(&self.block_hash)?;
        let block_number = parse_quantity(&self.block_number)?;
        let transaction_index = parse_quantity(&self.transaction_index)?;
        for log in &self.logs {
            if log
                .transaction_hash
                .as_deref()
                .map(hash)
                .transpose()?
                .is_some_and(|h| h != transaction_hash)
                || log.block_hash.as_deref().map(hash).transpose()?.is_some_and(|h| h != block_hash)
                || log
                    .block_number
                    .as_deref()
                    .map(parse_quantity)
                    .transpose()?
                    .is_some_and(|n| n != block_number)
                || log
                    .transaction_index
                    .as_deref()
                    .map(parse_quantity)
                    .transpose()?
                    .is_some_and(|n| n != transaction_index)
            {
                return Err(Error::malformed("log does not belong to receipt"));
            }
            address(&log.address)?;
            for topic in &log.topics {
                hash(topic)?;
            }
            data(&log.data)?;
        }
        Ok(RpcReceipt {
            transaction_hash,
            block_hash,
            block_number,
            transaction_index,
            from: address(&self.from)?,
            to: self.to.as_deref().map(address).transpose()?,
            contract_address: self.contract_address.as_deref().map(address).transpose()?,
            success: match parse_quantity(&self.status)? {
                0 => false,
                1 => true,
                _ => return Err(Error::malformed("invalid receipt status")),
            },
            gas_used: parse_quantity(&self.gas_used)?,
            cumulative_gas_used: parse_quantity(&self.cumulative_gas_used)?,
            effective_gas_price: self
                .effective_gas_price
                .as_deref()
                .map(parse_quantity)
                .transpose()?,
            transaction_type: self.r#type.as_deref().map(parse_quantity).transpose()?,
            logs_bloom: self
                .logs_bloom
                .as_deref()
                .map(fixed::<256>)
                .transpose()?
                .map(|bytes| Bytes::copy_from_slice(&bytes)),
            logs: self.logs,
        })
    }
}

impl JsonRpc {
    /// Query eth_getTransactionByHash with the jsonrpc feature. Null yields None.
    /// A known transaction without a containing block yields [`Error::RpcTransactionUnlocated`].
    /// Mismatched IDs and invalid mined fields are malformed responses.
    pub async fn get_transaction_by_hash(&self, id: TxId) -> Result<Option<RpcTransaction>> {
        let row: Option<TransactionWire> = self.call("eth_getTransactionByHash", [id]).await?;
        row.map(|tx| tx.decode(Some(id))).transpose()
    }

    /// Query eth_getTransactionReceipt with the jsonrpc feature. Null yields None.
    /// Check success separately. A mismatched ID is an error. No finality is implied.
    pub async fn get_transaction_receipt(&self, id: TxId) -> Result<Option<RpcReceipt>> {
        let row: Option<ReceiptWire> = self.call("eth_getTransactionReceipt", [id]).await?;
        let receipt = row.map(ReceiptWire::decode).transpose()?;
        if receipt.as_ref().is_some_and(|r| r.transaction_hash != id) {
            return Err(Error::malformed("unexpected receipt transaction hash"));
        }
        Ok(receipt)
    }

    /// Query eth_getBlockReceipts with the jsonrpc feature, without a finality guarantee.
    /// Null (genesis or unknown block) yields None. An empty block yields Some(vec![]).
    /// Pruned history remains an RPC error. Reject mixed or mismatched blocks,
    /// duplicate transaction IDs and nonsequential transaction indexes.
    pub async fn get_block_receipts(
        &self,
        block: BlockSelector,
    ) -> Result<Option<Vec<RpcReceipt>>> {
        let selector = block.wire();
        let rows: Option<Vec<ReceiptWire>> = self.call("eth_getBlockReceipts", [selector]).await?;
        let Some(rows) = rows else { return Ok(None) };
        let mut receipts = Vec::with_capacity(rows.len());
        let mut seen = HashSet::with_capacity(rows.len());
        for (index, row) in rows.into_iter().enumerate() {
            let receipt = row.decode()?;
            if usize::try_from(receipt.transaction_index) != Ok(index)
                || !seen.insert(receipt.transaction_hash)
            {
                return Err(Error::malformed("unexpected receipt index or duplicate transaction"));
            }
            if !block.matches(receipt.block_hash, receipt.block_number)
                || receipts.first().is_some_and(|r: &RpcReceipt| {
                    r.block_hash != receipt.block_hash || r.block_number != receipt.block_number
                })
            {
                return Err(Error::malformed("unexpected receipt block"));
            }
            receipts.push(receipt);
        }
        Ok(Some(receipts))
    }
}
