# Changelog

## 0.1.1 (unreleased)

### Added

- JSON-RPC log queries, filter creation, polling and retained log retrieval.
- Read-only examples for Nile accounts, mainnet TRC-20 history and unsigned transfer preflight.
- Typed JSON-RPC block and log filters alongside the raw JSON API.

### Fixed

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
