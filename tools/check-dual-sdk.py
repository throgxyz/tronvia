"""Check two SDK checkouts together without adding either to the other's dependencies."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("tronz", type=Path, help="path to the tronz workspace")
parser.add_argument("--live", action="store_true", help="also compare mainnet HTTP and gRPC reads")
args = parser.parse_args()
via = Path(__file__).resolve().parents[1]
grpc = (args.tronz / "crates/tronz").resolve(strict=True)

with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    (root / "Cargo.toml").write_text(f"""
[package]
name = "dual-consumer"
version = "0.0.0"
edition = "2024"
rust-version = "1.91.1"
publish = false

[[test]]
name = "cross"
path = "cross.rs"

[dependencies]
grpc = {{ package = "tronz", path = {json.dumps(str(grpc))}, features = ["full"] }}
http_sdk = {{ package = "tronvia", path = {json.dumps(str(via))}, features = ["contracts", "jsonrpc"] }}
axum = {{ version = "0.8", default-features = false, features = ["tokio", "http1", "http2", "json"] }}
http-body-util = "0.1"
serde_json = "1"
hex = "0.4"
prost = "0.14"
prost-types = "0.14"
tokio = {{ version = "1", features = ["rt", "macros", "time"] }}

[profile.dev]
debug = 0
incremental = false
""")
    (root / "cross.rs").write_bytes((via / "tools/dual-sdk.rs").read_bytes())
    (root / "dual-node.rs").write_bytes((via / "tools/dual-node.rs").read_bytes())
    metadata = subprocess.check_output(["cargo", "metadata", "--format-version", "1"], cwd=root)
    packages = json.loads(metadata)["packages"]
    for short in ("abi", "contract", "primitives", "rpc-types", "signer", "sol-macro"):
        name = "tron-" + short
        found = [(p["version"], p["source"]) for p in packages if p["name"] == name]
        if found != [("0.7.0", "registry+https://github.com/rust-lang/crates.io-index")]:
            raise SystemExit(f"Expected one crates.io {name} 0.7.0, found {found}")
    command = ["cargo", "test", "--locked", "--test", "cross"]
    if args.live:
        command += ["--", "--include-ignored", "--test-threads=1"]
    subprocess.run(command, cwd=root, check=True)
