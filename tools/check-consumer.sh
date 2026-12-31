#!/bin/sh
# Run after the locked all-feature tests have populated the Cargo cache.
set -eu
cd "$(dirname "$0")/.."
sdk=$(cd "${1:-.}" && pwd)
consumer=$(mktemp -d)
trap 'rm -rf "$consumer"' EXIT
cp "$sdk/Cargo.lock" "$consumer/Cargo.lock"
mkdir "$consumer/src"
cat > "$consumer/Cargo.toml" <<EOF
[package]
name = "tronvia-consumer"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
tronvia = { path = "$sdk", features = ["contracts", "jsonrpc"] }
EOF
cat > "$consumer/src/main.rs" <<'EOF'
use tronvia::{Client, Result};

fn main() -> Result<()> {
    let client = Client::mainnet().build()?;
    let _ = (client.wallet(), client.solidity(), client.pbft(), client.indexer(), client.rpc());
    Ok(())
}
EOF
cargo check --offline --manifest-path "$consumer/Cargo.toml" --target-dir "${CARGO_TARGET_DIR:-$PWD/target}"
