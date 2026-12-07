use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use tron_primitives::{Address, TxId, U256};

use crate::{Error, Result};

/// Filters shared by TronGrid's account and TRC-20 transaction endpoints.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct TransactionQuery {
    /// Include only confirmed transactions if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_confirmed: Option<bool>,
    /// Include only unconfirmed transactions if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_unconfirmed: Option<bool>,
    /// Filter by transactions sent to the queried account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_to: Option<bool>,
    /// Filter by transactions sent from the queried account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_from: Option<bool>,
    /// Earliest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_timestamp: Option<i64>,
    /// Latest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_timestamp: Option<i64>,
    /// Number of records per page, from 1 through 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    /// Sort order, either `block_timestamp,asc` or `block_timestamp,desc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_by: Option<String>,
    /// Opaque cursor from the previous page. Keep the other filters identical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

impl TransactionQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_confirmation(self.only_confirmed, self.only_unconfirmed)?;
        validate_limit(self.limit)
    }
}

/// Filters for the indexed TRC-20 transaction endpoint.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct Trc20TransactionQuery {
    /// Account, direction, time and pagination filters.
    #[serde(flatten)]
    pub filters: TransactionQuery,
    /// Only include records for this token contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_address: Option<Address>,
}

/// A page of indexed transaction records.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TransactionPage<T> {
    /// Records in the order returned by the indexer.
    pub records: Vec<T>,
    /// Cursor for the next page, if supplied by the indexer.
    pub next_fingerprint: Option<String>,
}

/// A transaction returned by the indexed account-history API.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct AccountTransaction {
    /// Transaction hash.
    #[serde(rename = "txID")]
    pub tx_id: TxId,
    /// Block height, when returned by the indexer.
    #[serde(rename = "blockNumber")]
    pub block_number: Option<u64>,
    /// Block timestamp in milliseconds.
    pub block_timestamp: i64,
    /// Transaction's top-level contracts.
    #[serde(rename = "raw_data", deserialize_with = "contracts")]
    pub contracts: Vec<IndexedContract>,
    /// Execution results reported by the indexer.
    #[serde(rename = "ret", default)]
    pub results: Vec<IndexedTransactionResult>,
}

/// The payment-relevant fields of a transaction's top-level contract.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct IndexedContract {
    /// TRON contract type, for example `TransferContract`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Contract payload fields available on this operation.
    #[serde(rename = "parameter", deserialize_with = "contract_value")]
    pub value: IndexedContractValue,
}

/// Addresses and amount carried by a top-level contract, when present.
#[derive(Clone, Debug, Default, Deserialize)]
#[non_exhaustive]
pub struct IndexedContractValue {
    /// Account authorizing the operation.
    pub owner_address: Option<Address>,
    /// Destination of a native transfer.
    pub to_address: Option<Address>,
    /// Contract called by a trigger transaction.
    pub contract_address: Option<Address>,
    /// Native transfer amount in sun for `TransferContract`.
    pub amount: Option<i64>,
}

/// Execution result returned alongside a transaction.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct IndexedTransactionResult {
    /// Contract execution status as reported by the indexer.
    #[serde(rename = "contractRet")]
    pub contract_result: Option<String>,
}

fn contracts<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<IndexedContract>, D::Error> {
    #[derive(Deserialize)]
    struct RawData {
        contract: Vec<IndexedContract>,
    }

    Ok(RawData::deserialize(deserializer)?.contract)
}

fn contract_value<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<IndexedContractValue, D::Error> {
    #[derive(Deserialize)]
    struct Parameter {
        value: IndexedContractValue,
    }

    Ok(Parameter::deserialize(deserializer)?.value)
}

/// A TRC-20 record returned by the indexed account-history API.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct Trc20Transaction {
    /// Transaction hash.
    #[serde(rename = "transaction_id")]
    pub tx_id: TxId,
    /// Block timestamp in milliseconds.
    pub block_timestamp: i64,
    /// Token metadata needed to interpret the amount.
    pub token_info: TokenInfo,
    /// Sender or approving owner.
    pub from: Address,
    /// Recipient or spender.
    pub to: Address,
    /// Event type. Use only transfers when crediting a payment.
    #[serde(rename = "type")]
    pub kind: Trc20EventKind,
    /// Unscaled token amount, in the token's smallest unit.
    #[serde(rename = "value", deserialize_with = "decimal_amount")]
    pub amount: U256,
}

/// Metadata attached to a TRC-20 history record.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct TokenInfo {
    /// Token contract address.
    pub address: Address,
    /// Number of decimal places.
    pub decimals: u8,
    /// Token symbol, when supplied.
    pub symbol: Option<String>,
    /// Token name, when supplied.
    pub name: Option<String>,
}

/// Event type associated with an indexed token record.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(from = "String")]
#[non_exhaustive]
pub enum Trc20EventKind {
    /// A token transfer.
    Transfer,
    /// An allowance approval.
    Approval,
    /// Another event reported by the indexer.
    Other(String),
}

impl From<String> for Trc20EventKind {
    fn from(kind: String) -> Self {
        match kind.as_str() {
            "Transfer" => Self::Transfer,
            "Approval" => Self::Approval,
            _ => Self::Other(kind),
        }
    }
}

fn decimal_amount<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<U256, D::Error> {
    let value = String::deserialize(deserializer)?;
    U256::from_str_radix(&value, 10).map_err(serde::de::Error::custom)
}

/// Confirmation filter for TronGrid's aggregate account query.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct AccountQuery {
    /// Include only confirmed results if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_confirmed: Option<bool>,
    /// Include only unconfirmed results if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_unconfirmed: Option<bool>,
}

impl AccountQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_confirmation(self.only_confirmed, self.only_unconfirmed)
    }
}

/// Filters for the TRC-20 account balance endpoint.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct Trc20BalanceQuery {
    /// Restrict results to one token contract. Serialized as Base58Check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_address: Option<Address>,
    /// Number of balances per page, from 1 through 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    /// Cursor from the previous page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

impl Trc20BalanceQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_limit(self.limit)
    }
}

/// Filters for events emitted by a contract.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct ContractEventQuery {
    /// Filter by event name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_name: Option<String>,
    /// A numeric block height or the literal `latest`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_number: Option<String>,
    /// Include only confirmed events if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_confirmed: Option<bool>,
    /// Include only unconfirmed events if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_unconfirmed: Option<bool>,
    /// Earliest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_timestamp: Option<i64>,
    /// Latest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_timestamp: Option<i64>,
    /// Sort order, either `block_timestamp,asc` or `block_timestamp,desc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_by: Option<String>,
    /// Fingerprint from the previous page, with the other filters unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Number of events per page, from 1 through 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
}

impl ContractEventQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_confirmation(self.only_confirmed, self.only_unconfirmed)?;
        validate_limit(self.limit)
    }
}

/// Filters for transactions that called a contract.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct ContractTransactionQuery {
    /// Include only confirmed transactions if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_confirmed: Option<bool>,
    /// Include only unconfirmed transactions if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_unconfirmed: Option<bool>,
    /// Earliest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_timestamp: Option<i64>,
    /// Latest block timestamp in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_timestamp: Option<i64>,
    /// Number of records per page, from 1 through 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    /// Sort order, either `block_timestamp,asc` or `block_timestamp,desc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_by: Option<String>,
    /// Opaque cursor from the previous page. Keep the other filters identical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

impl ContractTransactionQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_confirmation(self.only_confirmed, self.only_unconfirmed)?;
        validate_limit(self.limit)
    }
}

/// Confirmation and pagination filters for events of one transaction or block.
#[derive(Clone, Debug, Default, Serialize)]
#[non_exhaustive]
pub struct IndexedEventQuery {
    /// Include only confirmed events if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_confirmed: Option<bool>,
    /// Include only unconfirmed events if true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_unconfirmed: Option<bool>,
    /// Number of events per page, from 1 through 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u16>,
    /// Opaque cursor from the previous page. Keep the other filters identical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

impl IndexedEventQuery {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_confirmation(self.only_confirmed, self.only_unconfirmed)?;
        validate_limit(self.limit)
    }
}

/// Address and TRX balance from TronGrid's aggregated account endpoint.
///
/// Token holdings, staking, and permissions are not part of this record.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct IndexedAccount {
    /// The account address.
    pub address: Address,
    /// TRX balance in sun, when the response includes it.
    #[serde(default)]
    pub balance: Option<u64>,
}

/// One balance record returned by the TronGrid TRC-20 balance endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct IndexedTrc20Balance {
    /// Token contract address.
    pub contract_address: Address,
    /// Unscaled balance in the token's smallest unit.
    pub amount: U256,
}

impl<'de> Deserialize<'de> for IndexedTrc20Balance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let record = std::collections::HashMap::<Address, String>::deserialize(deserializer)?;
        if record.len() != 1 {
            return Err(serde::de::Error::custom("expected one token contract per balance record"));
        }
        let (contract_address, amount) = record.into_iter().next().expect("one balance field");
        let amount = U256::from_str_radix(&amount, 10).map_err(serde::de::Error::custom)?;
        Ok(Self { contract_address, amount })
    }
}

/// A TronGrid internal transaction record.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct IndexedInternalTransaction {
    /// Identifier of the internal transaction.
    pub internal_tx_id: TxId,
    /// Parent transaction hash.
    pub tx_id: TxId,
    /// Block timestamp in milliseconds.
    pub block_timestamp: i64,
    /// Sender address.
    pub from_address: Address,
    /// Recipient address, when the internal operation has one.
    pub to_address: Option<Address>,
    /// Execution details included by the indexer.
    pub data: Option<InternalTransactionData>,
}

/// Execution details of an indexed internal transaction.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct InternalTransactionData {
    /// Operation name, for example `call`.
    pub note: Option<String>,
    /// Whether the internal transaction was reverted.
    pub rejected: Option<bool>,
    /// Amounts in the asset's smallest unit, keyed by asset id. `_` is native TRX in sun.
    pub call_value: Option<BTreeMap<String, i64>>,
}

/// An event emitted by a contract, as indexed by TronGrid.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct IndexedContractEvent {
    /// Block height.
    pub block_number: i64,
    /// Block timestamp in milliseconds.
    pub block_timestamp: i64,
    /// Address of the contract that emitted the event.
    pub contract_address: Address,
    /// Event position within the transaction.
    pub event_index: u64,
    /// Name of the emitted event.
    pub event_name: String,
    /// Event signature, when provided.
    pub event: Option<String>,
    /// Transaction emitting the event.
    pub transaction_id: TxId,
    /// Decoded event parameters. Values are the indexer's text form of each parameter.
    pub result: BTreeMap<String, String>,
    /// ABI types of the decoded parameters, when provided.
    pub result_type: Option<std::collections::HashMap<String, String>>,
    /// Whether the indexer reports the transaction as unconfirmed.
    #[serde(rename = "_unconfirmed")]
    pub unconfirmed: Option<bool>,
}

fn validate_confirmation(confirmed: Option<bool>, unconfirmed: Option<bool>) -> Result<()> {
    if confirmed == Some(true) && unconfirmed == Some(true) {
        return Err(Error::invalid("only_confirmed and only_unconfirmed cannot both be true"));
    }
    Ok(())
}

fn validate_limit(limit: Option<u16>) -> Result<()> {
    if limit.is_some_and(|limit| !(1..=200).contains(&limit)) {
        return Err(Error::invalid("limit must be between 1 and 200"));
    }
    Ok(())
}
