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

mod transactions {
    use serde_json::{Value, json};
    use tronvia::{
        Client, Error,
        jsonrpc::BlockSelector,
        primitives::{B256, U256},
    };

    use super::support;

    fn receipt() -> Value {
        json!({
            "transactionHash": B256::repeat_byte(1), "blockHash": B256::repeat_byte(2),
            "blockNumber":"0xa", "transactionIndex":"0x0", "status":"0x0",
            "from":format!("0x{}", "ab".repeat(20)), "to":null,
            "gasUsed":"0x1", "cumulativeGasUsed":"0x1", "logs":[]
        })
    }

    #[tokio::test]
    async fn typed_queries_preserve_failure_empty_and_null() {
        let id = B256::repeat_byte(1);
        let block = B256::repeat_byte(2);
        let (url, server) = support::serve(7, move |request| {
            let n = request.body["id"].as_u64().unwrap();
            let (method, arg, result) = match n {
                1 => ("eth_getTransactionByHash", json!(id), json!({
                    "hash":id, "blockHash":block,"blockNumber":"0xa","transactionIndex":"0x0",
                    "from":format!("0x{}", "ab".repeat(20)), "to":null, "value":"0x10000000000000000",
                    "input":"0xab","gas":"0x1","gasPrice":"0x64","nonce":"0x0","type":"0x0"
                })),
                2 => ("eth_getTransactionReceipt",json!(id),receipt()),
                3 => ("eth_getBlockReceipts",json!(block),json!([receipt()])),
                4 => ("eth_getBlockReceipts",json!("0xa"),json!([])),
                5 => ("eth_getBlockReceipts",json!("earliest"),Value::Null),
                6 => ("eth_getTransactionByHash",json!(id),Value::Null),
                7 => ("eth_getTransactionReceipt",json!(id),Value::Null),
                _ => unreachable!(),
            };
            assert_eq!(request.target,"/rpc/jsonrpc");
            assert_eq!(request.method,"POST");
            assert_eq!(request.body,json!({"jsonrpc":"2.0","id":n,"method":method,"params":[arg]}));
            json!({"jsonrpc":"2.0","id":n,"result":result})
        }).await;
        let rpc = Client::builder(url).build().unwrap().rpc();
        let tx = rpc.get_transaction_by_hash(id).await.unwrap().unwrap();
        assert_eq!(tx.value, U256::from(1) << 64);
        assert_eq!(tx.transaction_type, Some(0));
        assert_eq!(tx.input.as_ref(), &[0xab]);
        assert!(!rpc.get_transaction_receipt(id).await.unwrap().unwrap().success);
        let rows = rpc.get_block_receipts(BlockSelector::Hash(block)).await.unwrap().unwrap();
        assert_eq!(rows[0].transaction_hash, id);
        assert!(
            rpc.get_block_receipts(BlockSelector::Number(10)).await.unwrap().unwrap().is_empty()
        );
        assert!(rpc.get_block_receipts(BlockSelector::Earliest).await.unwrap().is_none());
        assert!(rpc.get_transaction_by_hash(id).await.unwrap().is_none());
        assert!(rpc.get_transaction_receipt(id).await.unwrap().is_none());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn block_receipts_validate_order_and_unique_ids_after_tag_resolution() {
        let mut second = receipt();
        second["transactionHash"] = json!(B256::repeat_byte(3));
        second["transactionIndex"] = json!("0x1");
        let mut duplicate = second.clone();
        duplicate["transactionHash"] = receipt()["transactionHash"].clone();
        let mut gap = second.clone();
        gap["transactionIndex"] = json!("0x2");
        let mut responses = [
            ("earliest", json!([receipt(), second])),
            ("finalized", json!([receipt(), second])),
            ("latest", json!([receipt(), duplicate])),
            ("latest", json!([second, receipt()])),
            ("latest", json!([receipt(), gap])),
            ("0x0", json!([receipt()])),
        ]
        .into_iter();
        let (url, server) = support::serve(responses.len(), move |request| {
            let (selector, result) = responses.next().unwrap();
            assert_eq!(request.body["method"], "eth_getBlockReceipts");
            assert_eq!(request.body["params"], json!([selector]));
            json!({"jsonrpc":"2.0","id":request.body["id"],"result":result})
        })
        .await;
        let rpc = Client::builder(url).build().unwrap().rpc();
        for tag in [BlockSelector::Earliest, BlockSelector::Finalized] {
            let rows = rpc.get_block_receipts(tag).await.unwrap().unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[1].block_number, 10);
        }
        for tag in [
            BlockSelector::Latest,
            BlockSelector::Latest,
            BlockSelector::Latest,
            BlockSelector::Number(0),
        ] {
            assert!(matches!(rpc.get_block_receipts(tag).await, Err(Error::Malformed(_))));
        }
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rejects_inconsistent_responses_and_preserves_pruned_history() {
        let (url, server) = support::serve(7, |request| {
            let n = request.body["id"].as_u64().unwrap();
            let mut row = receipt();
            let result = match n {
                1 => row,
                2 | 3 => json!([row]),
                4 => {
                    row["status"] = json!("0x2");
                    row
                }
                5 => {
                    row["gasUsed"] = json!("0x10000000000000000");
                    row
                }
                6 => {
                    row["blockNumber"] = json!("0xb");
                    row["transactionIndex"] = json!("0x1");
                    row["transactionHash"] = json!(B256::repeat_byte(3));
                    json!([receipt(), row])
                }
                _ => {
                    return json!({"jsonrpc":"2.0","id":n,"error":{"code":4444,"message":"pruned"}});
                }
            };
            json!({"jsonrpc":"2.0","id":n,"result":result})
        })
        .await;
        let rpc = Client::builder(url).build().unwrap().rpc();
        assert!(matches!(rpc.get_transaction_receipt(B256::ZERO).await, Err(Error::Malformed(_))));
        for selector in [BlockSelector::Number(11), BlockSelector::Hash(B256::ZERO)] {
            assert!(matches!(rpc.get_block_receipts(selector).await, Err(Error::Malformed(_))));
        }
        for _ in 0..2 {
            assert!(matches!(
                rpc.get_transaction_receipt(B256::repeat_byte(1)).await,
                Err(Error::Malformed(_))
            ));
        }
        assert!(matches!(
            rpc.get_block_receipts(BlockSelector::Latest).await,
            Err(Error::Malformed(_))
        ));
        assert!(matches!(
            rpc.get_block_receipts(BlockSelector::Latest).await,
            Err(Error::JsonRpc { code: 4444, .. })
        ));
        server.await.unwrap();
    }
}

#[tokio::test]
async fn rejects_transaction_hash_mismatch_and_invalid_input_bytes() {
    use tronvia::primitives::B256;

    let (url, server) = support::serve(2, |request| {
        let id = &request.body["id"];
        json!({"jsonrpc":"2.0","id":id,"result":{
            "hash":B256::ZERO, "blockHash":B256::repeat_byte(2), "blockNumber":"0xa",
            "transactionIndex":"0x0", "from":format!("0x{}", "ab".repeat(20)),
            "value":"0x0","input":if id == 1 {"0x"} else {"0xa"},
            "gas":"0x1","gasPrice":"0x64","nonce":"0x0"
        }})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    for id in [B256::repeat_byte(1), B256::ZERO] {
        assert!(matches!(rpc.get_transaction_by_hash(id).await, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}

#[tokio::test]
async fn sync_state_distinguishes_idle_progress_and_malformed_results() {
    use tronvia::jsonrpc::SyncStatus;
    let mut results = [
        json!(false),
        json!({"startingBlock":"0x1","currentBlock":"0xa","highestBlock":"0xb"}),
        json!(true),
        json!(null),
        json!({}),
        json!({"startingBlock":"0x1","currentBlock":"0x2","highestBlock":"0x1"}),
        json!({"startingBlock":"0x1","currentBlock":"0x2","highestBlock":"0x10000000000000000"}),
    ]
    .into_iter();
    let (url, server) = support::serve(results.len(), move |request| {
        assert_eq!(request.target, "/rpc/jsonrpc");
        assert_eq!(request.body["method"], "eth_syncing");
        assert_eq!(request.body["params"], json!([]));
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":results.next().unwrap()})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    assert_eq!(rpc.syncing().await.unwrap(), SyncStatus::Idle);
    assert_eq!(
        rpc.syncing().await.unwrap(),
        SyncStatus::Progress { starting_block: 1, current_block: 10, highest_block: 11 }
    );
    for _ in 0..5 {
        assert!(matches!(rpc.syncing().await, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}
