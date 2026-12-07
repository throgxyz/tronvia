# tronvia

Async Rust SDK for TRON node HTTP APIs and TronGrid v1. The crate uses the shared address, transaction, signer, and contract types in [tron-core](https://github.com/throgxyz/tron-core).

## Usage

To build a source checkout, run `cargo build --locked`. The shared TRON crates are resolved from crates.io.

```rust,no_run
use tronvia::{Client, indexer::Trc20TransactionQuery, primitives::Address};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = Client::builder("https://api.trongrid.io")
    .api_key(std::env::var("TRONVIA_API_KEY")?)
    .build()?;

let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;
let account = client.solidity().get_account(address).await?;

let mut query = Trc20TransactionQuery::default();
query.filters.only_confirmed = Some(true);
query.filters.only_to = Some(true);
let page = client.indexer().trc20_transactions(address, &query).await?;
# let _ = (account, page);
# Ok(())
# }
```

Use a custom HTTP URL for a self-hosted node or local fixture. TronGrid v1 calls need an endpoint that serves the indexed API. All handles from one client share its connection pool, API key, and timeouts. Separate clients can point at different FullNode, SolidityNode, or indexer endpoints.

## API coverage

| Handle | Implemented operations |
| --- | --- |
| `client.wallet()` | Account, Bandwidth, and resource state, block headers by height, ID, range, or recent count, transaction counts and receipt lookup, witnesses, proposals, market orders, delegation indexes, peers, pending-pool lookup, node info, rewards, chain counters, TRC-10 metadata, Bancor exchanges, order-book pairs and prices, delegation and unfreeze quotas, contract metadata, constant calls, Energy estimation, shielded key helpers, expanded spending keys, payment addresses, spend authorization, TRX transfer, TRC-10 transfer, vote, Stake 2.0 freeze, unfreeze, delegate, reward withdrawal, and contract-call construction, signed broadcast, and resource preflight |
| `client.solidity()` | Solidified accounts, account-id lookup, block headers by height, ID, range, or recent count, transaction counts and receipts, witnesses, market orders, delegation indexes, node info, rewards, price schedules, TRC-10 metadata, Bancor exchanges, order-book pairs and prices, delegation and unfreeze quotas, constant calls, and dedicated Energy estimation |
| `client.pbft()` | The same confirmed reads java-tron serves under `/walletpbft`: accounts, blocks, transactions, receipts, witnesses, TRC-10 metadata, Bancor exchanges, market orders, delegation, quotas, node info, rewards, and price schedules |
| `client.indexer()` | TronGrid v1 account state, native and TRC-20 histories, TRC-20 balances, internal transactions, contract transactions, and events by contract, transaction, or block. Automatic fingerprint pagination follows those histories and the contract-transaction and event lists |
| `client.rpc()` | Scalar JSON-RPC reads with the `jsonrpc` feature: chain and client identity, network status, balances, storage, code, transaction counts, account lists, and block-filter ids. Block, transaction, receipt, log, and call payloads stay internal until they have a field model |

`Wallet::with_signer` builds, signs, and broadcasts every contract type `build_transaction` accepts: transfers, TRC-10 issuance and updates, votes, Stake 1.0 and Stake 2.0, delegation, rewards, governance proposals, witness updates, account and permission changes, Bancor exchanges, market orders, contract deployment, and contract calls. Contract deployment requires `fee_limit`. Automatic send posts the JSON body to `/wallet/broadcasttransaction`. That servlet rebuilds `raw_data` from the JSON contract, and the transaction ID is the hash of the rebuilt bytes. Proposal parameters are emitted in ascending key order both when the transaction is created and when it is broadcast. java-tron's protobuf-java 3.25.8 encodes those map entries in that array order, so the rebuilt parameter matches the signed bytes. `Wallet::broadcast_hex` submits the signed protobuf through `/wallet/broadcasthex` on nodes that expose it. The optional `contracts` feature adds shared TRC-20 and TRC-721 bindings on that wallet. Responses without a settled field model stay inside the crate.

Pass an explicit fee limit to cap a contract call. If a signer-backed contract call omits it, the wallet estimates Energy, reads the current chain price, and adds a 20% margin. Use a supplied fee limit when the estimate or policy requires a different cap. Resource preflight reports estimated costs and does not broadcast.

Set `ClientBuilder::read_retries` to opt in to GET retries. POST requests are sent once. For uncertain broadcast responses, `Error::tx_id()` returns the locally computed ID for follow-up lookup. Inspect the execution status on a receipt, and use the SolidityNode handle when the result must be solidified.

## Verification

```sh
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --test smoke -- --ignored
```

The ignored `smoke` checks read public testnet state. Set `TRONVIA_API_KEY` if the gateway requires authentication.

The separate `testnet_writes` check sends 1,000 sun on Nile, deploys a small fixture contract, and calls it. It waits for solidified receipts and checks the contract's return value. Use a disposable Nile signer funded with at least 35 test TRX and a separate recipient you control. The transfer also activates a fresh recipient. Set `TRONVIA_E2E_PRIVATE_KEY` and `TRONVIA_E2E_RECIPIENT` in your local environment. The default endpoint is Nile TronGrid. Set `ALCHEMY_API_KEY` to run against [Alchemy Tron Testnet](https://www.alchemy.com/rpc/tron-testnet). The test checks the Nile genesis block before it broadcasts.

```sh
cargo test --locked --test testnet_writes -- --ignored --nocapture
```

With the `contracts` feature, a separate Nile check deploys a TRC-20 fixture and uses the typed binding to transfer 25 tokens. It checks both solidified balances and the `Transfer` event. The signer needs at least 150 Nile test TRX in its balance to cover the configured fee caps.

```sh
cargo test --locked --features contracts --test testnet_writes nile_trc20 -- --ignored --nocapture
```

The test prints each transaction ID before waiting for its receipt. If a request or confirmation times out, look up that ID before rerunning the test.

- [TRON API families](https://developers.tron.network/docs/api)
- [TRC-20 account history and fingerprint pagination](https://developers.tron.network/docs/get-trc20-transaction-history)
- [SolidityNode constant contract simulation](https://developers.tron.network/reference/triggerconstantcontract-1)
