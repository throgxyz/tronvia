# tronvia API completion plan

This plan covers the development checkout using tron-core 0.7 from crates.io. It lists
proposed changes and exclusions for release review. Follow the
[contribution rules](../CONTRIBUTING.md) for each change.

## Scope and evidence

The [gap inventory](api-gaps.csv) tracks 50 method and route decisions. Count each
namespace separately. One Rust method can cover multiple routes. The table excludes
the private generic RPC dispatcher and tracks preflight separately.

| Current status | Count | Disposition |
| --- | ---: | --- |
| Public wrappers delivered | 14 | 10 JSON-RPC, 2 PBFT, 2 diagnostics |
| Internal wrappers with `#[expect(dead_code)]` | 7 | 1 JSON-RPC transaction builder, 6 shielded |
| HTTP routes without direct wrappers | 9 | 2 FullNode, 3 Solidity, 3 PBFT, 1 monitor alias |
| JSON-RPC compatibility methods without wrappers | 8 | Defer until a caller needs them |
| JSON-RPC methods rejected by java-tron | 12 | Exclude from the SDK backlog |

Sources are pinned to java-tron [7eef75b](https://github.com/tronprotocol/java-tron/tree/7eef75b2bad93c41cf5ffb1df90f376cf29b781a/framework/src/main/java/org/tron/core/services).
Use the [HTTP annotations](https://github.com/tronprotocol/java-tron/tree/7eef75b2bad93c41cf5ffb1df90f376cf29b781a/framework/src/main/java/org/tron/core/services/http/servlets)
and the [JSON-RPC implementation](https://github.com/tronprotocol/java-tron/blob/7eef75b2bad93c41cf5ffb1df90f376cf29b781a/framework/src/main/java/org/tron/core/services/jsonrpc/TronJsonRpcImpl.java).
The scan found 120 FullNode suffixes, 44 Solidity and 44 PBFT. Standalone
SolidityNode repeats the Solidity route set. The three root routes are separate.
Counts come from source inspection. Live gateway support may differ.

Of 52 JSON-RPC methods, 31 have public wrappers, 1 has an internal wrapper and
20 fall into the last two rows above. Count typed and raw filter helpers for the
same wire method once. All 9 operations in the [local TronGrid spec](../openapi/trongrid.yaml)
have public wrappers. This does not establish complete hosted API coverage.
Track new indexer requirements separately, including TRC-721 history.

## P0 · Decide what Core needs before publishing it

- [x] **A — Model review.** In one external consumer, compile both SDKs with
  the same six Core packages. Map addresses, transaction IDs, amounts, logs,
  receipts and contract errors to existing Core types. Document any lossy
  conversion using a real fixture. Keep RPC block selectors, hex quantities,
  wire DTOs, filter IDs and indexer pagination in tronvia.
- [x] **B — Preflight review.** Compare all 37 contract variants currently
  dispatched in [build_transaction](../src/wallet/transaction.rs) with
  [Operation::from_contract](../src/wallet/preflight.rs). Phase 0 covered TRX transfer,
  TRC-10 transfer, account creation and smart contract invocation. PF-1
  extended this to five Stake 2.0 operations. Record owner, resource inputs, special fees and
  available Core fields for each proposed addition. Test that unsupported
  cases return `Error::Unsupported` before any network call.

**Core release decision.** Freeze the 0.7 API with the five additional native
decoders. The [Phase 0 review](phase-0-review.md) records the consumer regression,
receipt comparison and PF-1 inputs. Packaging and dependency checks remain separate.

## P0 · Deliver the first public RPC methods

Each row has integration tests under the jsonrpc feature. Keep `client.rpc()` opt-in and preserve existing filter signatures.

| Change | Public API | Acceptance tests |
| --- | --- | --- |
| RPC-1 (done) | `get_transaction_by_hash`, `get_transaction_receipt`, `get_block_receipts` | Typed transaction and receipt records. Validate supplied IDs. Separate absent receipt, empty block, unavailable history and RPC errors. |
| RPC-2 (done) | `get_block_by_hash`, `get_block_by_number`, `get_transaction_by_block_hash_and_index`, `get_transaction_by_block_number_and_index` | Typed selectors and indexes. Exercise hash-only and full transaction blocks, empty blocks, null results and mismatched IDs. |
| RPC-3 (done) | `eth_call`, `estimate_gas` | Share a typed call request. Test hex bytes, zero, overflow, reverts and omitted fields. Verify units against node fixtures. Never sign or broadcast. |

For RPC-1, [java-tron returns null](https://github.com/tronprotocol/java-tron/blob/7eef75b2bad93c41cf5ffb1df90f376cf29b781a/framework/src/main/java/org/tron/core/services/jsonrpc/TronJsonRpcImpl.java#L1010-L1033)
for genesis or an unknown block. The public return type is
`Result<Option<Vec<RpcReceipt>>>`. Keep `Some([])`
distinct from `None`. Use [tests/jsonrpc_methods.rs](../tests/jsonrpc_methods.rs)
for exact method and parameter assertions. Test typed failures through public calls.
Keep generic `JsonRpc::call` private unless a separate compatibility design is accepted.

## P1 · Fill common SDK gaps

- [x] **HTTP-1 — PBFT parity.** Both receipt lists and paginated witnesses
  reuse NodeReader. See [namespace tests](../tests/node_methods.rs) and
  [boundary tests](../tests/pbft.rs). PBFT retains Included confirmation.
- [x] **HTTP-2 — Diagnostics.** [Typed traces and metrics](../src/wallet/diagnostics.rs)
  preserve signed sun deltas and validate block identity. Historical balance
  storage is required. The [legacy metrics endpoint](https://github.com/tronprotocol/java-tron/blob/7eef75b2bad93c41cf5ffb1df90f376cf29b781a/framework/src/main/java/org/tron/core/services/http/servlets/MetricsServlet.java)
  returns a summary through the SDK. An empty object yields None.
- [x] **RPC-4 — Sync state.** Idle includes nodes with no peers. Progress
  carries a starting height, local head and estimated network height.
- [x] **PF-1 — Resource preflight.** [Stake tests](../tests/stake_preflight.rs)
  cover the five operations below. Bandwidth, memo and multisign fees remain
  separate from principal. Recheck eligibility when chain state changes.

Nile read-only checks covered block and transaction lookups, contract simulation,
Energy estimation, sync state and historical balance traces. On the tested Nile and
mainnet TronGrid gateways both PBFT routes returned HTTP 405 for POST and 404 for GET.
The monitor route returned 404. Those three methods have local HTTP fixtures.
Use an endpoint serving the corresponding namespace for live verification.

For the fixed Stake 2.0 tests, synthetic payloads reproduce the signed sizes
of delegation and reclaim at mainnet height 79,000,000 (281 and 279 Bandwidth),
withdrawal at 79,000,001 (253 Bandwidth), and freezing at 79,000,010
(252,000 sun at 1,000 sun per byte). The [mainnet smoke test](../tests/smoke.rs) checks two successful unfreezes
at heights 79,100,000 and 79,100,034. The SDK computed 254 and 255 Bandwidth,
matching both native receipts. Both paid zero sun. The offline test models
sufficient quota. A separate synthetic case with 254 free units for a 255-byte
transaction charges for the full transaction size.

## Preflight coverage by contract variant

The first two rows cover 9 operations in tronvia. The other 28 return `Error::Unsupported` before sending an HTTP request.
The other rows identify what to investigate before adding an estimate.

| Group | Contract variants | Evidence needed |
| --- | --- | --- |
| Supported today | `Transfer`, `TransferAsset`, `CreateAccount`, `TriggerSmartContract` | Keep existing fee and execution fixtures. |
| PF-1 (done) | `FreezeBalanceV2`, `UnfreezeBalanceV2`, `DelegateResource`, `UnDelegateResource`, `WithdrawExpireUnfreeze` | Check principal, resource eligibility, lock periods and bandwidth separately. |
| Deployment | `CreateSmartContract` | Require an explicit fee limit. Validate simulation support before quoting Energy. |
| Stake and rewards | `CancelAllUnfreezeV2`, `FreezeBalanceV1`, `UnfreezeBalanceV1`, `WithdrawBalance` | Check legacy network support and withdrawal rules. |
| Accounts and permissions | `AccountPermissionUpdate`, `SetAccountId`, `UpdateAccount` | Verify permission fees and signature charges independently. |
| Governance | `CreateWitness`, `UpdateWitness`, `UpdateBrokerage`, `VoteWitness`, `ProposalCreate`, `ProposalApprove`, `ProposalDelete` | Check witness registration costs and operation-specific permissions. |
| Assets | `AssetIssue`, `ParticipateAssetIssue`, `UnfreezeAsset`, `UpdateAsset` | Separate issuance fees, token quantities and TRX amounts. |
| Exchanges and markets | `ExchangeCreate`, `ExchangeInject`, `ExchangeTransaction`, `ExchangeWithdraw`, `MarketSellAsset`, `MarketCancelOrder` | Verify pair units, order fees and exchange fees. |
| Contract settings | `ClearContractAbi`, `UpdateEnergyLimit`, `UpdateSetting` | Validate owner and settings separately from contract execution. |

## P2 · Conditional work and exclusions

- [ ] Compare `createCommonTransaction` and JSON-RPC `buildTransaction` against
  existing typed builders. Only add a wrapper for an uncovered use case.
  Validate returned operations before allowing signing.
- [ ] Compare `gettransactionreceiptbyid` with `gettransactioninfobyid`.
  The former formats fee data. Test both payloads before treating them as
  interchangeable. Prefer the existing node-info method for the monitor alias.
- [ ] Review shielded methods together across the three namespaces. Require
  typed inputs and outputs, a documented trust boundary and synthetic fixtures.
  Do not send secret material to public nodes in tests.
- [ ] Leave mining, work and uncle compatibility calls out unless requested.
  Revisit upstream rejections only after a pinned implementation changes.

## Release evidence

For each implemented row, record its public path, test name and feature in the
inventory. Run the [quality checks](../CONTRIBUTING.md#verification). Recheck
the generated bindings, package and dependency graph from a clean checkout.
Review the two scoped exceptions in `deny.toml` when updating Alloy.
The maintenance exception applies only to RUSTSEC-2024-0436. The CC0-1.0
exception applies only to `tiny-keccak` at exactly 2.0.2.

### Core 0.7 registry dependencies

- The external consumer compiles with both optional features. The development
  package list includes the wallet test modules and fixtures. The lockfile
  resolves all six Core crates to 0.7.0 from crates.io.
- With `contracts`, `tron-contract` brings in `syn-solidity 1.8.1` and
  `paste 1.0.15` (RUSTSEC-2024-0436, unmaintained). The same feature brings in
  `alloy-sol-macro-expander 1.8.1` and `tiny-keccak 2.0.2` (CC0-1.0).
  Remove each exception once the corresponding dependency is gone.
- The ignored Alchemy tests compare historical headers against TronGrid.
  The ignored Nile block test checks HTTP and JSON-RPC hashes and timestamp
  units. These checks do not exercise PBFT, monitoring or transaction writes.
