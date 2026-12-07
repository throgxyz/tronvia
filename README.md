# tronvia

[![Crates.io release pending](https://img.shields.io/badge/crates.io-release%20pending-lightgrey.svg)](#installation)
[![Build API docs locally](https://img.shields.io/badge/docs-build%20locally-blue.svg)](#documentation)
[![License MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue.svg)](#license)
[![Rust 1.91.1+](https://img.shields.io/badge/rust-1.91.1%2B-orange.svg)](https://www.rust-lang.org)
[![CI](https://github.com/throgxyz/tronvia/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/throgxyz/tronvia/actions/workflows/ci.yml)

> 🚧 **Development status**
> tronvia is under active development. The public API may change before the first release.

Async Rust SDK for TRON node HTTP APIs and TronGrid v1. Read chain state, query indexed TRC-20 activity, and build, sign, and broadcast transactions.

Use [tronz](https://github.com/throgxyz/tronz) for gRPC. Both SDKs use shared TRON types from [tron-core](https://github.com/throgxyz/tron-core).

## Installation

Add the Git dependency to your project. The examples use Tokio.

```sh
cargo add tronvia --git https://github.com/throgxyz/tronvia
cargo add tokio --features macros,rt-multi-thread
```

| Cargo feature | Enables |
| --- | --- |
| `contracts` | Typed TRC-20 and TRC-721 bindings |
| `jsonrpc` | Typed JSON-RPC queries through `client.rpc()` |

Both features are opt-in. Transaction signing is available with the default feature set.

## Quick start

Read the latest block and a solidified account on Nile. Set `TRONVIA_API_KEY` if your TronGrid endpoint requires authentication.

```rust,no_run
use tronvia::{Client, NILE, primitives::Address};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = Client::builder(NILE);
    if let Ok(key) = std::env::var("TRONVIA_API_KEY") {
        builder = builder.api_key(key);
    }
    let client = builder.build()?;

    let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;
    let block = client.wallet().get_now_block().await?;
    let account = client.solidity().get_account(address).await?;
    println!("Latest block: {}", block.number);
    println!("Solidified account: {account:?}");
    Ok(())
}
```

Use `Client::mainnet()` for TronGrid mainnet or `Client::builder(url)` for a hosted or self-managed endpoint. Handles from the same client share connection pooling, authentication, and timeouts. Create separate clients when the node and indexer use different URLs.

### Query confirmed TRC-20 history

TronGrid v1 serves indexed account history. A page contains the records and a fingerprint when another page is available.

```rust,no_run
use tronvia::{Client, indexer::Trc20TransactionQuery, primitives::Address};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = Client::mainnet()
    .api_key(std::env::var("TRONVIA_API_KEY")?)
    .build()?;
let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;

let mut query = Trc20TransactionQuery::default();
query.filters.only_confirmed = Some(true);
let page = client.indexer().trc20_transactions(address, &query).await?;
println!("TRC-20 transactions on this page: {}", page.records.len());
# Ok(())
# }
```

## Choose an API handle

| Handle | Use it for |
| --- | --- |
| `client.wallet()` | Latest FullNode state, accounts, blocks, receipts, Energy and Bandwidth, staking and delegation, contract calls, transaction building and broadcast |
| `client.solidity()` | Solidified accounts, blocks and receipts, on-chain price schedules, and constant contract calls |
| `client.pbft()` | PBFT-confirmed reads on endpoints that serve `/walletpbft` |
| `client.indexer()` | TronGrid v1 account history, TRC-20 balances and transfers, internal transactions, and events with fingerprint pagination |
| `client.rpc()` | Chain and network identity, balances, storage, code, transaction counts, and block filters with the `jsonrpc` feature |

## Transactions and fees

- Use `wallet.build_transaction(request)` to obtain an unsigned transaction. Use `wallet.with_signer(signer).send_transaction(request)` to build, sign, and broadcast the same set of contract types.
- Use resource preflight to estimate costs before sending. Contract deployment requires an explicit `fee_limit`. For signer-backed contract calls that omit it, the wallet estimates Energy, reads the chain price, and adds a 20% margin.
- Use `Wallet::broadcast_hex` to submit signed protobuf bytes as-is on endpoints that expose `/wallet/broadcasthex`. JSON broadcast through `/wallet/broadcasttransaction` reconstructs the transaction on the node. The SDK emits proposal parameters in ascending key order during both construction and broadcast so the reconstructed bytes match the signed bytes.
- Use `ClientBuilder::read_retries` to opt in to retries for transient GET failures. POST requests are sent once. If broadcast is uncertain, use the ID from `Error::tx_id()` to look up the result before resubmitting. Check the receipt's execution status through `client.solidity()` when the result must be solidified.

## Documentation

From a source checkout, build and open the API reference.

```sh
cargo doc --locked --all-features --no-deps --open
```

- [TRON API families](https://developers.tron.network/docs/api)
- [TRC-20 account history and fingerprint pagination](https://developers.tron.network/docs/get-trc20-transaction-history)

## Testing

Run the same suites as CI from a source checkout.

```sh
cargo test --locked
cargo test --locked --all-features
```

### Live Nile checks

The ignored smoke tests read public testnet state. Set `TRONVIA_API_KEY` if the gateway requires authentication.

```sh
cargo test --locked --test smoke -- --ignored
```

The write tests check the Nile genesis block before sending transactions and print the transaction IDs before waiting for solidified receipts. Set `TRONVIA_E2E_PRIVATE_KEY` to the key of a disposable Nile signer and `TRONVIA_E2E_RECIPIENT` to a separate address you control. The default endpoint is Nile TronGrid. Set `ALCHEMY_API_KEY` to use [Alchemy Tron Testnet](https://www.alchemy.com/rpc/tron-testnet).

| Check | What it verifies | Signer balance |
| --- | --- | --- |
| `nile_builds_signs` | A 1,000 sun transfer, fixture deployment, and contract call | At least 35 Nile TRX |
| `nile_trc20` | Fixture deployment, a 25-token transfer, solidified balances, and the `Transfer` event | At least 150 Nile TRX |

```sh
cargo test --locked --test testnet_writes nile_builds_signs -- --ignored --nocapture
cargo test --locked --features contracts --test testnet_writes nile_trc20 -- --ignored --nocapture
```

If a write times out, look up the printed transaction ID before repeating the test.

## License

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
