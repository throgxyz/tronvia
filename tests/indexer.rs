mod support;

use serde_json::json;
use support::{serve, serve_responses};
use tron_primitives::{Address, TxId, U256};
use tronvia::{
    Client, Error,
    indexer::{
        AccountQuery, ContractEventQuery, ContractTransactionQuery, IndexedEventQuery,
        TransactionQuery, Trc20BalanceQuery, Trc20EventKind, Trc20TransactionQuery, TronGridClient,
    },
};

fn indexer(url: String, key: Option<&str>) -> TronGridClient {
    let mut builder = Client::builder(url);
    if let Some(key) = key {
        builder = builder.api_key(key);
    }
    builder.build().unwrap().indexer()
}

#[tokio::test]
async fn deserializes_indexed_history_and_encodes_pagination_filters() {
    let account = Address::from_evm_bytes([1; 20]);
    let token = Address::from_evm_bytes([2; 20]);
    let sender = Address::from_evm_bytes([3; 20]);
    let tx_id = TxId::from([42; 32]);
    let (url, server) = serve(2, move |request| {
        assert_eq!(request.method, "GET");
        assert!(request.headers.contains("tron-pro-api-key: indexer-key\r\n"));
        let url = reqwest::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
        let filters: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(filters["only_confirmed"], "true");
        assert_eq!(filters["only_to"], "true");
        assert_eq!(filters["min_timestamp"], "1234");
        assert_eq!(filters["order_by"], "block_timestamp,asc");

        if url.path().ends_with("/trc20") {
            assert_eq!(url.path(), format!("/rpc/v1/accounts/{account}/transactions/trc20"));
            assert_eq!(filters["contract_address"], token.to_string());
            assert_eq!(filters["fingerprint"], "cursor+/=");
            json!({
                "success": true,
                "data": [
                    {
                        "transaction_id": hex::encode(tx_id), "block_timestamp": 1235,
                        "token_info": {"address": token, "decimals": 6},
                        "from": sender, "to": account, "type": "Transfer",
                        "value": "18446744073709551616"
                    },
                    {
                        "transaction_id": hex::encode(tx_id), "block_timestamp": 1235,
                        "token_info": {"address": token, "decimals": 6},
                        "from": sender, "to": account, "type": "Approval", "value": "3"
                    }
                ],
                "meta": {"fingerprint": "next"},
            })
        } else {
            assert_eq!(url.path(), format!("/rpc/v1/accounts/{account}/transactions"));
            json!({
                "success": true,
                "data": [{
                    "txID": hex::encode(tx_id), "blockNumber": 55, "block_timestamp": 1235,
                    "ret": [{"contractRet": "SUCCESS"}],
                    "raw_data": {"contract": [{
                        "type": "TransferContract", "parameter": {"value": {
                            "owner_address": sender.to_hex(), "to_address": account, "amount": 123
                        }}
                    }]}
                }],
            })
        }
    })
    .await;

    let client = indexer(url, Some("indexer-key"));
    let mut query = TransactionQuery::default();
    query.only_confirmed = Some(true);
    query.only_to = Some(true);
    query.min_timestamp = Some(1234);
    query.order_by = Some("block_timestamp,asc".into());
    let native = client.account_transactions(account, &query).await.unwrap();
    let transfer = &native.records[0].contracts[0].value;
    assert_eq!(transfer.to_address, Some(account));
    assert_eq!(transfer.amount, Some(123));
    assert!(native.next_fingerprint.is_none());

    let mut token_query = Trc20TransactionQuery::default();
    token_query.filters = query;
    token_query.filters.fingerprint = Some("cursor+/=".into());
    token_query.contract_address = Some(token);
    let page = client.trc20_transactions(account, &token_query).await.unwrap();
    assert_eq!(page.records[0].kind, Trc20EventKind::Transfer);
    assert_eq!(page.records[0].amount, U256::from(u64::MAX) + U256::from(1));
    assert_eq!(page.records[1].kind, Trc20EventKind::Approval);
    assert_eq!(page.next_fingerprint.as_deref(), Some("next"));
    server.await.unwrap();
}

#[tokio::test]
async fn reads_the_additional_trongrid_endpoints_with_their_own_parameters() {
    let account = Address::from_evm_bytes([1; 20]);
    let contract = Address::from_evm_bytes([2; 20]);
    let sender = Address::from_evm_bytes([3; 20]);
    let hash = hex::encode([4; 32]);
    let internal_id = hex::encode([5; 32]);
    let (url, server) = serve(4, move |request| {
        assert_eq!(request.method, "GET");
        assert!(request.headers.contains("tron-pro-api-key: indexer-key\r\n"));
        let url = reqwest::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        let root = format!("/rpc/v1/accounts/{account}");

        if url.path() == root {
            assert_eq!(query.len(), 1);
            assert_eq!(query["only_confirmed"], "true");
            json!({
                "success": true,
                "data": [{"address": account.to_hex(), "balance": 25, "trc20": []}]
            })
        } else if url.path() == format!("{root}/trc20/balance") {
            assert_eq!(query.len(), 3);
            assert_eq!(query["contract_address"], contract.to_string());
            assert_eq!(query["limit"], "5");
            assert_eq!(query["fingerprint"], "previous+/=");
            let mut balance = serde_json::Map::new();
            balance.insert(contract.to_string(), json!("18446744073709551616"));
            json!({"success": true, "data": [balance], "meta": {"fingerprint": "next"}})
        } else if url.path() == format!("{root}/internal-transactions") {
            assert_eq!(query.len(), 3);
            assert_eq!(query["only_to"], "true");
            assert_eq!(query["only_confirmed"], "true");
            assert_eq!(query["min_timestamp"], "1234");
            json!({
                "success": true,
                "data": [{
                    "internal_tx_id": internal_id, "tx_id": hash, "block_timestamp": 1235,
                    "from_address": sender.to_hex(), "to_address": account.to_hex(),
                    "data": {"note": "call", "rejected": false, "call_value": {"_": 1234}},
                }],
            })
        } else {
            assert_eq!(url.path(), format!("/rpc/v1/contracts/{contract}/events"));
            assert_eq!(query.len(), 4);
            assert_eq!(query["event_name"], "Transfer");
            assert_eq!(query["block_number"], "latest");
            assert_eq!(query["only_confirmed"], "true");
            assert_eq!(query["order_by"], "block_timestamp,asc");
            json!({
                "success": true,
                "data": [{
                    "block_number": 42, "block_timestamp": 1235, "event_index": 3,
                    "contract_address": contract, "event_name": "Transfer", "transaction_id": hash,
                    "result": {"to": "0x0101010101010101010101010101010101010101", "value": "10"},
                    "result_type": {"to": "address", "value": "uint256"},
                }],
                "meta": {"fingerprint": "next-event"}
            })
        }
    })
    .await;

    let client = indexer(url, Some("indexer-key"));
    let mut account_query = AccountQuery::default();
    account_query.only_confirmed = Some(true);
    let record = client.account(account, &account_query).await.unwrap().unwrap();
    assert_eq!(record.address, account);
    assert_eq!(record.balance, Some(25));

    let mut balances_query = Trc20BalanceQuery::default();
    balances_query.contract_address = Some(contract);
    balances_query.limit = Some(5);
    balances_query.fingerprint = Some("previous+/=".into());
    let balances = client.trc20_balances(account, &balances_query).await.unwrap();
    assert_eq!(balances.records[0].contract_address, contract);
    assert_eq!(balances.records[0].amount, U256::from(u64::MAX) + U256::from(1));
    assert_eq!(balances.next_fingerprint.as_deref(), Some("next"));

    let mut internal_query = TransactionQuery::default();
    internal_query.only_confirmed = Some(true);
    internal_query.only_to = Some(true);
    internal_query.min_timestamp = Some(1234);
    let page = client.internal_transactions(account, &internal_query).await.unwrap();
    let internal = &page.records[0];
    assert_eq!(internal.tx_id, TxId::from([4; 32]));
    assert_eq!(internal.to_address, Some(account));
    assert_eq!(internal.data.as_ref().unwrap().call_value.as_ref().unwrap()["_"], 1234);

    let mut events_query = ContractEventQuery::default();
    events_query.only_confirmed = Some(true);
    events_query.event_name = Some("Transfer".into());
    events_query.block_number = Some("latest".into());
    events_query.order_by = Some("block_timestamp,asc".into());
    let events = client.contract_events(contract, &events_query).await.unwrap();
    assert_eq!(events.records[0].event_index, 3);
    assert_eq!(events.records[0].transaction_id, TxId::from([4; 32]));
    assert_eq!(events.records[0].result["value"], "10");
    assert_eq!(events.next_fingerprint.as_deref(), Some("next-event"));
    server.await.unwrap();
}

#[tokio::test]
async fn indexer_rejects_unrelated_transfers_wrong_direction_and_wrong_token() {
    let account = Address::from_evm_bytes([1; 20]);
    let other = Address::from_evm_bytes([2; 20]);
    let token = Address::from_evm_bytes([3; 20]);
    let hash = hex::encode([4; 32]);
    let mut token_calls = 0;
    let (url, server) = serve(3, move |request| {
        if request.target.split('?').next().unwrap().ends_with("/trc20") {
            token_calls += 1;
            let (from, to, returned_token) =
                if token_calls == 1 { (account, other, token) } else { (other, account, other) };
            json!({"success": true, "data": [{
                "transaction_id": hash, "block_timestamp": 1, "token_info": {
                    "address": returned_token, "decimals": 6,
                },
                "from": from, "to": to, "type": "Transfer", "value": "1",
            }]})
        } else {
            json!({"success": true, "data": [{
                "txID": hash, "block_timestamp": 1, "raw_data": {"contract": [{
                    "type": "TransferContract", "parameter": {"value": {
                        "owner_address": other, "to_address": token, "amount": 1,
                    }},
                }]},
            }]})
        }
    })
    .await;
    let client = indexer(url, None);
    let error =
        client.account_transactions(account, &TransactionQuery::default()).await.unwrap_err();
    assert!(matches!(error, Error::Malformed(_)));

    let mut query = Trc20TransactionQuery::default();
    query.filters.only_to = Some(true);
    query.contract_address = Some(token);
    let error = client.trc20_transactions(account, &query).await.unwrap_err();
    assert!(matches!(error, Error::Malformed(_)));
    assert!(error.to_string().contains("direction"));
    let error = client.trc20_transactions(account, &query).await.unwrap_err();
    assert!(matches!(error, Error::Malformed(_)));
    assert!(error.to_string().contains("different token contract"));
    server.await.unwrap();
}

#[tokio::test]
async fn pagination_keeps_filters_and_followed_fingerprints() {
    use futures::{StreamExt, pin_mut};

    let account = Address::from_evm_bytes([1; 20]);
    let token = Address::from_evm_bytes([2; 20]);
    let mut attempts = 0;
    let (url, server) = serve_responses(3, move |request| {
        attempts += 1;
        let url = reqwest::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
        assert_eq!(url.path(), format!("/rpc/v1/accounts/{account}/transactions/trc20"));
        let filters: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(filters["contract_address"], token.to_string());
        assert_eq!(filters["min_timestamp"], "123");
        match attempts {
            1 => (429, json!({})),
            2 => {
                assert!(!filters.contains_key("fingerprint"));
                (200, json!({"success": true, "data": [], "meta": {"fingerprint": "next+/="}}))
            }
            3 => {
                assert_eq!(filters["fingerprint"], "next+/=");
                (200, json!({"success": true, "data": [], "meta": {"fingerprint": "next+/="}}))
            }
            _ => unreachable!(),
        }
    })
    .await;
    let client = Client::builder(url).read_retries(1).build().unwrap().indexer();
    let mut query = Trc20TransactionQuery::default();
    query.filters.min_timestamp = Some(123);
    query.contract_address = Some(token);
    let stream = client.trc20_transaction_pages(account, query);
    pin_mut!(stream);
    assert_eq!(stream.next().await.unwrap().unwrap().next_fingerprint.as_deref(), Some("next+/="));
    assert!(
        matches!(stream.next().await, Some(Err(Error::Malformed(message))) if message.contains("repeated"))
    );
    assert!(stream.next().await.is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn reads_contract_transactions_and_events_by_transaction_or_block() {
    let contract = Address::from_evm_bytes([2; 20]);
    let caller = Address::from_evm_bytes([3; 20]);
    let tx_id = TxId::from([4; 32]);
    let hash = hex::encode(tx_id);
    let (url, server) = serve(3, move |request| {
        assert_eq!(request.method, "GET");
        let url = reqwest::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(query["only_confirmed"], "true");
        assert_eq!(query["limit"], "20");

        if url.path().ends_with("/transactions") {
            assert_eq!(url.path(), format!("/rpc/v1/contracts/{contract}/transactions"));
            assert_eq!(query["min_timestamp"], "1234");
            assert_eq!(query.len(), 3);
            json!({
                "success": true,
                "data": [{
                    "txID": hash, "blockNumber": 42, "block_timestamp": 1235,
                    "raw_data": {"contract": [{
                        "type": "TriggerSmartContract", "parameter": {"value": {
                            "owner_address": caller.to_hex(), "contract_address": contract,
                        }}
                    }]}
                }],
                "meta": {"fingerprint": "contract-next"}
            })
        } else if url.path().contains("/transactions/") {
            assert_eq!(url.path(), format!("/rpc/v1/transactions/{hash}/events"));
            assert_eq!(query.len(), 2);
            json!({
                "success": true,
                "data": [{
                    "block_number": 42, "block_timestamp": 1235, "event_index": 1,
                    "contract_address": contract, "event_name": "Transfer", "transaction_id": hash,
                    "result": {"value": "10"},
                }],
            })
        } else {
            assert_eq!(url.path(), "/rpc/v1/blocks/42/events");
            assert_eq!(query["fingerprint"], "block+/=");
            assert_eq!(query.len(), 3);
            json!({
                "success": true,
                "data": [{
                    "block_number": 42, "block_timestamp": 1235, "event_index": 2,
                    "contract_address": contract, "event_name": "Approval", "transaction_id": hash,
                    "result": {},
                }],
                "meta": {"fingerprint": "block-next"}
            })
        }
    })
    .await;

    let client = indexer(url, None);
    let mut transactions = ContractTransactionQuery::default();
    transactions.only_confirmed = Some(true);
    transactions.min_timestamp = Some(1234);
    transactions.limit = Some(20);
    let page = client.contract_transactions(contract, &transactions).await.unwrap();
    assert_eq!(page.records[0].contracts[0].value.contract_address, Some(contract));
    assert_eq!(page.next_fingerprint.as_deref(), Some("contract-next"));

    let mut events = IndexedEventQuery::default();
    events.only_confirmed = Some(true);
    events.limit = Some(20);
    let page = client.transaction_events(tx_id, &events).await.unwrap();
    assert_eq!(page.records[0].transaction_id, tx_id);
    assert!(page.next_fingerprint.is_none());

    events.fingerprint = Some("block+/=".into());
    let page = client.block_events(42, &events).await.unwrap();
    assert_eq!(page.records[0].block_number, 42);
    assert_eq!(page.next_fingerprint.as_deref(), Some("block-next"));
    server.await.unwrap();
}

#[tokio::test]
async fn rejects_contract_transactions_and_events_for_a_different_subject() {
    let contract = Address::from_evm_bytes([2; 20]);
    let other = Address::from_evm_bytes([9; 20]);
    let tx_id = TxId::from([4; 32]);
    let hash = hex::encode(tx_id);
    let (url, server) = serve(3, move |request| {
        let path = request.target.split('?').next().unwrap();
        if path.ends_with("/transactions") {
            json!({
                "success": true,
                "data": [{
                    "txID": hash, "block_timestamp": 1, "raw_data": {"contract": [{
                        "type": "TriggerSmartContract", "parameter": {"value": {
                            "contract_address": other,
                        }}
                    }]}
                }],
            })
        } else if path.contains("/transactions/") {
            json!({
                "success": true,
                "data": [{
                    "block_number": 1, "block_timestamp": 1, "event_index": 0,
                    "contract_address": contract, "event_name": "Transfer",
                    "transaction_id": hex::encode([8; 32]), "result": {},
                }],
            })
        } else {
            json!({
                "success": true,
                "data": [{
                    "block_number": 7, "block_timestamp": 1, "event_index": 0,
                    "contract_address": contract, "event_name": "Transfer",
                    "transaction_id": hash, "result": {},
                }],
            })
        }
    })
    .await;

    let client = indexer(url, None);
    let error = client
        .contract_transactions(contract, &ContractTransactionQuery::default())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("requested contract"));
    let error = client.transaction_events(tx_id, &IndexedEventQuery::default()).await.unwrap_err();
    assert!(error.to_string().contains("different transaction"));
    let error = client.block_events(42, &IndexedEventQuery::default()).await.unwrap_err();
    assert!(error.to_string().contains("different block"));
    server.await.unwrap();
}
