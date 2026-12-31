# Phase 0 review for tron-core 0.7

This document records the baseline before PF-1. See the [current coverage](api-plan.md#preflight-coverage-by-contract-variant) for the updated tronvia estimates.

Freeze the shared API for the [planned SDK work](api-plan.md) with the five
additional decoders in `tron-rpc-types`. Keep the existing signatures, enum
variants and package versions. RPC-1 and PF-1 can proceed independently in
the SDKs. Registry packaging and dependency policy still need release checks.

## A · Shared types

An external Rust 2024 crate on 1.91.1 depended only on renamed `tronz` (full)
and `tronvia` (contracts, jsonrpc) from the sibling checkouts. Both Solidity
and JSON ABI invocations of `grpc::tron_sol!` compiled. `cargo tree` showed
one source and version (0.7.0) each for tron-primitives, tron-abi, tron-rpc-types,
tron-signer, tron-contract and tron-sol-macro.

To repeat the registry compatibility check from tronvia, run
`python3 tools/check-dual-sdk.py ../tronz` with a tronz 0.7 checkout.
The temporary consumer checks shared Core packages, contract bindings and
Stake 2.0 decoding. Add `--live` to compare the solidified header at mainnet
height 79,100,000 and a transaction receipt from that block over HTTP and gRPC.
The live tests only read public chain data.

| Value | Shared representation | Adapter responsibility |
| --- | --- | --- |
| Account or contract | `Address` | Validate the wire format. Convert EVM bytes with the TRON prefix exactly once. |
| Transaction hash | `TxId` | Check the requested ID against the result. Keep block hashes separate. |
| Amount | `Trx` in sun, `Trc10Amount` for TRC-10 call value | Preserve integer token units. Keep RPC hex quantities and gas fields distinct. |
| Event | `Log` for address, topics and data | Preserve location and removal metadata in `RpcLog`. |
| Native receipt | `TransactionInfo` | Preserve execution, VM status and confirmation source. Model RPC receipts separately. |
| Pending contract write | `PendingContractTx` and `ContractError` | Preserve transaction IDs and causes on timeout. Keep raw RPC errors in tronvia. |

Reproduce the type checks in an external crate with dependency aliases
`grpc` for tronz and `http_sdk` for tronvia. Run `cargo +1.91.1 check` and
`cargo +1.91.1 tree -d` there. Keep these dependencies out of tronvia itself.

```rust
pub fn address(a: http_sdk::primitives::Address) -> grpc::Address { a }
pub fn id(t: http_sdk::primitives::TxId) -> grpc::primitives::TxId { t }
pub fn amount(a: http_sdk::primitives::Trx) -> grpc::Trx { a }
pub fn log(l: http_sdk::primitives::Log) -> grpc::primitives::Log { l }
pub fn receipt(r: grpc::rpc::types::TransactionInfo) -> http_sdk::types::TransactionInfo { r }
pub async fn wait(p: http_sdk::PendingTransaction)
    -> Result<http_sdk::types::TransactionInfo, grpc::ContractError>
{
    grpc::PendingContractTx::get_receipt(p).await
}
```

### Nile receipt comparison

Read-only sample at height 74,055,771, transaction
`914bd30e70eddffff78f52200ecf0f33ed11728814a0eb20065a567739497f8f`.
Compare `walletsolidity/gettransactioninfobyid` with `eth_getTransactionReceipt`
using the same ID prefixed with `0x` for RPC.

- Native fee was 3,135,200 sun, including 2,790,200 energy and 345,000 bandwidth.
  RPC `gasUsed` (0x6cfe) times `effectiveGasPrice` (0x64) reproduced only the
  energy fee. Never infer the total fee from that product.
- RPC returned a null `contractAddress` and a populated `to`. The native receipt
  had a contract address and return bytes. An RPC result alone cannot establish
  native return data or SolidityNode confirmation.
- Both logs had the same emitter bytes, topics and data. Mapping only to `Log`
  would discard the RPC block hash, height, timestamp, transaction hash,
  transaction index 5, log index 0 and `removed = false`.

Keep RPC selectors, quantity parsing, filter IDs, nullable results and indexer
pagination local. Preserve RPC error data for revert decoding in RPC-3.

## B · Preflight

The [coverage table](api-plan.md#preflight-coverage-by-contract-variant) matches
all 37 variants dispatched in [transaction.rs](../src/wallet/transaction.rs).
Both SDKs decode a raw contract before selecting a fee model. The consumer
test `builds_a_stake_v2_freeze` originally recovered the right protobuf bytes
but received `Ok(None)` from Core. It now recovers owner, amount and resource.

| Stage | Count | Verification |
| --- | ---: | --- |
| Builders | 37 | All dispatched variants appear in the coverage table. |
| Typed raw decoding | 9 | Four existing cases plus the five below. The other 28 return `Ok(None)`. |
| Fee estimates | 4 | Both SDKs handle TRX and TRC-10 transfers, account creation and smart contract calls. |
| Unsupported estimates | 33 | [Wallet tests](../tests/wallet.rs) check `Error::Unsupported` against a fresh local listener before any node request. |

For every PF-1 operation use the decoded `owner_address` as the payer. Check
activation, free and staked bandwidth, signed size, memo and multisign charges
against current parameters. The table identifies additional checks for PF-1.
Special fees remain unverified. Require fixed receipt comparisons before
returning a quote, including a zero quote.

| Operation | Core fields and node inputs | Principal and special fee checks |
| --- | --- | --- |
| FreezeBalanceV2 | `frozen_balance`, `resource`, account balance | Reserve liquid principal separately from burn. Check staking charges. |
| UnfreezeBalanceV2 | `unfreeze_balance`, `resource`, `frozen_v2`, `get_available_unfreeze_count` | Check available stake and slots. Exclude delayed proceeds from spendable balance. Verify unfreeze charges. |
| DelegateResource | `balance`, `resource`, `receiver_address`, `lock_period`, `get_can_delegated_max_size` | Check receiver and lock eligibility. Avoid charging staked principal again. Verify delegation charges. |
| UnDelegateResource | `balance`, `resource`, `receiver_address`, `get_delegated_resource_v2` | Check resource-specific amounts and lock expiry. Separate recovered stake from fees. Verify reclaim charges. |
| WithdrawExpireUnfreeze | `unfrozen_v2`, `expire_time_ms`, `get_can_withdraw_unfreeze_amount` at a known timestamp | Check maturity and withdrawal charges. Keep expected proceeds out of fee funding. |

Run `cargo test --locked --all-features --test wallet` in tronvia and
`cargo test --locked --all-features -p tron-rpc-types` in tron-core.
When adding an estimate, replace its unsupported assertion with positive,
shortfall, malformed-input and fee-boundary cases.
