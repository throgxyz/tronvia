mod support;

use serde_json::{Value, json};
use support::serve;
use tron_primitives::{Address, TxId};
use tronvia::{Client, Error};

#[tokio::test]
async fn block_receipts_reject_repeated_transaction_ids_across_namespaces() {
    let first = json!({"id": hex::encode([1; 32]), "blockNumber": 9});
    let second = json!({"id": hex::encode([2; 32]), "blockNumber": 9});
    let mut replies = [
        json!([first, second]),
        json!([first, second, first]),
        json!([first, first]),
        json!([second, second]),
    ]
    .into_iter();
    let (url, server) = serve(replies.len(), move |_| replies.next().unwrap()).await;
    let client = Client::builder(url).build().unwrap();
    assert_eq!(client.wallet().get_transaction_infos_by_block(9).await.unwrap().len(), 2);
    for result in [
        client.wallet().get_transaction_infos_by_block(9).await,
        client.solidity().get_transaction_infos_by_block(9).await,
        client.pbft().get_transaction_infos_by_block(9).await,
    ] {
        assert!(matches!(result, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}

#[tokio::test]
async fn internal_transactions_distinguish_absent_and_malformed_addresses() {
    let id = TxId::from([1; 32]);
    let caller = Address::from_evm_bytes([2; 20]);
    let recipient = Address::from_evm_bytes([3; 20]);
    let hash = hex::encode([4; 32]);
    let mut calls = [
        json!({"hash": hash}),
        json!({"hash": hash, "caller_address": "", "transferTo_address": ""}),
        json!({
            "hash": hash,
            "caller_address": caller.to_hex(),
            "transferTo_address": recipient.to_hex()
        }),
        json!({"hash": hash, "caller_address": "01"}),
        json!({"hash": hash, "transferTo_address": hex::encode([0x42; 21])}),
    ]
    .into_iter();
    let (url, server) = serve(calls.len(), move |_| {
        json!({
            "id": hex::encode(id),
            "blockNumber": 9,
            "internal_transactions": [calls.next().unwrap()]
        })
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    for expected in [(None, None), (None, None), (Some(caller), Some(recipient))] {
        let info = wallet.get_transaction_info(id).await.unwrap().unwrap();
        let call = &info.internal_transactions[0];
        assert_eq!((call.caller_address, call.transfer_to_address), expected);
    }
    for _ in 0..2 {
        assert!(matches!(wallet.get_transaction_info(id).await, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}

fn block(height: u8, id: u8) -> Value {
    json!({"blockID": hex::encode([id; 32]), "block_header": {"raw_data": {"number": height}}})
}

#[tokio::test]
async fn latest_blocks_reject_excess_duplicates_and_out_of_order_heights() {
    let mut replies = [
        json!({"block": [block(8, 8), block(9, 9), block(10, 10)]}),
        json!({"block": [block(9, 9), block(9, 10)]}),
        json!({"block": [block(9, 9), block(10, 9)]}),
        json!({"block": [block(10, 10), block(9, 9)]}),
    ]
    .into_iter();
    let count = replies.len();
    let (url, server) = serve(count, move |_| replies.next().unwrap()).await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    for _ in 0..count {
        assert!(matches!(wallet.get_blocks_by_latest_num(2).await, Err(Error::Malformed(_))));
    }
    server.await.unwrap();
}

#[tokio::test]
async fn block_ranges_reject_duplicate_hashes_at_distinct_heights() {
    let (url, server) = serve(1, |_| json!({"block": [block(8, 8), block(9, 8)]})).await;
    let node = Client::builder(url).build().unwrap().solidity();
    assert!(matches!(node.get_blocks_by_range(8, 10).await, Err(Error::Malformed(_))));
    server.await.unwrap();
}
