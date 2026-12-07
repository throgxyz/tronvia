mod support;

use serde_json::json;
use support::serve;
use tron_primitives::{Address, Bytes, ResourceCode, Trx, TxId};
use tron_rpc_types::TriggerSmartContract;
use tronvia::Client;

#[tokio::test]
async fn solidity_routes_reads_to_the_solidified_namespace() {
    let owner = Address::from_evm_bytes([1; 20]);
    let tx_id = TxId::from([7; 32]);
    let (url, server) = serve(4, move |request| {
        assert_eq!(request.method, "POST");
        assert!(request.headers.contains("tron-pro-api-key: fixture-key\r\n"));
        match request.target.as_str() {
            "/rpc/walletsolidity/getnowblock" => json!({
                "blockID": "01".repeat(32),
                "block_header": {"raw_data": {"number": 22, "timestamp": 1234}},
            }),
            "/rpc/walletsolidity/getaccount" => {
                assert_eq!(request.body["address"], owner.to_hex());
                json!({"address": owner.to_hex(), "balance": 123})
            }
            "/rpc/walletsolidity/gettransactioninfobyid" => {
                assert_eq!(request.body["value"], tx_id.to_string().trim_start_matches("0x"));
                json!({"id": hex::encode(tx_id), "blockNumber": 22})
            }
            "/rpc/walletsolidity/estimateenergy" => {
                assert_eq!(request.body["owner_address"], owner.to_hex());
                assert_eq!(request.body["data"], "0a0b");
                json!({"result": {"result": true}, "energy_required": 42})
            }
            path => panic!("unexpected path: {path}"),
        }
    })
    .await;
    let solid = Client::builder(url).api_key("fixture-key").build().unwrap().solidity();
    assert_eq!(solid.get_now_block().await.unwrap().number, 22);
    assert_eq!(solid.get_account(owner).await.unwrap().balance().as_sun(), 123);
    assert_eq!(solid.get_transaction_info(tx_id).await.unwrap().unwrap().tx_id, tx_id);
    let call = TriggerSmartContract {
        owner_address: owner,
        contract_address: Address::from_evm_bytes([2; 20]),
        data: Bytes::from_static(&[0x0a, 0x0b]),
        call_value: Trx::ZERO,
        call_token_value: tron_primitives::Trc10Amount::ZERO,
        token_id: 0,
    };
    assert_eq!(solid.estimate_energy(call).await.unwrap(), 42);
    server.await.unwrap();
}

#[tokio::test]
async fn solidity_reads_catalog_from_the_solidified_namespace() {
    let owner = Address::from_evm_bytes([4; 20]);
    let (url, server) = serve(4, move |request| {
        let path = request.target.split('?').next().unwrap();
        match path {
            "/rpc/walletsolidity/getassetissuebyid" => json!({
                "id": "1000001",
                "name": hex::encode(b"BTT"),
                "abbr": hex::encode(b"B"),
                "precision": 6,
                "owner_address": hex::encode(owner.as_bytes()),
                "total_supply": 1_000,
                "url": hex::encode(b"https://btt.example"),
            }),
            "/rpc/walletsolidity/listexchanges" => {
                assert_eq!(request.method, "GET");
                json!({"exchanges": []})
            }
            "/rpc/walletsolidity/getcandelegatedmaxsize" => {
                assert_eq!(request.body["type"], 0);
                json!({"max_size": 1})
            }
            "/rpc/walletsolidity/getblockbylatestnum" => json!({
                "block": [{
                    "blockID": hex::encode([9; 32]),
                    "block_header": {"raw_data": {"number": 9, "timestamp": 1}},
                }]
            }),
            path => panic!("unexpected path: {path}"),
        }
    })
    .await;
    let solid = Client::builder(url).build().unwrap().solidity();
    assert_eq!(solid.get_asset_issue_by_id("1000001").await.unwrap().unwrap().name, "BTT");
    assert!(solid.list_exchanges().await.unwrap().is_empty());
    assert_eq!(
        solid.get_can_delegated_max_size(owner, ResourceCode::Bandwidth).await.unwrap(),
        Trx::from_sun(1).unwrap()
    );
    assert_eq!(solid.get_blocks_by_latest_num(1).await.unwrap()[0].number, 9);
    server.await.unwrap();
}
