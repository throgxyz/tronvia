#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo run --locked --manifest-path tools/codegen/Cargo.toml
