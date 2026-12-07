#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod error;
mod http;
mod node;
mod price;
mod signing;

#[cfg(feature = "contracts")]
mod contract_adapter;
pub mod indexer;
#[cfg(feature = "jsonrpc")]
pub mod jsonrpc;
pub mod pbft;
pub mod solidity;
pub(crate) mod trongrid;
pub mod wallet;

pub use client::{Client, ClientBuilder};
pub use error::{Error, Result};
pub use price::{PricePoint, PriceSchedule};
pub use signing::{PendingTransaction, SigningWallet};
pub use tron_primitives as primitives;
pub use tron_rpc_types as types;
pub use tron_rpc_types::estimate_bandwidth_from_raw_data_hex;
use tron_rpc_types::proto;
pub use wallet::preflight::ResourcePreflight;

/// TronGrid mainnet HTTP endpoint.
pub const MAINNET: &str = "https://api.trongrid.io";
/// TronGrid Nile HTTP endpoint.
pub const NILE: &str = "https://nile.trongrid.io";
/// TronGrid Shasta HTTP endpoint.
pub const SHASTA: &str = "https://api.shasta.trongrid.io";
