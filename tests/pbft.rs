mod support;

use serde_json::json;
use support::serve;
use tron_primitives::{Address, Trx};
use tronvia::Client;

#[tokio::test]
async fn pbft_reads_use_the_walletpbft_namespace() {
    let account = Address::from_evm_bytes([1; 20]);
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.target, "/rpc/walletpbft/getaccount");
        assert_eq!(request.body["address"], account.to_hex());
        json!({"address": hex::encode(account.as_bytes()), "balance": 8})
    })
    .await;
    let pbft = Client::builder(url).build().unwrap().pbft();
    let account = pbft.get_account(account).await.unwrap();
    assert_eq!(account.balance(), Trx::from_sun(8).unwrap());
    server.await.unwrap();
}

#[tokio::test]
async fn pbft_receipt_and_witness_boundaries() {
    use tronvia::{Error, types::ReceiptConfirmation};

    let mut responses = [
        json!({}),
        json!([]),
        json!([{"id":hex::encode([1;32]),"blockNumber":9}]),
        json!([{"id":hex::encode([1;32]),"blockNumber":8}]),
        json!({"witnesses":[]}),
        json!({"witnesses":[{"address":"01"}]}),
    ]
    .into_iter();
    let (url, server) = serve(6, move |_| responses.next().unwrap()).await;
    let pbft = Client::builder(url).build().unwrap().pbft();
    assert!(matches!(pbft.get_transaction_infos_by_block(-1).await, Err(Error::InvalidInput(_))));
    for (offset, limit) in [(-1, 1), (0, -1)] {
        assert!(matches!(
            pbft.get_paginated_now_witness_list(offset, limit).await,
            Err(Error::InvalidInput(_))
        ));
    }
    for height in [0, 7] {
        assert!(pbft.get_transaction_infos_by_block(height).await.unwrap().is_empty());
    }
    let rows = pbft.get_transaction_infos_by_block(9).await.unwrap();
    assert_eq!(rows[0].confirmation(), ReceiptConfirmation::Included);
    assert!(matches!(pbft.get_transaction_infos_by_block(9).await, Err(Error::Malformed(_))));
    assert!(pbft.get_paginated_now_witness_list(0, 0).await.unwrap().is_empty());
    assert!(matches!(pbft.get_paginated_now_witness_list(0, 1).await, Err(Error::Malformed(_))));
    server.await.unwrap();
}
