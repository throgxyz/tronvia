# Changelog

## 0.2.1 (unreleased)

- Add `TRONGRID_MAINNET`, `TRONGRID_NILE` and `TRONGRID_SHASTA` alongside the existing short names.
- Export common primitives and signer types at the crate root and support `maybe_api_key`.
- Add explicit Stake 1.0 queries and current Energy and memo price helpers. Unsuffixed delegation methods still query Stake 1.0.
- Add `broadcast_pending` and opt-in receipt success checks.
- Reject negative counts, invalid brokerage percentages and malformed API keys.

## 0.2.0

### Breaking changes

- Public types and signer traits now come from Core 0.7. Applications that
  depend directly on Core 0.6 must update those dependencies to 0.7 when
  passing values between Core and tronvia.

### Added

- Preflight estimates for exhausted network-wide free Bandwidth.
- JSON-RPC finalized block selection and nullable transaction counts.
- JSON-RPC block and indexed transaction reads, sync progress, read-only contract calls,
  Energy estimates and structured RPC execution errors.
- Stake 2.0 preflight for freezing, unfreezing, delegation, reclaim and withdrawal.
- PBFT receipt and witness pages, FullNode block balance traces and legacy metrics summaries.
- Typed JSON-RPC queries for mined transactions, individual receipts and block receipts.
- JSON-RPC log queries, filter creation, polling and retained log retrieval.
- Read-only examples for Nile accounts, mainnet TRC-20 history and unsigned transfer preflight.
- Typed JSON-RPC block and log filters alongside the raw JSON API.

### Fixed

- Reject duplicate transaction IDs within a block's native receipts and malformed internal transaction addresses.
- Validate block list sizes, distinct IDs and increasing heights for range and latest-block queries.
- Reject native receipts with invalid block heights, negative fees or negative usage.
- Honor HTTP Retry-After during confirmation polling within the original deadline.
- Preserve proposal entry order for JSON broadcast. Reject duplicate keys and lossy encodings.
- Preflight rejects zero expected signatures and inconsistent contract type URLs.
- Accept nonzero earliest heights from LiteNodes and reject duplicate or misordered RPC receipts.
- Distinguish unknown blocks and known transactions without block information from malformed results.
- Constant calls preserve VM failures even when the node accepted the request. Energy simulation rejects these failures.
- Preflight includes a single multi-signature charge when more than one signature is expected.
- Price changes at the same timestamp retain node order.
- Contract confirmation timeout diagnostics include the transaction ID.

### Changed

- The packaged SDK uses a pre-generated TronGrid client. OpenAPI generation runs separately in development and CI.
- Require serde_json 1.0.157 or newer.
- Automatic fee estimation only falls back when the dedicated estimator appears unavailable. If simulation also fails, `Error::EnergyEstimation` preserves both failures.
- Fee simulation and preflight reject missing Energy usage. Ordinary constant reads still accept omitted usage.
- Malformed log topics, invalid nonempty receipt contract addresses and decreasing historical price timestamps return `Error::Malformed`.
- Node and TronGrid GET requests share a retry policy. POST requests remain single-attempt.
