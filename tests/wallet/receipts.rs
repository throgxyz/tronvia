use super::*;

#[tokio::test]
async fn fetches_header_only_blocks_and_block_receipts_with_legacy_header_fallback() {
    let mut calls = 0;
    let tx_id = TxId::from([42; 32]);
    let (url, server) = serve_responses(6, move |request| {
        assert_eq!(request.method, "POST");
        calls += 1;
        match (calls, request.target.as_str()) {
            (1, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"detail": false}));
            }
            (2, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"id_or_num": "10", "detail": false}));
            }
            (3, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"id_or_num": "10", "detail": false}));
                return (404, json!({}));
            }
            (4, "/rpc/wallet/getblockbynum") => {
                assert_eq!(request.body, json!({"num": 10}));
            }
            (5 | 6, "/rpc/wallet/gettransactioninfobyblocknum") => {
                assert_eq!(request.body, json!({"num": 10, "visible": false}));
                return (200, json!([{
                    "id": hex::encode(tx_id),
                    "blockNumber": if calls == 5 { 10 } else { 11 },
                    "receipt": {"result": "SUCCESS"},
                    "log": [{"address": "0202020202020202020202020202020202020202", "data": "abcd"}],
                }]));
            }
            _ => panic!("unexpected request: {}", request.target),
        }
        (200, json!({
            "blockID": hex::encode([8; 32]),
            "block_header": {"raw_data": {"number": 10, "timestamp": 1234}},
        }))
    }).await;

    let provider = Client::builder(url).build().unwrap().wallet();
    let latest = provider.get_now_block().await.unwrap();
    assert_eq!(latest.number, 10);
    assert_eq!(provider.get_block_by_number(10).await.unwrap(), Some(latest.clone()));
    assert_eq!(provider.get_block_by_number(10).await.unwrap(), Some(latest));
    let receipts = provider.get_transaction_infos_by_block(10).await.unwrap();
    assert_eq!(receipts[0].tx_id, tx_id);
    assert!(receipts[0].is_success());
    assert_eq!(receipts[0].logs.len(), 1);
    let mismatch = provider.get_transaction_infos_by_block(10).await.unwrap_err();
    assert!(mismatch.to_string().contains("different block"));
    server.await.unwrap();
}

#[tokio::test]
async fn pending_receipts_poll_fullnode_and_solidity_with_configured_deadlines() {
    use std::time::Duration;

    let id = TxId::from([7; 32]);
    let mut attempts = 0;
    let (url, server) = serve(3, move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.body, json!({"value":hex::encode(id)}));
        attempts += 1;
        match attempts {
            1 | 2 => assert_eq!(request.target, "/rpc/wallet/gettransactioninfobyid"),
            3 => assert_eq!(request.target, "/rpc/walletsolidity/gettransactioninfobyid"),
            _ => unreachable!(),
        }
        if attempts == 1 {
            json!({})
        } else {
            json!({"id":hex::encode(id),"blockNumber":42,"receipt":{"result":"SUCCESS"}})
        }
    })
    .await;
    let client = Client::builder(url).build().unwrap();
    let signing_wallet = client.wallet().with_signer(signer());
    let pending = || {
        tronvia::PendingTransaction::new(signing_wallet.wallet().clone(), id)
            .with_poll_interval(Duration::from_millis(1))
            .with_timeout(Duration::from_secs(3))
    };
    assert_eq!(pending().tx_id(), id);
    assert_eq!(
        pending().get_receipt().await.unwrap().confirmation(),
        tron_rpc_types::ReceiptConfirmation::Included
    );
    assert_eq!(
        pending().get_solidified_receipt(&client.solidity()).await.unwrap().confirmation(),
        tron_rpc_types::ReceiptConfirmation::Solidified
    );
    server.await.unwrap();
}

#[tokio::test]
async fn pending_respects_retry_after_within_the_confirmation_deadline() {
    use std::time::Duration;

    let id = TxId::from([7; 32]);
    for status in [429, 503] {
        let (url, server) =
            support::serve_responses_with_retry_after(1, Some(10), move |_| (status, json!({})))
                .await;
        let wallet = Client::builder(url).build().unwrap().wallet();
        let error = tronvia::PendingTransaction::new(wallet, id)
            .with_poll_interval(Duration::from_millis(1))
            .with_timeout(Duration::from_millis(250))
            .get_receipt()
            .await
            .unwrap_err();
        assert_eq!(error.tx_id(), Some(id));
        // The one-shot server closes after the first request. Polling too early
        // would replace this response with a connection error.
        assert!(matches!(error, Error::ConfirmationTimeout { last_error: Some(source), .. }
            if source.status_code().map(|code| code.as_u16()) == Some(status)));
        server.await.unwrap();
    }
}

#[tokio::test]
async fn pending_rejects_unmined_and_negative_receipts() {
    let id = TxId::from([7; 32]);
    let hash = hex::encode(id);
    let mut replies = [
        json!({"id":hash}),
        json!({"id":hash,"blockNumber":0}),
        json!({"id":hash,"blockNumber":-1}),
        json!({"id":hash,"blockNumber":1,"blockTimeStamp":-1}),
        json!({"id":hash,"blockNumber":1,"fee":-1}),
        json!({"id":hash,"blockNumber":1,"receipt":{"net_fee":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"energy_fee":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"energy_usage":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"energy_usage_total":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"origin_energy_usage":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"energy_penalty_total":-1}}),
        json!({"id":hash,"blockNumber":1,"receipt":{"net_usage":-1}}),
        json!({"id":hash,"blockNumber":1}),
    ]
    .into_iter();
    let count = replies.len();
    let (url, server) = serve(count, move |_| replies.next().unwrap()).await;
    let client = Client::builder(url).build().unwrap();
    let pending = || tronvia::PendingTransaction::new(client.wallet(), id);
    for _ in 1..count {
        let result = pending().get_solidified_receipt(&client.solidity()).await;
        assert!(matches!(result, Err(Error::Malformed(_))), "{result:?}");
    }
    let receipt =
        pending().require_success().get_solidified_receipt(&client.solidity()).await.unwrap();
    assert!(receipt.is_success());
    assert_eq!(receipt.fee, Trx::ZERO);
    server.await.unwrap();
}

#[tokio::test]
async fn pending_timeout_keeps_the_id_and_last_transient_failure() {
    use std::time::Duration;

    let id = TxId::from([7; 32]);
    let (url, server) = serve_responses(1, move |request| {
        assert_eq!(request.target, "/rpc/wallet/gettransactioninfobyid");
        assert_eq!(request.body, json!({"value":hex::encode(id)}));
        (503, json!({}))
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let error = tronvia::PendingTransaction::new(wallet, id)
        .with_poll_interval(Duration::from_secs(2))
        .with_timeout(Duration::from_millis(250))
        .get_receipt()
        .await
        .unwrap_err();
    assert_eq!(error.tx_id(), Some(id));
    assert!(matches!(error, Error::ConfirmationTimeout { last_error: Some(source), .. }
        if source.status_code() == Some(reqwest::StatusCode::SERVICE_UNAVAILABLE)));
    server.await.unwrap();
}

#[tokio::test]
async fn regression_receipt_fields() {
    let id = TxId::from([7; 32]);
    let mut replies = [
        json!({"contract_address":"ab"}),
        json!({"log":[{"address":"ab".repeat(20),"topics":["00"]}]}),
        json!({"log":[{"address":"ab".repeat(20),"topics":["00".repeat(32)]}]}),
    ]
    .into_iter();
    let (url, server) = serve(3, move |_| {
        let mut reply = replies.next().unwrap();
        reply["id"] = json!(hex::encode(id));
        reply["blockNumber"] = json!(7);
        reply
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    for _ in 0..2 {
        assert!(matches!(wallet.get_transaction_info(id).await, Err(Error::Malformed(_))));
    }
    assert!(wallet.get_transaction_info(id).await.unwrap().is_some());
    server.await.unwrap();
}

#[tokio::test]
async fn strict_polling_preserves_failed_receipts_for_head_and_solidified_reads() {
    use std::time::Duration;

    use tronvia::types::ReceiptConfirmation::{Included, Solidified};

    let id = TxId::from([7; 32]);
    let (url, server) = serve(3, move |_| {
        json!({"id":hex::encode(id),"blockNumber":12,"result":"FAILED","receipt":{"result":"REVERT"}})
    }).await;
    let client = Client::builder(url).build().unwrap();
    let pending = || {
        tronvia::PendingTransaction::new(client.wallet(), id)
            .with_poll_interval(Duration::ZERO)
            .with_timeout(Duration::from_secs(5))
    };
    assert_eq!(pending().poll_interval(), Duration::from_millis(1));
    assert_eq!(pending().timeout(), Duration::from_secs(5));
    assert!(!pending().requires_success());
    assert!(pending().require_success().requires_success());
    let failed = pending().get_receipt().await.unwrap();
    assert!(!failed.is_success());
    for (error, confirmation) in [
        (pending().require_success().get_receipt().await.unwrap_err(), Included),
        (
            pending()
                .require_success()
                .get_solidified_receipt(&client.solidity())
                .await
                .unwrap_err(),
            Solidified,
        ),
    ] {
        assert_eq!(error.tx_id(), Some(id));
        assert!(!error.is_retryable());
        let Error::Reverted(info) = error else { panic!("{error}") };
        assert_eq!(*info, failed.clone().with_confirmation(confirmation));
    }
    server.await.unwrap();
}

#[cfg(feature = "contracts")]
#[tokio::test]
async fn contract_pending_keeps_its_own_success_policy() {
    use tron_contract::{ContractError, PendingContractTx};

    let id = TxId::from([8; 32]);
    let (url, server) =
        serve(2, move |_| json!({"id":hex::encode(id),"blockNumber":12,"result":"FAILED"})).await;
    let client = Client::builder(url).build().unwrap();
    let pending = || tronvia::PendingTransaction::new(client.wallet(), id).require_success();
    let receipt = PendingContractTx::get_receipt(pending()).await.unwrap();
    assert!(!receipt.is_success());
    let error = pending().get_successful_receipt().await.unwrap_err();
    assert!(matches!(error, ContractError::ExecutionFailed(info) if info.tx_id == id));
    server.await.unwrap();
}
