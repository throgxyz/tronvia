#![cfg(feature = "jsonrpc")]

mod support;

use std::time::Duration;

use serde_json::json;
use tronvia::{
    Client, Error, NILE,
    jsonrpc::RpcCall,
    primitives::{Address, Bytes, Trx},
};

fn call() -> RpcCall {
    RpcCall::new(Address::from_evm_bytes([0xab; 20]))
}

#[tokio::test]
async fn rpc_call_and_estimate_preserve_units() {
    let (url,server) = support::serve(5, |request| {
        assert_eq!(request.method,"POST");
        assert_eq!(request.target,"/rpc/jsonrpc");
        let id = request.body["id"].as_u64().unwrap();
        let to = format!("0x{}", "ab".repeat(20));
        let full = json!({"to":to, "from":format!("0x{}", "cd".repeat(20)), "value":"0xf4240", "data":"0x0012"});
        let (method, params, result) = match id {
            1 => ("eth_call", json!([{"to":to},"latest"]), "0x"),
            2 => ("eth_call", json!([full,"latest"]), "0x00aB"),
            3 => ("eth_estimateGas", json!([full]), "0x6cfe"),
            4 => ("eth_estimateGas", json!([{"to":to,"value":"0x0","data":"0x"}]), "0x0"),
            5 => ("eth_estimateGas", json!([{"data":"0xab"}]), "0x1"),
            _ => unreachable!(),
        };
        assert_eq!(request.body,json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        json!({"jsonrpc":"2.0","id":id,"result":result})
    }).await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let mut req = call();
    assert!(rpc.eth_call(&req).await.unwrap().is_empty());
    req.from = Some(Address::from_evm_bytes([0xcd; 20]));
    req.value = Some(Trx::from_sun(1_000_000).unwrap());
    req.data = Some(vec![0, 0x12].into());
    assert_eq!(rpc.eth_call(&req).await.unwrap().as_ref(), &[0, 0xab]);
    assert_eq!(rpc.estimate_gas(&req).await.unwrap(), 27902);
    req.from = None;
    req.value = Some(Trx::from_sun(0).unwrap());
    req.data = Some(Bytes::new());
    assert_eq!(rpc.estimate_gas(&req).await.unwrap(), 0);
    req.value = None;
    req.to = None;
    req.data = Some(vec![0xab].into());
    assert_eq!(rpc.estimate_gas(&req).await.unwrap(), 1);
    server.await.unwrap();
}

#[tokio::test]
async fn rpc_execution_errors_keep_data() {
    let (url, server) = support::serve(4, |request| {
        let id = request.body["id"].as_u64().unwrap();
        let error = match id {
            1 => json!({"code":3,"message":"revert","data":"0xdeadbeef"}),
            2 => json!({"code":3,"message":"empty","data":"0x"}),
            3 => json!({"code":-32000,"message":"failed","data":{"details":"fixture"}}),
            4 => json!({"code":-32602,"message":"bad argument"}),
            _ => unreachable!(),
        };
        json!({"jsonrpc":"2.0","id":id,"error":error})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let err = rpc.eth_call(&call()).await.unwrap_err();
    assert_eq!(err.rpc_revert_data().unwrap().as_ref(), &[0xde, 0xad, 0xbe, 0xef]);
    assert!(matches!(err,Error::JsonRpcExecution{code:3, message,..} if message=="revert"));
    assert_eq!(rpc.estimate_gas(&call()).await.unwrap_err().rpc_revert_data(), Some(Bytes::new()));
    let err = rpc.eth_call(&call()).await.unwrap_err();
    assert!(err.rpc_revert_data().is_none());
    assert!(
        matches!(err,Error::JsonRpcExecution{code:-32000,data,..} if data["details"]=="fixture")
    );
    assert!(matches!(rpc.estimate_gas(&call()).await, Err(Error::JsonRpc { code: -32602, .. })));
    server.await.unwrap();
}

#[tokio::test]
async fn malformed_results_and_invalid_requests_are_distinct() {
    let results = [
        json!(null),
        json!("ab"),
        json!("0xa"),
        json!("0xzz"),
        json!(null),
        json!("0x00"),
        json!("0x10000000000000000"),
    ];
    let (url, server) = support::serve(results.len(), move |request| {
        let id = request.body["id"].as_u64().unwrap();
        json!({"jsonrpc":"2.0","id":id,"result":results[id as usize-1]})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    for mut invalid in [RpcCall::default(), call()] {
        if invalid.to.is_some() {
            invalid.value = Some(Trx::from_sun_unchecked(-1));
        }
        assert!(matches!(rpc.eth_call(&invalid).await, Err(Error::InvalidInput(_))));
        assert!(matches!(rpc.estimate_gas(&invalid).await, Err(Error::InvalidInput(_))));
    }
    for _ in 0..4 {
        assert!(matches!(rpc.eth_call(&call()).await, Err(Error::Malformed(_))));
    }
    for _ in 0..3 {
        assert!(matches!(rpc.estimate_gas(&call()).await, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}

#[tokio::test]
#[ignore = "requires Nile JSON-RPC"]
async fn nile_read_only_decimals() {
    let rpc = Client::builder(NILE).request_timeout(Duration::from_secs(12)).build().unwrap().rpc();
    let mut req = RpcCall::new("41140c2b4d98ac2c02386485ca79abce9e30b5ede5".parse().unwrap());
    req.data = Some(vec![0x31, 0x3c, 0xe5, 0x67].into());
    let response = rpc.eth_call(&req).await.unwrap();
    assert_eq!(response.len(), 32);
    assert!(rpc.estimate_gas(&req).await.unwrap() > 0);
}
