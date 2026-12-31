#![cfg(feature = "jsonrpc")]

mod support;

use serde_json::{Value, json};
use tronvia::{
    Client, Error,
    jsonrpc::{BlockSelector, RpcBlockTransactions},
    primitives::B256,
};

const BLOCK: B256 = B256::repeat_byte(1);
const TX: B256 = B256::repeat_byte(2);

fn block(transactions: Value) -> Value {
    json!({"hash":BLOCK, "number":"0x10", "parentHash":B256::ZERO, "timestamp":"0x20",
        "stateRoot":"0x", "gasLimit":"0xff", "gasUsed":"0x0", "transactions":transactions})
}

fn transaction(index: &str) -> Value {
    json!({"hash":TX,"blockHash":BLOCK, "blockNumber":"0x10","transactionIndex":index,
        "from":format!("0x{}", "ab".repeat(20)), "to":null,"value":"0x0",
        "input":"0x","gas":"0x1","gasPrice":"0x64","nonce":"0x0"})
}

#[tokio::test]
async fn reads_blocks_and_indexed_transactions() {
    let (url, server) = support::serve(7, |request| {
        let id = request.body["id"].as_u64().unwrap();
        let (method, params, result) = match id {
            1 => ("eth_getBlockByNumber", json!(["0x10", false]), block(json!([TX]))),
            2 => ("eth_getBlockByHash", json!([BLOCK, true]), block(json!([transaction("0x0")]))),
            3 => (
                "eth_getTransactionByBlockNumberAndIndex",
                json!(["0x10", "0xa"]),
                transaction("0xa"),
            ),
            4 => {
                ("eth_getTransactionByBlockHashAndIndex", json!([BLOCK, "0x0"]), transaction("0x0"))
            }
            5 => ("eth_getBlockByNumber", json!(["latest", true]), block(json!([]))),
            6 => ("eth_getBlockByNumber", json!(["earliest", false]), Value::Null),
            7 => ("eth_getTransactionByBlockHashAndIndex", json!([BLOCK, "0x1"]), Value::Null),
            _ => unreachable!(),
        };
        assert_eq!(request.method, "POST");
        assert_eq!(request.target, "/rpc/jsonrpc");
        assert_eq!(request.body, json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        json!({"jsonrpc":"2.0","id":id,"result":result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let number = BlockSelector::Number(16);
    let block = rpc.get_block_by_number(number, false).await.unwrap().unwrap();
    assert_eq!(block.timestamp, 32);
    assert_eq!(block.state_root, None);
    assert!(matches!(block.transactions,RpcBlockTransactions::Hashes(ids) if ids == [TX]));
    let full = rpc.get_block_by_hash(BLOCK, true).await.unwrap().unwrap();
    assert!(
        matches!(full.transactions,RpcBlockTransactions::Full(txs) if txs.len()==1 && txs[0].hash==TX)
    );
    assert_eq!(
        rpc.get_transaction_by_block_number_and_index(number, 10).await.unwrap().unwrap().hash,
        TX
    );
    assert_eq!(
        rpc.get_transaction_by_block_hash_and_index(BLOCK, 0).await.unwrap().unwrap().hash,
        TX
    );
    let empty = rpc.get_block_by_number(BlockSelector::Latest, true).await.unwrap().unwrap();
    assert!(matches!(empty.transactions,RpcBlockTransactions::Full(txs) if txs.is_empty()));
    assert!(rpc.get_block_by_number(BlockSelector::Earliest, false).await.unwrap().is_none());
    assert!(rpc.get_transaction_by_block_hash_and_index(BLOCK, 1).await.unwrap().is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn rejects_wrong_identifiers_indexes_and_representations() {
    let (url,server)=support::serve(10,|request|{
        let id=request.body["id"].as_u64().unwrap();
        let result=match id {
            1|2 => block(json!([])),
            3 => block(json!([TX])),
            4 => block(json!([transaction("0x0")])),
            5 => block(json!([transaction("0x1")])),
            6 => {let mut tx=transaction("0x0");tx["blockHash"]=json!(B256::ZERO);block(json!([tx]))}
            7 => block(json!(["0x01"])),
            8|9 => transaction("0x0"),
            10 => return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"invalid params"}}),
            _=>unreachable!(),
        };
        json!({"jsonrpc":"2.0","id":id,"result":result})
    }).await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let invalid = BlockSelector::Hash(BLOCK);
    assert!(matches!(rpc.get_block_by_number(invalid, false).await, Err(Error::InvalidInput(_))));
    assert!(matches!(
        rpc.get_transaction_by_block_number_and_index(invalid, 0).await,
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(rpc.get_block_by_hash(B256::ZERO, false).await, Err(Error::Malformed(_))));
    assert!(matches!(
        rpc.get_block_by_number(BlockSelector::Number(17), false).await,
        Err(Error::Malformed(_))
    ));
    for full in [true, false, true, true, false] {
        assert!(matches!(rpc.get_block_by_hash(BLOCK, full).await, Err(Error::Malformed(_))));
    }
    assert!(matches!(
        rpc.get_transaction_by_block_hash_and_index(BLOCK, 1).await,
        Err(Error::Malformed(_))
    ));
    assert!(matches!(
        rpc.get_transaction_by_block_number_and_index(BlockSelector::Number(0), 0).await,
        Err(Error::Malformed(_))
    ));
    assert!(matches!(
        rpc.get_block_by_hash(BLOCK, true).await,
        Err(Error::JsonRpc { code: -32602, .. })
    ));
    server.await.unwrap();
}

#[tokio::test]
#[ignore = "requires public Nile JSON-RPC history"]
async fn nile_block_queries_agree() {
    let client = Client::builder(tronvia::NILE)
        .request_timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap();
    let rpc = client.rpc();
    let number = BlockSelector::Number(74_055_771);
    let block = rpc.get_block_by_number(number, false).await.unwrap().unwrap();
    let header = client.wallet().get_block_by_number(74_055_771).await.unwrap().unwrap();
    assert_eq!(header.hash, block.hash);
    assert_eq!(header.parent_hash, Some(block.parent_hash));
    assert_eq!(u64::try_from(header.timestamp).unwrap() / 1000, block.timestamp);
    let RpcBlockTransactions::Hashes(ids) = block.transactions else { panic!("expected hashes") };
    let full = rpc.get_block_by_hash(block.hash, true).await.unwrap().unwrap();
    let RpcBlockTransactions::Full(txs) = full.transactions else {
        panic!("expected full transactions")
    };
    assert_eq!(ids, txs.iter().map(|tx| tx.hash).collect::<Vec<_>>());
    assert_eq!(
        rpc.get_transaction_by_block_hash_and_index(block.hash, 5).await.unwrap().unwrap().hash,
        ids[5]
    );
    assert_eq!(
        rpc.get_transaction_by_block_number_and_index(number, 5).await.unwrap().unwrap().hash,
        ids[5]
    );
}

#[tokio::test]
async fn node_resolves_earliest_and_finalized() {
    let mut responses =
        [("earliest", false), ("earliest", true), ("finalized", false), ("finalized", true)]
            .into_iter();
    let (url, server) = support::serve(responses.len(), move |request| {
        let (tag, indexed) = responses.next().unwrap();
        let result = if indexed {
            assert_eq!(request.body["params"], json!([tag, "0x0"]));
            transaction("0x0")
        } else {
            assert_eq!(request.body["params"], json!([tag, false]));
            block(json!([TX]))
        };
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    for selector in [BlockSelector::Earliest, BlockSelector::Finalized] {
        assert_eq!(rpc.get_block_by_number(selector, false).await.unwrap().unwrap().number, 16);
        let tx = rpc.get_transaction_by_block_number_and_index(selector, 0).await.unwrap().unwrap();
        assert_eq!(tx.block_number, 16);
    }
    server.await.unwrap();
}

#[tokio::test]
async fn nullable_counts_preserve_absence_zero_and_malformed_values() {
    let by_hash = "eth_getBlockTransactionCountByHash";
    let by_number = "eth_getBlockTransactionCountByNumber";
    let mut replies = [
        (by_hash, json!([BLOCK]), Value::Null),
        (by_number, json!(["0x10"]), Value::Null),
        (by_number, json!(["finalized"]), json!("0x0")),
        (by_hash, json!([BLOCK]), json!("0x01")),
        (by_number, json!(["earliest"]), json!("0x10")),
        (by_hash, json!([BLOCK]), Value::Null),
        (by_number, json!(["latest"]), Value::Null),
    ]
    .into_iter();
    let (url, server) = support::serve(replies.len(), move |request| {
        let (method, params, result) = replies.next().unwrap();
        assert_eq!(request.body["method"], method);
        assert_eq!(request.body["params"], params);
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":result})
    })
    .await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    for selector in [BlockSelector::Hash(BLOCK), BlockSelector::Number(16)] {
        assert_eq!(rpc.get_block_transaction_count(selector).await.unwrap(), None);
    }
    assert_eq!(rpc.get_block_transaction_count(BlockSelector::Finalized).await.unwrap(), Some(0));
    assert!(matches!(
        rpc.get_block_transaction_count(BlockSelector::Hash(BLOCK)).await,
        Err(Error::Malformed(_))
    ));
    assert_eq!(rpc.get_block_transaction_count(BlockSelector::Earliest).await.unwrap(), Some(16));
    assert!(matches!(
        rpc.get_block_transaction_count_by_hash(&format!("{BLOCK:#x}")).await,
        Err(Error::RpcBlockNotFound)
    ));
    assert!(matches!(
        rpc.get_block_transaction_count_by_number("latest").await,
        Err(Error::RpcBlockNotFound)
    ));
    server.await.unwrap();
}

#[tokio::test]
async fn transaction_lookup_distinguishes_unlocated_from_unknown_and_malformed() {
    let mut placeholder = transaction("0x");
    for field in ["blockHash", "blockNumber", "gasPrice"] {
        placeholder[field] = json!("0x");
    }
    placeholder["gas"] = json!("0x0");
    let mut partial = placeholder.clone();
    partial["blockNumber"] = json!("0x0");
    let mut replies =
        [placeholder.clone(), Value::Null, partial, placeholder.clone(), placeholder].into_iter();
    let (url,server)=support::serve(replies.len(),move |request| {
        json!({"jsonrpc":"2.0","id":request.body["id"],"result":replies.next().unwrap()})
    }).await;
    let rpc = Client::builder(url).build().unwrap().rpc();
    let err = rpc.get_transaction_by_hash(TX).await.unwrap_err();
    assert_eq!(err.tx_id(), Some(TX));
    assert!(matches!(err,Error::RpcTransactionUnlocated{tx_id} if tx_id==TX));
    assert!(rpc.get_transaction_by_hash(TX).await.unwrap().is_none());
    for id in [TX, B256::ZERO] {
        assert!(matches!(rpc.get_transaction_by_hash(id).await, Err(Error::Malformed(_))));
    }
    assert!(matches!(
        rpc.get_transaction_by_block_hash_and_index(BLOCK, 0).await,
        Err(Error::Malformed(_))
    ));
    server.await.unwrap();
}
