mod support;

use serde_json::json;
use tronvia::{
    Client, Error,
    primitives::{Address, B256},
};

#[tokio::test]
async fn balance_trace_preserves_signed_deltas_and_checks_block() {
    let mut bytes = [3; 32];
    bytes[..8].copy_from_slice(&7i64.to_be_bytes());
    let hash = B256::from(bytes);
    let account = Address::from_evm_bytes([1; 20]);
    let id = B256::repeat_byte(2);
    let trace = json!({
        "block_identifier":{"number":7,"hash":hex::encode(hash)},
        "timestamp":1000,
        "transaction_balance_trace":[{
            "transaction_identifier":hex::encode(id),"type":"TransferContract","status":"SUCCESS",
            "operation":[{"address":account.to_hex(),"amount":-300},{"operation_identifier":1,"address":account.to_hex(),"amount":100}]
        }]
    });
    let mut wrong_height = trace.clone();
    wrong_height["block_identifier"]["number"] = json!(8);
    let mut wrong_hash = trace.clone();
    wrong_hash["block_identifier"]["hash"] = json!(B256::ZERO);
    let mut invalid = trace.clone();
    invalid["transaction_balance_trace"][0]["operation"][0]["address"] = json!("00");
    let mut empty = trace.clone();
    empty.as_object_mut().unwrap().remove("transaction_balance_trace");
    let mut responses =
        [trace, empty, wrong_height, wrong_hash, invalid, json!({}), json!({"Error":"no history"})]
            .into_iter();
    let (url, server) = support::serve(responses.len(), move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.target, "/rpc/wallet/getblockbalance");
        assert_eq!(request.body, json!({"hash":hex::encode(hash),"number":7,"visible":false}));
        responses.next().unwrap()
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    for height in [-1, 8] {
        assert!(matches!(
            wallet.get_block_balance(height, hash).await,
            Err(Error::InvalidInput(_))
        ));
    }
    let trace = wallet.get_block_balance(7, hash).await.unwrap();
    assert_eq!(trace.timestamp_ms, 1000);
    let tx = &trace.transactions[0];
    assert_eq!(tx.tx_id, id);
    assert_eq!(tx.operations[0].amount_sun, -300);
    assert_eq!(tx.operations[0].address, account);
    assert_eq!(tx.operations[1].id, 1);
    assert!(wallet.get_block_balance(7, hash).await.unwrap().transactions.is_empty());
    for _ in 0..4 {
        assert!(matches!(wallet.get_block_balance(7, hash).await, Err(Error::Malformed(_))));
    }
    assert!(matches!(wallet.get_block_balance(7, hash).await, Err(Error::NodeError(_))));
    server.await.unwrap();
}

#[tokio::test]
async fn metrics_distinguish_missing_data_and_disabled_endpoint() {
    let snapshot = json!({
        "interval": 10,
        "node": {"version": "4.8"},
        "blockchain": {"headBlockNum": 123},
        "net": {"connectionCount": 0}
    });
    let mut responses = [
        (200, snapshot),
        (200, json!({})),
        (200, json!({"interval": -1})),
        (200, json!({"Error": "disabled"})),
        (404, json!({})),
    ]
    .into_iter();
    let (url, server) = support::serve_responses(responses.len(), move |request| {
        assert_eq!(request.method, "GET");
        assert_eq!(request.target, "/rpc/monitor/getstatsinfo");
        responses.next().unwrap()
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let metrics = wallet.metrics().await.unwrap().unwrap();
    assert_eq!(metrics.interval_seconds, 10);
    assert_eq!(metrics.version.as_deref(), Some("4.8"));
    assert_eq!(metrics.head_block_number, Some(123));
    assert_eq!(metrics.connection_count, Some(0));
    assert!(wallet.metrics().await.unwrap().is_none());
    assert!(matches!(wallet.metrics().await, Err(Error::Malformed(_))));
    assert!(matches!(wallet.metrics().await, Err(Error::NodeError(_))));
    assert_eq!(
        wallet.metrics().await.unwrap_err().status_code(),
        Some(reqwest::StatusCode::NOT_FOUND)
    );
    server.await.unwrap();
}
