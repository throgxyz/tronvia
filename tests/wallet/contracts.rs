use super::*;

#[cfg(feature = "contracts")]
fn check_broadcast(request: &Request, owner: Address) -> proto::transaction::Raw {
    let body = &request.body;
    let raw = proto::transaction::Raw::decode(
        hex::decode(body["raw_data_hex"].as_str().unwrap()).unwrap().as_slice(),
    )
    .unwrap();
    let tx_id = id_for(&raw);
    assert_eq!(body["txID"], hex::encode(tx_id));
    assert_eq!(body["signature"].as_array().unwrap().len(), 1);
    let signature = RecoverableSignature::from_bytes(
        &hex::decode(body["signature"][0].as_str().unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(signature.recover_address_from_prehash(tx_id).unwrap(), owner);
    assert_eq!(body["raw_data"]["contract"][0]["Permission_id"], raw.contract[0].permission_id);
    assert_eq!(body["raw_data"]["ref_block_bytes"], hex::encode(&raw.ref_block_bytes));
    assert_eq!(body["raw_data"]["ref_block_hash"], hex::encode(&raw.ref_block_hash));
    assert_eq!(body["raw_data"]["data"], hex::encode(&raw.data));
    assert_eq!(body["raw_data"]["timestamp"], raw.timestamp);
    assert_eq!(body["raw_data"]["expiration"], raw.expiration);
    assert_eq!(body["raw_data"]["fee_limit"], raw.fee_limit);
    raw
}

#[cfg(feature = "contracts")]
#[tokio::test]
async fn shared_contract_api_signs_and_reads_a_solidified_receipt() {
    use tron_contract::Trc20Ext as _;

    let signer = signer();
    let owner = signer.address();
    let token = Address::from_evm_bytes([2; 20]);
    let recipient = Address::from_evm_bytes([3; 20]);
    let mut id = None;
    let (url, server) = serve(6, move |request| match request.target.as_str() {
        "/rpc/wallet/estimateenergy" => json!({"result": {"result": true}, "energy_required": 100}),
        "/rpc/wallet/getchainparameters" => {
            assert_eq!(request.method, "GET");
            json!({"chainParameter": [{"key": "getEnergyFee", "value": 10}]})
        }
        "/rpc/wallet/triggersmartcontract" => {
            let calldata = hex::decode(request.body["data"].as_str().unwrap()).unwrap();
            assert_eq!(&calldata[..4], &hex::decode("a9059cbb").unwrap());
            assert_eq!(&calldata[16..36], recipient.as_evm_bytes());
            assert_eq!(request.body["fee_limit"], 1200);
            json!({"result": {"result": true}, "transaction": node_transaction_with_fee(
                "TriggerSmartContract",
                proto::TriggerSmartContract {
                    owner_address: owner.as_bytes().to_vec(),
                    contract_address: token.as_bytes().to_vec(),
                    data: calldata.into(),
                    ..Default::default()
                }, 1200
            )})
        }
        "/rpc/wallet/broadcasttransaction" => {
            let raw = check_broadcast(&request, owner);
            assert_eq!(raw.fee_limit, 1200);
            assert_eq!(raw.contract[0].permission_id, 2);
            id = Some(id_for(&raw));
            json!({"result": true, "txid": hex::encode(id.unwrap())})
        }
        "/rpc/walletsolidity/gettransactioninfobyid" => {
            assert_eq!(request.body["value"], hex::encode(id.unwrap()));
            json!({"id": hex::encode(id.unwrap()), "blockNumber": 55,
                "receipt": {"result": "SUCCESS", "energy_usage_total": 100}})
        }
        "/rpc/walletsolidity/triggerconstantcontract" => {
            assert_eq!(request.body["contract_address"], token.to_hex());
            json!({"result": {"result": true}, "constant_result": [format!("{:064x}", 27)]})
        }
        path => panic!("unexpected path: {path}"),
    })
    .await;

    let client = Client::builder(url).build().unwrap();
    let wallet = client.wallet().with_signer(signer);
    let pending = wallet
        .trc20(token)
        .transfer_call(recipient, U256::from(15))
        .permission_id(2)
        .send()
        .await
        .unwrap();
    let tx_id = pending.tx_id();
    let solidity = client.solidity();
    let receipt = pending.get_solidified_receipt(&solidity).await.unwrap();
    assert_eq!(receipt.tx_id, tx_id);
    assert_eq!(receipt.confirmation(), tron_rpc_types::ReceiptConfirmation::Solidified);
    assert!(receipt.is_success());
    assert_eq!(solidity.trc20(token).balance_of(recipient).await.unwrap(), U256::from(27));
    server.await.unwrap();
}

stake_or_asset_builder!(
    clear_contract_abi,
    "clearabi",
    ClearABIContract,
    tron_rpc_types::ClearContractAbiContract {
        owner_address: owner(),
        contract_address: receiver(),
    },
    proto::ClearAbiContract {
        owner_address: owner().as_bytes().to_vec(),
        contract_address: receiver().as_bytes().to_vec(),
    },
    json!({
        "owner_address": owner().to_hex(),
        "contract_address": receiver().to_hex()
    })
);

stake_or_asset_builder!(
    update_setting,
    "updatesetting",
    UpdateSettingContract,
    tron_rpc_types::UpdateSettingContract {
        owner_address: owner(),
        contract_address: receiver(),
        consume_user_resource_percent: 30,
    },
    proto::UpdateSettingContract {
        owner_address: owner().as_bytes().to_vec(),
        contract_address: receiver().as_bytes().to_vec(),
        consume_user_resource_percent: 30,
    },
    json!({
        "owner_address": owner().to_hex(),
        "contract_address": receiver().to_hex(),
        "consume_user_resource_percent": 30
    })
);

stake_or_asset_builder!(
    update_energy_limit,
    "updateenergylimit",
    UpdateEnergyLimitContract,
    tron_rpc_types::UpdateEnergyLimitContract {
        owner_address: owner(),
        contract_address: receiver(),
        origin_energy_limit: 20_000,
    },
    proto::UpdateEnergyLimitContract {
        owner_address: owner().as_bytes().to_vec(),
        contract_address: receiver().as_bytes().to_vec(),
        origin_energy_limit: 20_000,
    },
    json!({
        "owner_address": owner().to_hex(),
        "contract_address": receiver().to_hex(),
        "origin_energy_limit": 20_000
    })
);

#[tokio::test]
async fn deploys_a_contract_with_the_servlet_abi_string_and_fee_limit() {
    let params = tron_rpc_types::CreateSmartContract {
        owner_address: owner(),
        bytecode: Bytes::from_static(&[0x60, 0x80]),
        abi: Default::default(),
        call_value: Trx::ZERO,
        consume_user_resource_percent: 100,
        origin_energy_limit: 10_000,
        name: "Counter".into(),
    };
    let fee = Trx::from_sun(1_000_000).unwrap();
    let wire = tron_rpc_types::codec::create_smart_contract_to_proto(params.clone());
    let response = node_transaction_with_fee("CreateSmartContract", wire, fee.as_sun());
    let tx_id = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.target, "/rpc/wallet/deploycontract");
        assert_eq!(request.body["owner_address"], owner().to_hex());
        assert_eq!(request.body["bytecode"], "6080");
        assert_eq!(request.body["abi"], "[]");
        assert_eq!(request.body["name"], "Counter");
        assert_eq!(request.body["consume_user_resource_percent"], 100);
        assert_eq!(request.body["origin_energy_limit"], 10_000);
        assert_eq!(request.body["fee_limit"], 1_000_000);
        response.clone()
    })
    .await;
    let tx =
        Client::builder(url).build().unwrap().wallet().deploy_contract(params, fee).await.unwrap();
    assert_eq!(tx.tx_id(), tx_id);
    assert_unsupported_preflight(&tx).await;
    let raw = proto::transaction::Raw::decode(tx.raw_data_bytes().unwrap()).unwrap();
    assert_eq!(raw.fee_limit, 1_000_000);
    server.await.unwrap();
}

#[tokio::test]
async fn trigger_smart_contract_preserves_fee_and_token_units() {
    let response = node_transaction_with_fee(
        "TriggerSmartContract",
        proto::TriggerSmartContract {
            owner_address: owner().as_bytes().to_vec(),
            contract_address: receiver().as_bytes().to_vec(),
            data: vec![0x12, 0x34].into(),
            call_value: 5,
            call_token_value: 7,
            token_id: 1000001,
        },
        99,
    );
    let expected = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.target, "/rpc/wallet/triggersmartcontract");
        assert_eq!(
            request.body,
            json!({"owner_address":owner().to_hex(),"contract_address":receiver().to_hex(),
            "data":"1234","call_value":5,"call_token_value":7,"token_id":1000001,"fee_limit":99})
        );
        json!({"result":{"result":true},"transaction":response})
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let params = TriggerSmartContract {
        owner_address: owner(),
        contract_address: receiver(),
        data: Bytes::from_static(&[0x12, 0x34]),
        call_value: Trx::from_sun(5).unwrap(),
        call_token_value: tron_primitives::Trc10Amount::from_raw(7).unwrap(),
        token_id: 1000001,
    };
    assert_eq!(
        wallet.trigger_smart_contract(params, Trx::from_sun(99).unwrap()).await.unwrap().tx_id(),
        expected
    );
    server.await.unwrap();
}
