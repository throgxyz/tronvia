//! TronGrid v1 indexed accounts, token holdings, transactions and events.
//!
//! The HTTP calls come from `openapi/trongrid.yaml`. Record types stay in this crate.

mod client;
mod convert;
mod types;

pub(crate) mod generated;

pub use client::TronGridClient;
pub use types::{
    AccountQuery, AccountTransaction, ContractEventQuery, ContractTransactionQuery, IndexedAccount,
    IndexedContract, IndexedContractEvent, IndexedContractValue, IndexedEventQuery,
    IndexedInternalTransaction, IndexedTransactionResult, IndexedTrc20Balance,
    InternalTransactionData, TokenInfo, TransactionPage, TransactionQuery, Trc20BalanceQuery,
    Trc20EventKind, Trc20Transaction, Trc20TransactionQuery,
};
