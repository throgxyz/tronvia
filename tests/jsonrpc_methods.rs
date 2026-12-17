#![cfg(feature = "jsonrpc")]

mod support;

use serde_json::json;
use tronvia::{Client, Error};

macro_rules! rpc_case {
    ($test:ident, $name:literal, $params:tt, $result:tt, $method:ident($($args:expr),*),
        |$value:ident| $expected:expr
    ) => {
        #[tokio::test]
        async fn $test() {
            let $value = json!($result);
            let response = $value.clone();
            let (url, server) = support::serve(1, move |request| {
                assert_eq!(request.method, "POST");
                assert_eq!(request.target, "/rpc/jsonrpc");
                assert_eq!(request.body, json!({
                    "jsonrpc": "2.0", "id": 1, "method": $name, "params": $params,
                }));
                json!({"jsonrpc":"2.0","id":1,"result":response})
            }).await;
            let rpc = Client::builder(url).build().unwrap().rpc();
            assert_eq!(rpc.$method($($args),*).await.unwrap(), $expected);
            server.await.unwrap();
        }
    };
}

rpc_case!(block_number, "eth_blockNumber", [], "0x12", block_number(), |_response| 18);
rpc_case!(chain_id, "eth_chainId", [], "0x2b6653dc", chain_id(), |_response| 0x2b6653dc);
rpc_case!(
    client_version,
    "web3_clientVersion",
    [],
    "Tron/v1",
    client_version(),
    |_response| "Tron/v1"
);
rpc_case!(sha3, "web3_sha3", ["0x01"], "0x1234", sha3("0x01"), |_response| "0x1234");
rpc_case!(net_version, "net_version", [], "728126428", net_version(), |_response| "728126428");
rpc_case!(net_listening, "net_listening", [], true, net_listening(), |_response| true);
rpc_case!(
    protocol_version,
    "eth_protocolVersion",
    [],
    "0x41",
    protocol_version(),
    |_response| "0x41"
);
rpc_case!(peer_count, "net_peerCount", [], "0x2", peer_count(), |_response| 2);
rpc_case!(gas_price, "eth_gasPrice", [], "0x64", gas_price(), |_response| 100);
rpc_case!(
    get_balance,
    "eth_getBalance",
    ["0xab", "latest"],
    "0x22",
    get_balance("0xab", "latest"),
    |_response| 34
);
rpc_case!(
    get_storage_at,
    "eth_getStorageAt",
    ["0xab", "0x1", "latest"],
    "0xcafe",
    get_storage_at("0xab", "0x1", "latest"),
    |_response| "0xcafe"
);
rpc_case!(
    get_code,
    "eth_getCode",
    ["0xab", "latest"],
    "0xabcd",
    get_code("0xab", "latest"),
    |_response| "0xabcd"
);
rpc_case!(
    get_block_transaction_count_by_hash,
    "eth_getBlockTransactionCountByHash",
    ["0xab"],
    "0x3",
    get_block_transaction_count_by_hash("0xab"),
    |_response| 3
);
rpc_case!(
    get_block_transaction_count_by_number,
    "eth_getBlockTransactionCountByNumber",
    ["latest"],
    "0x4",
    get_block_transaction_count_by_number("latest"),
    |_response| 4
);
rpc_case!(accounts, "eth_accounts", [], ["0xab"], accounts(), |_response| ["0xab"]);
rpc_case!(new_block_filter, "eth_newBlockFilter", [], "0x2", new_block_filter(), |_response| "0x2");
rpc_case!(
    uninstall_filter,
    "eth_uninstallFilter",
    ["0x1"],
    true,
    uninstall_filter("0x1"),
    |_response| true
);
#[tokio::test]
async fn preserves_rpc_error_and_rejects_invalid_quantities() {
    let (url, server) = support::serve(3, |request| {
        assert_eq!(request.body["method"], "eth_blockNumber");
        match request.body["id"].as_u64().unwrap() {
            1 => json!({"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"unknown method","data":{"detail":"fixture"}}}),
            2 => json!({"jsonrpc":"2.0","id":2,"result":"0x01"}),
            3 => json!({"jsonrpc":"2.0","id":3,"result":"0x10000000000000000"}),
            _ => unreachable!(),
        }
    }).await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    assert!(matches!(
        rpc.block_number().await,
        Err(Error::JsonRpc { code: -32601, message }) if message == "unknown method"
    ));
    assert!(matches!(rpc.block_number().await, Err(Error::Malformed(_))));
    assert!(matches!(rpc.clone().block_number().await, Err(Error::Malformed(_))));
    server.await.unwrap();
}

#[tokio::test]
async fn block_filter_lifecycle() {
    let mut calls = [
        ("eth_newBlockFilter", json!([]), json!("0x1")),
        ("eth_getFilterChanges", json!(["0x1"]), json!(["0xabc"])),
        ("eth_uninstallFilter", json!(["0x1"]), json!(true)),
    ]
    .into_iter();
    let (url, server) = support::serve(3, move |request| {
        let (method, params, result) = calls.next().unwrap();
        assert_eq!(request.body["method"], method);
        assert_eq!(request.body["params"], params);
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let id = rpc.new_block_filter().await.unwrap();
    assert_eq!(rpc.get_filter_changes(&id).await.unwrap(), vec![json!("0xabc")]);
    assert!(rpc.uninstall_filter(&id).await.unwrap());
    server.await.unwrap();
}

rpc_case!(new_filter, "eth_newFilter", [{"fromBlock":"latest"}], "0x5", new_filter(&json!({"fromBlock":"latest"})), |_response| "0x5");
rpc_case!(filter_logs, "eth_getFilterLogs", ["0x5"], [], get_filter_logs("0x5"), |response| {
    response.as_array().unwrap().clone()
});
rpc_case!(logs, "eth_getLogs", [{}], [{"data":"0xaa"}], get_logs(&json!({})), |response| response.as_array().unwrap().clone());

#[tokio::test]
async fn typed_filters_decode_blocks_and_logs() {
    use tronvia::jsonrpc::LogFilter;
    let log = json!({"address":"0x11","topics":["0x22"],"data":"0xaa","removed":false,"blockNumber":"0xf"});
    let mut calls = [
        ("eth_newBlockFilter", json!([]), json!("0x1")),
        ("eth_getFilterChanges", json!(["0x1"]), json!(["0xabc"])),
        ("eth_newFilter", json!([{"fromBlock":"latest"}]), json!("0x2")),
        ("eth_getFilterChanges", json!(["0x2"]), json!([log])),
        ("eth_getFilterLogs", json!(["0x2"]), json!([log])),
        ("eth_getLogs", json!([{"fromBlock":"latest"}]), json!([log])),
    ]
    .into_iter();
    let (url, server) = support::serve(6, move |request| {
        let (method, params, result) = calls.next().unwrap();
        assert_eq!(request.body["method"], method);
        assert_eq!(request.body["params"], params);
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let blocks = rpc.install_block_filter().await.unwrap();
    assert_eq!(rpc.filter_changes(&blocks).await.unwrap(), ["0xabc"]);
    let mut filter = LogFilter::default();
    filter.from_block = Some("latest".into());
    let logs = rpc.install_log_filter(&filter).await.unwrap();
    let changes = rpc.filter_changes(&logs).await.unwrap();
    assert_eq!(changes[0].data, "0xaa");
    assert_eq!(rpc.filter_logs(&logs).await.unwrap(), changes);
    assert_eq!(rpc.logs(&filter).await.unwrap(), changes);
    server.await.unwrap();
}
