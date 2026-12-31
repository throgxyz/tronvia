# tronvia

[![Crates.io](https://img.shields.io/crates/v/tronvia.svg)](https://crates.io/crates/tronvia)
[![Build API docs locally](https://img.shields.io/badge/docs-build%20locally-blue.svg)](#documentation)
[![License MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue.svg)](#license)
[![Rust 1.91.1+](https://img.shields.io/badge/rust-1.91.1%2B-orange.svg)](https://www.rust-lang.org)
[![CI](https://github.com/throgxyz/tronvia/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/throgxyz/tronvia/actions/workflows/ci.yml)

> 🚧 **Development status**
> tronvia is under active development. The public API may change between 0.x releases. This README describes the development checkout.

Async Rust SDK for TRON node HTTP APIs and TronGrid v1. Read chain state, query indexed TRC-20 activity, and build, sign, and broadcast transactions.

Use [tronz](https://github.com/throgxyz/tronz) for gRPC. Both SDKs use shared TRON types from [tron-core](https://github.com/throgxyz/tron-core).

## Installation

For tronvia 0.2, use Core 0.7 for any direct dependencies that share types or signer traits with the SDK.

```sh
cargo add tronvia@0.2
cargo add tokio --features macros,rt-multi-thread
```

To use this checkout, replace the first command with `cargo add --path ../tronvia` from an adjacent application.

| Cargo feature | Enables |
| --- | --- |
| `contracts` | Typed TRC-20 and TRC-721 bindings |
| `jsonrpc` | Typed JSON-RPC queries through `client.rpc()` |

Both features are opt-in. Transaction signing is available with the default feature set.

## Quick start

Read the latest block and a solidified account on Nile. Set `TRONVIA_API_KEY` if your TronGrid endpoint requires authentication.

```rust,no_run
use tronvia::{Address, Client, TRONGRID_NILE};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder(TRONGRID_NILE)
        .maybe_api_key(std::env::var("TRONVIA_API_KEY").ok())
        .build()?;

    let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;
    let block = client.wallet().get_now_block().await?;
    let account = client.solidity().get_account(address).await?;
    println!("Latest block: {}", block.number);
    println!("Solidified account: {account:?}");
    Ok(())
}
```

Use `Client::mainnet()` for TronGrid mainnet or `Client::builder(url)` for a hosted or self-managed endpoint. Handles from the same client share connection pooling, authentication, and timeouts. Create separate clients when the node and indexer use different URLs.

### Using both SDKs

Both SDKs export `TRONGRID_MAINNET` and `TRONGRID_NILE`. Use each crate’s own
constant. The HTTP client builds locally and selects a node with `wallet()` or
`solidity()`. The gRPC provider connects asynchronously to a specific node.
The short HTTP names `MAINNET`, `NILE` and `SHASTA` remain available.

Use `get_delegated_resource_v1` or `get_delegated_resource_v2` and the matching
`get_delegated_resource_index_v1` or `get_delegated_resource_index_v2` for portable
queries. The unsuffixed methods select Stake 1.0 in tronvia and Stake 2.0 in tronz.

Import transaction models from `tronvia::types` or `tronz::rpc::types`.
HTTP `get_transaction_from_pending` and `get_contract_info` return optional
values, as do gRPC `find_pending_transaction` and `find_contract_info`.
HTTP `total_transaction` and `pending_size` return `i64`, and `burn_trx` returns
`Trx`. The gRPC equivalents return `u64` with the burned amount in sun.
Use `with_strict_signer` on the gRPC builder
to match the owner check in tronvia's `wallet.with_signer`.

`wallet.broadcast(...)` returns a transaction ID. Use `broadcast_pending` to
start tracking a transaction and `require_success` to treat failed execution as
an error. HTTP read retries apply to GET requests only.

### Query confirmed TRC-20 history

TronGrid v1 serves indexed account history. A page contains the records and a fingerprint when another page is available.

```rust,no_run
use tronvia::{Address, Client, indexer::Trc20TransactionQuery};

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
| `client.rpc()` | Chain and network identity, balances, storage, code, blocks, indexed transactions, receipts, simulations, sync status and filters with the `jsonrpc` feature |

### PBFT and FullNode diagnostics

Use a node that serves `/walletpbft`. PBFT receipts carry `Included` in the
shared confirmation model. The SDK keeps these requests on the PBFT endpoint.
FullNode balance traces require historical balance lookup and retained history.
`metrics()` reads a summary from the legacy `/monitor/getstatsinfo` endpoint.
It returns `None` for an empty document and propagates HTTP errors for disabled
routes. Upstream has deprecated this endpoint in favor of Prometheus.

```rust,no_run
# async fn inspect(client: &tronvia::Client, height: i64, hash: tronvia::primitives::B256) -> tronvia::Result<()> {
let pbft = client.pbft();
let receipts = pbft.get_transaction_infos_by_block(height).await?;
let witnesses = pbft.get_paginated_now_witness_list(0, 10).await?;
let trace = client.wallet().get_block_balance(height, hash).await?;
let metrics = client.wallet().metrics().await?;
# Ok(())
# }
```

## Transactions and fees

- Use `wallet.build_transaction(request)` to obtain an unsigned transaction. Use `wallet.with_signer(signer).send_transaction(request)` to build, sign, and broadcast the same set of contract types.
- Use resource preflight to estimate costs before sending. Contract deployment requires an explicit `fee_limit`. For signer-backed contract calls that omit it, the wallet estimates Energy, reads the chain price, and adds a 20% margin.
- Use `Wallet::broadcast_hex` to submit signed protobuf bytes as-is on endpoints that expose `/wallet/broadcasthex`. JSON broadcast through `/wallet/broadcasttransaction` reconstructs the transaction on the node. The initial proposal request sorts keys. JSON broadcast preserves the signed entry order and rejects duplicate keys or encodings it cannot reproduce.
- Use `ClientBuilder::read_retries` to opt in to retries for transient GET failures. POST requests are sent once. If broadcast is uncertain, use the ID from `Error::tx_id()` to look up the result before resubmitting. Check the receipt's execution status through `client.solidity()` when the result must be solidified.

### Estimation and recovery

Pass the expected nonzero signature count to `wallet.preflight(&raw, count)`. More than one signature adds a single `multi_sign_fee` to the total and balance estimate. A successful HTTP call can still report failed execution. Check `revert_reason` before decoding constant call output.

Preflight supports TRX and TRC-10 transfers, account creation, contract calls,
Stake 2.0 freezing and unfreezing, delegation, reclaiming delegated resources,
and withdrawing matured stake. A freeze requires liquid TRX for principal plus
fees. Only fees count toward `total_burn`. The estimate excludes future proceeds.
Eligibility depends on the current resource, lock, quota and maturity state.
An unsupported operation returns `Error::Unsupported` before sending a request.

When `relies_on_free_bandwidth` is true, the quote assumes sufficient network-wide
free Bandwidth. Account quotas alone cannot guarantee availability. Compare
`total_burn_without_free_bandwidth` and `trx_balance_shortfall_without_free_bandwidth`
to budget for the same transaction if the public quota is exhausted.

Automatic fee estimation falls back to a constant call for HTTP 404, 405 or 501 and recognized node messages reporting an unsupported estimator. Other failures propagate directly. If both attempts fail, `Error::EnergyEstimation` retains both errors. Simulation for fee estimates and preflight requires an explicit `energy_used`, including when it is zero.

Native receipts require a positive block height. Negative fees and resource usage
are rejected. Confirmation polling honors a longer HTTP `Retry-After` within the
configured timeout.

Save `pending.tx_id()` before waiting for confirmation. On timeout, both `Error::tx_id()` and the contract adapter’s `ContractError::tx_id()` return this ID. The optional `last_error` records a polling failure when one occurred. Use `PendingTransaction::new(wallet, tx_id)` to resume polling.

With `contracts` enabled, `PendingContractTx::get_receipt()` also returns failed receipts. Use `PendingContractTx::get_successful_receipt()` when execution must succeed.

### Examples

From a checkout, run these commands with addresses for the indicated network. The preflight example builds an unsigned transfer of one Nile TRX and prints estimated fees. None of these examples signs or broadcasts a transaction.

```sh
cargo run --locked --example account
cargo run --locked --example trc20_history -- <mainnet-address>
cargo run --locked --example preflight -- <nile-sender> <nile-recipient>
```

### JSON-RPC transactions and receipts

Enable `jsonrpc`. A missing transaction or receipt yields `None`. A known
empty block yields `Some(vec![])`. Pruned history can return an RPC error.
Use native receipts for total fees and SolidityNode for solidification.
A known transaction without block information yields `Error::RpcTransactionUnlocated`.
Block receipt lists must contain unique transaction IDs in index order.

```rust,no_run
# #[cfg(feature = "jsonrpc")]
# async fn query(client: &tronvia::Client, id: tronvia::primitives::TxId) -> tronvia::Result<()> {
use tronvia::jsonrpc::BlockSelector;

let rpc = client.rpc();
if let Some(tx) = rpc.get_transaction_by_hash(id).await? {
    let receipts = rpc.get_block_receipts(BlockSelector::Hash(tx.block_hash)).await?;
    if let Some(receipt) = rpc.get_transaction_receipt(id).await? {
        println!("Execution succeeded: {}", receipt.success);
    }
}
# Ok(())
# }
```

### JSON-RPC blocks, simulation and synchronization

Use `BlockSelector::Earliest` for the earliest retained block on the node,
`Number(0)` for genesis and `Finalized` for the finalized tag.
`get_block_transaction_count(selector)` returns `None` for an unknown block
and `Some(0)` for an empty block. The original count methods return
`Error::RpcBlockNotFound` for a null result.

With `jsonrpc`, pass `true` for full transactions or `false` for transaction IDs.
`eth_call` simulates at latest state. `estimate_gas` returns Energy units.
Neither method signs or broadcasts. Inspect `Error::rpc_revert_data()` for VM
failure bytes when supplied. An idle sync response can also mean no peers.

```rust,no_run
# #[cfg(feature = "jsonrpc")]
# async fn inspect_rpc(client: &tronvia::Client) -> tronvia::Result<()> {
use tronvia::jsonrpc::BlockSelector;
let rpc = client.rpc();
let state = rpc.syncing().await?;
let block = rpc.get_block_by_number(BlockSelector::Latest, false).await?;
# Ok(())
# }
```

### JSON-RPC filters

Enable `jsonrpc` and keep the same RPC endpoint for the lifetime of a filter. Use `install_block_filter()` or `install_log_filter(&filter)` with a `LogFilter`. Calling `filter_changes(&id)` returns block hashes or `RpcLog` records according to the filter type. Remove the filter with `uninstall_filter(id.as_str())`.

For raw JSON, use `new_block_filter()` for blocks or `new_filter(&filter)` for logs. Poll `get_filter_changes(&id)`, then call `uninstall_filter(&id)` when finished. For log filters, `get_filter_logs(&id)` reads retained logs. Use `get_logs(&filter)` for a single query without installing a filter.

## Documentation

See the [API completion plan](docs/api-plan.md) for known gaps and the [contribution guide](CONTRIBUTING.md) for code and test requirements.

From a source checkout, build and open the API reference.

```sh
cargo doc --locked --all-features --no-deps --open
```

- [TRON API families](https://developers.tron.network/docs/api)
- [TRC-20 account history and fingerprint pagination](https://developers.tron.network/docs/get-trc20-transaction-history)

## Updating the TronGrid client

After editing `openapi/trongrid.yaml`, run `sh tools/generate.sh` and commit the updated `src/trongrid/api.rs`. CI checks that regeneration leaves the working tree unchanged. The generator has a separate lockfile and is only needed when changing the API specification.

## Testing

Run the same suites as CI from a source checkout.

```sh
cargo test --locked
cargo test --locked --all-features
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo +nightly-2026-08-11 fmt --all -- --check
```

### Cross-SDK checks

With tronz 0.7.1 or newer checked out alongside tronvia, run
`python3 tools/check-dual-sdk.py ../tronz`. This builds a separate consumer
and runs both clients against the same loopback server. The fixtures check
block identity, contract addresses, broadcast errors, execution failures,
Stake versions and all nine preflight operations. No public node is needed.
Add `--live` to compare read-only mainnet queries as well.

### Live read-only checks

The ignored tests query mainnet, Nile and Shasta. The Nile block test compares HTTP and JSON-RPC headers. Set `TRONVIA_API_KEY` for authenticated TronGrid HTTP reads.

```sh
cargo test --locked --all-features --test smoke --test rpc_blocks --test rpc_calls -- --ignored --test-threads=1
```

With `ALCHEMY_API_KEY` set, compare historical mainnet and Nile headers across Alchemy and TronGrid and check Alchemy receipts at both confirmation levels.

```sh
cargo test --locked --test alchemy -- --ignored --test-threads=1
```

### Nile writes

The write tests check the Nile genesis block before sending transactions and print the transaction IDs before waiting for solidified receipts. Set `TRONVIA_E2E_PRIVATE_KEY` to the key of a disposable Nile signer and `TRONVIA_E2E_RECIPIENT` to a separate address you control. The default endpoint is Nile TronGrid. Set `ALCHEMY_API_KEY` to use [Alchemy Tron Testnet](https://www.alchemy.com/rpc/tron-testnet).

| Check | What it verifies | Signer balance |
| --- | --- | --- |
| `nile_builds_signs` | A 1,000 sun transfer, fixture deployment, automatic fee cap and comparison of simulated Energy with the solidified receipt | At least 35 Nile TRX |
| `nile_trc20` | Fixture deployment, a 25-token transfer, solidified balances, and the `Transfer` event | At least 150 Nile TRX |

```sh
cargo test --locked --test testnet_writes nile_builds_signs -- --ignored --nocapture
cargo test --locked --features contracts --test testnet_writes nile_trc20 -- --ignored --nocapture
```

If a write times out, look up the printed transaction ID before repeating the test.

## License

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
