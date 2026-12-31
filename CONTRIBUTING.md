# Contributing to tronvia

Use the [API plan](docs/api-plan.md) and [route inventory](docs/api-gaps.csv)
when adding a method. Update the inventory in the same change as the public API.
Keep each review focused on one behavior and its tests.

## Architecture

- Keep one Rust 2024 crate with MSRV 1.91.1. Preserve the empty default feature
  set. Gate JSON-RPC behind `jsonrpc` and contract adapters behind `contracts`.
- Depend on shared types through tron-core. Keep `tronz`, `tron-provider`,
  `tonic` and cloud SDKs out of the normal dependency graph for every feature set.
  Only propose Core changes for shared semantics demonstrated by both consumers.
- Keep the public handles on `Client`. Route shared node reads through `NodeReader`.
  Keep namespace selection, request timeouts, authentication and retries in
  the existing transport layer. Avoid per-method HTTP clients.
- Separate private wire structs and decoding from public domain types. Keep
  RPC-specific models under `src/jsonrpc/` and indexed records in tronvia.
  Change `openapi/trongrid.yaml` and regenerate `src/trongrid/api.rs` with
  `sh tools/generate.sh`. Never edit the generated file manually.

## Rust and public API

- Follow `rustfmt.toml` with the CI-pinned formatter. Use 100 columns, crate-level
  imports grouped by standard, external and local modules, snake_case methods
  and UpperCamelCase types. Preserve upstream spelling on the wire.
- Use the narrowest visibility. Expose methods on the corresponding handle.
  A private wrapper becomes public only with documented semantics, stable
  parameter types, a return model and an external integration test.
- Prefer existing `Address`, `TxId`, `Trx`, `Bytes` and appropriate integer
  widths. State units in docs and names where ambiguous. Check conversion,
  arithmetic and hex lengths. Never use floats for token amounts or fees.
- New ordinary APIs take typed arguments and return `Result<T>`. Reserve
  `serde_json::Value` for private wire data or explicitly documented raw
  interfaces. Keep existing raw APIs compatible. Provide a constructor or
  `Default` for externally constructible non-exhaustive request types.
- Document each public item in English. For methods, specify namespace,
  feature, units, confirmation level, missing-data behavior and errors.
  Add a compilable example for each new group and note user-visible changes
  in `CHANGELOG.md`.
- Keep `unsafe` forbidden. Avoid `unwrap`, `expect`, indexing and panics on
  external input. Use narrow lint exceptions only with a reason. Do not add
  dead-code suppressions for planned endpoints.

## Errors and transaction safety

- Map bad arguments to `InvalidInput`, malformed or mismatched responses to
  `Malformed`, and unsupported operations to `Unsupported`. Preserve HTTP
  status, retry hints, RPC error codes and recoverable transaction IDs.
- Distinguish absent results, empty arrays, zero quantities and malformed
  fields. Check RPC version and ID, requested transaction hashes, block
  selectors and response identities when the protocol provides them.
- Preserve the opt-in GET retry policy. Send a POST once. After an uncertain
  broadcast or timeout, return the transaction ID so the caller can query it.
  A receipt alone does not prove execution succeeded. Check execution status
  before a dependent operation. Keep inclusion and solidification distinct.
- Never log keys, phrases, passwords, authenticated URLs or full secret-bearing
  request bodies. Use synthetic fixtures. Keep live tests ignored by default.
  Run writes only with explicit authorization, a disposable test wallet, a
  verified network and sender, a named recipient and bounded fees.

## Verification

Run these checks from the repository root. Cargo resolves the shared Core
0.7 crates from crates.io. CI tests stable and Rust 1.91.1 and verifies the
packaged SDK with a separate consumer.

```sh
set -eu
cargo +nightly-2026-08-11 fmt --all -- --check
for rust in stable 1.91.1; do
  cargo +"$rust" test --locked
  cargo +"$rust" test --locked --all-features
  cargo +"$rust" check --locked --features contracts
  cargo +"$rust" check --locked --features jsonrpc
done
sh tools/check-consumer.sh
cargo +stable clippy --locked --all-features --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo +stable doc --locked --all-features --no-deps
sh tools/generate.sh
git diff --exit-code -- src/trongrid/api.rs
git diff --check
```

The consumer check builds an independent application offline after the
all-feature test has cached dependencies. CI reports coverage in a separate
job. To reproduce the summary locally, run the following commands.

```sh
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked --version 0.8.7
cargo llvm-cov --locked --all-features
```

Use `tests/support` for deterministic HTTP fixtures. Exercise a public call
from `tests/`, verifying method, route, parameters and decoding. Cover success,
invalid input, malformed replies, and node errors. Add empty, null, overflow,
timeout, revert and pagination cases where relevant. A single-feature API
also needs a test run with only that feature enabled.

For release review, check the normal dependency tree under default, each
individual feature and all features. Run `cargo deny --all-features check` and
record unresolved findings. Do not weaken license or advisory policy as part
of a feature change. CI checks the package contents
and runs `cargo package --locked --all-features` on pull requests, main and
version tags. It builds the consumer again against the extracted package.
Live test procedures are in the README.
