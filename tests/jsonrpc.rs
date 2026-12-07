#![cfg(feature = "jsonrpc")]

mod support;

use serde_json::json;
use support::serve;
use tronvia::{Client, Error};

#[tokio::test]
async fn jsonrpc_checks_the_response_id() {
    let (url, server) = serve(2, |request| {
        assert_eq!(request.target, "/rpc/jsonrpc");
        assert_eq!(request.body["jsonrpc"], "2.0");
        assert_eq!(request.body["method"], "eth_blockNumber");
        let id = request.body["id"].as_u64().unwrap();
        match id {
            1 => json!({"id": 1, "jsonrpc": "2.0", "result": "0x12"}),
            2 => json!({"id": 4, "jsonrpc": "2.0", "result": "0x1"}),
            _ => unreachable!(),
        }
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    assert_eq!(rpc.block_number().await.unwrap(), 18);
    assert!(matches!(rpc.block_number().await, Err(Error::Malformed(_))));
    server.await.unwrap();
}

#[tokio::test]
async fn jsonrpc_reads_scalars() {
    let (url, server) = serve(2, |request| {
        let id = request.body["id"].clone();
        let method = request.body["method"].as_str().unwrap();
        let result = match method {
            "eth_chainId" => json!("0x2b6653dc"),
            "web3_clientVersion" => json!("Tron/1"),
            other => panic!("unexpected method: {other}"),
        };
        json!({"id": id, "jsonrpc": "2.0", "result": result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    assert_eq!(rpc.chain_id().await.unwrap(), 0x2b6653dc);
    assert_eq!(rpc.client_version().await.unwrap(), "Tron/1");
    server.await.unwrap();
}
