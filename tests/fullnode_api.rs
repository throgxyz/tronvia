mod support;

use prost::Message as _;
use serde_json::{Value, json};
use support::{serve, serve_responses};
use tron_primitives::{Address, B256, RecoverableSignature};
use tron_rpc_types::{RawTransaction, SignedTransaction, proto};
use tronvia::{Client, Error};

fn block(id: B256, number: i64) -> Value {
    json!({
        "blockID": hex::encode(id),
        "block_header": {"raw_data": {"number": number, "timestamp": 1234}},
    })
}

#[tokio::test]
async fn genesis_can_carry_a_witness_message() {
    let id = B256::from([4; 32]);
    let mut requested_height = 0;
    let (url, server) = serve(2, move |request| {
        assert_eq!(request.target, "/rpc/wallet/getblock");
        assert_eq!(
            request.body,
            json!({"id_or_num": requested_height.to_string(), "detail": false})
        );
        let mut response = block(id, requested_height);
        response["block_header"]["raw_data"]["witness_address"] =
            json!(hex::encode("java-tron genesis witness message"));
        requested_height += 1;
        response
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let genesis = wallet.get_block_by_number(0).await.unwrap().unwrap();
    assert_eq!(genesis.hash, id);
    assert_eq!(genesis.witness, None);
    assert!(matches!(wallet.get_block_by_number(1).await, Err(Error::Malformed(_))));
    server.await.unwrap();
}

#[tokio::test]
async fn looks_up_block_ids_and_checks_the_legacy_response() {
    let id = B256::from([1; 32]);
    let mut calls = 0;
    let (url, server) = serve_responses(4, move |request| {
        calls += 1;
        match (calls, request.target.as_str()) {
            (1, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"id_or_num": hex::encode(id), "detail": false}));
                (501, json!({}))
            }
            (2, "/rpc/wallet/getblockbyid") => {
                assert_eq!(request.body, json!({"value": hex::encode(id), "visible": false}));
                (200, block(id, 7))
            }
            (3, "/rpc/walletsolidity/getblock") => (200, block(B256::ZERO, 7)),
            (4, "/rpc/walletsolidity/getblock") => (200, json!({})),
            _ => panic!("unexpected request: {}", request.target),
        }
    })
    .await;
    let client = Client::builder(url).build().unwrap();
    assert_eq!(client.wallet().get_block_by_id(id).await.unwrap().unwrap().hash, id);
    assert!(matches!(client.solidity().get_block_by_id(id).await, Err(Error::Malformed(_))));
    assert!(client.solidity().get_block_by_id(id).await.unwrap().is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn reads_block_ranges_and_numeric_or_string_counts() {
    let mut calls = 0;
    let (url, server) = serve(4, move |request| {
        calls += 1;
        match (calls, request.target.as_str()) {
            (1, "/rpc/wallet/getblockbylimitnext") => {
                assert_eq!(request.body, json!({"startNum": 7, "endNum": 9, "visible": false}));
                json!({"block": [block(B256::ZERO, 7), block(B256::from([1; 32]), 8)]})
            }
            (2, "/rpc/walletsolidity/getblockbylimitnext") => {
                json!({"block": [block(B256::ZERO, 9)]})
            }
            (3, "/rpc/wallet/gettransactioncountbyblocknum") => {
                assert_eq!(request.body, json!({"num": 7}));
                json!({"count": 12})
            }
            (4, "/rpc/walletsolidity/gettransactioncountbyblocknum") => json!({"count": "13"}),
            _ => panic!("unexpected request: {}", request.target),
        }
    })
    .await;
    let client = Client::builder(url).build().unwrap();
    let wallet = client.wallet();
    assert!(wallet.get_blocks_by_range(7, 7).await.unwrap().is_empty());
    assert!(matches!(wallet.get_blocks_by_range(7, 108).await, Err(Error::InvalidInput(_))));
    let blocks = wallet.get_blocks_by_range(7, 9).await.unwrap();
    assert_eq!(blocks.iter().map(|block| block.number).collect::<Vec<_>>(), [7, 8]);
    assert!(matches!(client.solidity().get_blocks_by_range(7, 9).await, Err(Error::Malformed(_))));
    assert_eq!(wallet.get_transaction_count_by_block_num(7).await.unwrap(), 12);
    assert_eq!(client.solidity().get_transaction_count_by_block_num(7).await.unwrap(), 13);
    server.await.unwrap();
}

#[tokio::test]
async fn reads_contract_metadata_and_checks_the_returned_address() {
    let address = Address::from_evm_bytes([1; 20]);
    let origin = Address::from_evm_bytes([2; 20]);
    let mut calls = 0;
    let (url, server) = serve(5, move |request| {
        calls += 1;
        assert_eq!(request.body, json!({"value": address.to_hex(), "visible": false}));
        let contract = json!({
            "contract_address": address.to_hex(),
            "origin_address": origin.to_hex(),
            "name": "Token",
            "bytecode": "6001",
            "consume_user_resource_percent": 42,
            "origin_energy_limit": 100,
            "abi": {"entrys": [{
                "name": "balanceOf",
                "type": "Function",
                "stateMutability": "View",
                "constant": true,
                "inputs": [{"name": "owner", "type": "address"}],
                "outputs": [{"type": "uint256"}],
            }]},
        });
        match (calls, request.target.as_str()) {
            (1, "/rpc/wallet/getcontract") => contract,
            (2, "/rpc/wallet/getcontractinfo") => {
                json!({"smart_contract": contract, "runtimecode": "6002"})
            }
            (3, "/rpc/wallet/getcontract") => json!({}),
            (4, "/rpc/wallet/getcontractinfo") => json!({
                "smart_contract": {"contract_address": origin.to_hex()},
            }),
            (5, "/rpc/wallet/getcontractinfo") => json!({}),
            _ => panic!("unexpected request: {}", request.target),
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let info = wallet.get_contract(address).await.unwrap().unwrap();
    assert_eq!(info.address, Some(address));
    assert_eq!(info.origin_address, Some(origin));
    assert_eq!(info.abi.functions().next().unwrap().name, "balanceOf");
    assert_eq!(info.bytecode.as_ref(), [0x60, 1]);
    assert!(info.runtime_bytecode.is_none());
    let full = wallet.get_contract_info(address).await.unwrap().unwrap();
    assert_eq!(full.runtime_bytecode.unwrap().as_ref(), [0x60, 2]);
    assert!(wallet.get_contract(address).await.unwrap().is_none());
    assert!(matches!(wallet.get_contract_info(address).await, Err(Error::Malformed(_))));
    assert!(wallet.get_contract_info(address).await.unwrap().is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn broadcasts_the_exact_signed_envelope_and_keeps_id_on_uncertain_response() {
    let envelope = proto::Transaction {
        raw_data: Some(proto::transaction::Raw {
            contract: vec![proto::transaction::Contract {
                r#type: proto::transaction::contract::ContractType::FreezeBalanceV2Contract as i32,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let raw = RawTransaction::decode(envelope.encode_to_vec()).unwrap();
    let mut signature = [1; 65];
    signature[64] = 0;
    let signature = RecoverableSignature::from_bytes(&signature).unwrap();
    let signed = SignedTransaction::new(raw, vec![signature]).unwrap();
    let id = signed.tx_id();
    let expected = hex::encode(signed.encode().unwrap());

    let mut calls = 0;
    let (url, server) = serve(2, move |request| {
        calls += 1;
        assert_eq!(request.target, "/rpc/wallet/broadcasthex");
        assert_eq!(request.body, json!({"transaction": expected}));
        let echoed = if calls == 1 { id } else { tron_primitives::TxId::ZERO };
        json!({"result": true, "txid": hex::encode(echoed)})
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert_eq!(wallet.broadcast_hex(&signed).await.unwrap(), id);
    let error = wallet.broadcast_hex(&signed).await.unwrap_err();
    assert!(matches!(error, Error::BroadcastUnconfirmed { .. }));
    assert_eq!(error.tx_id(), Some(id));
    server.await.unwrap();
}
