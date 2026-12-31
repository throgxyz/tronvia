use super::*;

#[tokio::test]
async fn estimates_constant_energy_explicitly_and_rejects_a_revert() {
    let mut calls = 0;
    let (url, server) = serve(2, move |request| {
        assert_eq!(request.target, "/rpc/wallet/triggerconstantcontract");
        calls += 1;
        if calls == 1 {
            json!({"result": {"result": true}, "energy_used": 100})
        } else {
            json!({
                "result": {"message": hex::encode("reverted")},
                "constant_result": ["deadbeef"], "energy_used": 42,
            })
        }
    })
    .await;
    let provider = Client::builder(url).build().unwrap().wallet();
    let trigger = TriggerSmartContract {
        owner_address: Address::from_evm_bytes([1; 20]),
        contract_address: Address::from_evm_bytes([2; 20]),
        call_value: Trx::ZERO,
        data: Bytes::new(),
        call_token_value: tron_primitives::Trc10Amount::ZERO,
        token_id: 0,
    };
    assert_eq!(provider.estimate_energy_via_constant_call(trigger.clone()).await.unwrap(), 100);
    let err = provider.estimate_energy_via_constant_call(trigger).await.unwrap_err();
    assert!(err.to_string().contains("reverted"));
    server.await.unwrap();
}

#[tokio::test]
async fn preflight_includes_creation_fee_and_ignores_free_bandwidth_for_activation() {
    let owner = Address::from_evm_bytes([1; 20]);
    let recipient = Address::from_evm_bytes([2; 20]);
    let (url, server) = serve(10, move |request| match request.target.as_str() {
        "/rpc/wallet/createtransaction" => node_transaction(
            "TransferContract",
            proto::TransferContract {
                owner_address: owner.as_bytes().to_vec(),
                to_address: recipient.as_bytes().to_vec(),
                amount: 100,
            },
        ),
        "/rpc/wallet/getaccount" => {
            assert_eq!(request.method, "POST");
            assert_eq!(request.body["visible"], false);
            if request.body["address"] == owner.to_hex() {
                json!({"address": owner.to_hex(), "balance": 500_000})
            } else {
                assert_eq!(request.body["address"], recipient.to_hex());
                json!({})
            }
        }
        "/rpc/wallet/getaccountresource" => {
            assert_eq!(request.body["address"], owner.to_hex());
            json!({"freeNetLimit": 10000, "NetLimit": 10})
        }
        "/rpc/wallet/getchainparameters" => {
            assert_eq!(request.method, "GET");
            json!({"chainParameter": [
                {"key": "getCreateNewAccountBandwidthRate", "value": 2},
                {"key": "getCreateNewAccountFeeInSystemContract", "value": 1_000_000},
                {"key": "getCreateAccountFee", "value": 100_000},
                {"key": "getMemoFee"},
                {"key":"getMultiSignFee","value":50000},
            ]})
        }
        "/rpc/wallet/getbandwidthprices" => {
            assert_eq!(request.method, "GET");
            json!({"prices": "0:1000"})
        }
        path => panic!("unexpected path: {path}"),
    })
    .await;

    let provider = Client::builder(url).build().unwrap().wallet();
    let request = tron_rpc_types::TransactionRequest::default()
        .with_contract(tron_rpc_types::ContractType::Transfer(TransferContract {
            owner_address: owner,
            to_address: recipient,
            amount: Trx::from_sun(100).unwrap(),
        }))
        .with_memo(Bytes::from_static(b"memo"));
    let raw = provider.build_transaction(&request).await.unwrap();
    let quote = provider.preflight(&raw, 1).await.unwrap();
    assert!(quote.activates_recipient);
    assert_eq!(quote.bandwidth_required, raw.estimate_bandwidth(1).unwrap() * 2);
    assert_eq!(quote.bandwidth_shortfall, quote.bandwidth_required - 10);
    assert_eq!(quote.activation_fee.as_sun(), 1_000_000);
    assert_eq!(quote.bandwidth_fee.as_sun(), 100_000);
    assert_eq!(quote.total_burn.as_sun(), 1_100_000);
    assert_eq!(quote.trx_balance_shortfall.as_sun(), 600_100);
    assert!(!quote.fee_limit_exceeded);
    let multi = provider.preflight(&raw, 3).await.unwrap();
    assert_eq!(quote.multi_sign_fee, Trx::ZERO);
    assert_eq!(multi.multi_sign_fee.as_sun(), 50000);
    assert_eq!(multi.total_burn.as_sun(), 1_150_000);
    assert_eq!(multi.trx_balance_shortfall.as_sun(), 650_100);
    let prices = provider.get_bandwidth_prices().await.unwrap();
    assert_eq!(prices.points[0].timestamp_ms, 0);
    assert_eq!(prices.points[0].price_sun, 1000);
    server.await.unwrap();
}

fn energy_call() -> TriggerSmartContract {
    TriggerSmartContract {
        owner_address: signer().address(),
        contract_address: Address::from_evm_bytes([2; 20]),
        call_value: Trx::ZERO,
        data: Bytes::new(),
        call_token_value: tron_primitives::Trc10Amount::ZERO,
        token_id: 0,
    }
}

#[tokio::test]
async fn regression_energy_presence() {
    let mut replies =
        [json!({}), json!({"energy_used":0}), json!({"energy_used":-1}), json!({})].into_iter();
    let (url, server) = serve(4, move |_| {
        let mut reply = replies.next().unwrap();
        reply["result"] = json!({"result":true});
        reply
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert!(matches!(
        wallet.estimate_energy_via_constant_call(energy_call()).await,
        Err(Error::Malformed(_))
    ));
    assert_eq!(wallet.estimate_energy_via_constant_call(energy_call()).await.unwrap(), 0);
    assert!(matches!(
        wallet.estimate_energy_via_constant_call(energy_call()).await,
        Err(Error::Malformed(_))
    ));
    assert!(wallet.trigger_constant_contract(energy_call()).await.is_ok());
    server.await.unwrap();
}

#[tokio::test]
async fn regression_estimation_errors() {
    for status in [401, 429, 500, 200] {
        let (url, server) =
            serve_responses(1, move |_| (status, json!({"result":{"result":true}}))).await;
        let wallet = Client::builder(url).build().unwrap().wallet().with_signer(signer());
        let request = tron_rpc_types::TransactionRequest::default()
            .with_contract(tron_rpc_types::ContractType::TriggerSmartContract(energy_call()));
        let err = wallet.build_transaction(request).await.unwrap_err();
        if status == 200 {
            assert!(matches!(err, Error::Malformed(_)));
        } else {
            assert_eq!(err.status_code().map(|s| s.as_u16()), Some(status));
        }
        server.await.unwrap();
    }
}

#[tokio::test]
async fn regression_fallback_context() {
    let (url, server) = serve_responses(2, move |req| match req.target.as_str() {
        "/rpc/wallet/estimateenergy" => (404, json!({})),
        "/rpc/wallet/triggerconstantcontract" => (503, json!({})),
        _ => panic!(),
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet().with_signer(signer());
    let request = tron_rpc_types::TransactionRequest::default()
        .with_contract(tron_rpc_types::ContractType::TriggerSmartContract(energy_call()));
    let message = wallet.build_transaction(request).await.unwrap_err().to_string();
    assert!(message.contains("404") && message.contains("503"));
    server.await.unwrap();
}

#[tokio::test]
async fn outer_success_does_not_override_failed_execution() {
    for (status, reason) in [
        (json!({"ret":"FAILED"}), "FAILED"),
        (json!({"contractRet":"REVERT"}), "REVERT"),
        (json!({"ret":"FAILED","contractRet":"OUT_OF_ENERGY"}), "OUT_OF_ENERGY"),
    ] {
        let (url,server)=serve(2,move |_| json!({"result":{"result":true,"code":"SUCCESS"},"transaction":{"ret":[status]},"constant_result":["deadbeef"],"energy_used":42})).await;
        let wallet = Client::builder(url).build().unwrap().wallet();
        let result = wallet.trigger_constant_contract(energy_call()).await.unwrap();
        assert_eq!(result.output.as_ref(), [0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(result.revert_reason.as_deref(), Some(reason));
        assert!(
            matches!(wallet.estimate_energy_via_constant_call(energy_call()).await,Err(Error::NodeError(msg)) if msg==reason)
        );
        server.await.unwrap();
    }
}

#[tokio::test]
async fn empty_revert_preserves_node_message_before_energy_validation() {
    let (url,server)=serve(2,|_|json!({"result":{"result":true,"message":hex::encode("REVERT opcode executed")},"transaction":{"ret":[{"ret":"FAILED"}]},"constant_result":[""]})).await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert!(
        matches!(wallet.trigger_constant_contract(energy_call()).await,Err(Error::NodeError(msg)) if msg=="REVERT opcode executed")
    );
    assert!(
        matches!(wallet.estimate_energy_via_constant_call(energy_call()).await,Err(Error::NodeError(msg)) if msg=="REVERT opcode executed")
    );
    server.await.unwrap();
}

#[tokio::test]
async fn fallback_builds_call_and_preflight_caps_deployer_share() {
    let call = energy_call();
    let owner = call.owner_address;
    let token = call.contract_address;
    let origin = Address::from_evm_bytes([3; 20]);
    let (url,server)=serve_responses(10,move |req| {
        let body=match req.target.as_str(){
            "/rpc/wallet/estimateenergy"=>return (404,json!({})),
            "/rpc/wallet/triggerconstantcontract"=>json!({"result":{"result":true},"transaction":{"ret":[{"ret":"SUCESS","contractRet":"SUCCESS"}]},"energy_used":100}),
            "/rpc/wallet/getchainparameters"=>json!({"chainParameter":[{"key":"getEnergyFee","value":10}]}),
            "/rpc/wallet/triggersmartcontract"=>{
                assert_eq!(req.body["fee_limit"],1200);
                json!({"result":{"result":true},"transaction":node_transaction_with_fee("TriggerSmartContract",proto::TriggerSmartContract{owner_address:owner.as_bytes().to_vec(),contract_address:token.as_bytes().to_vec(),..Default::default()},1200)})
            },
            "/rpc/wallet/getaccount"=>json!({"address":owner.to_hex(),"balance":100}),
            "/rpc/wallet/getaccountresource" if req.body["address"]==origin.to_hex()=>json!({"EnergyLimit":50,"EnergyUsed":20}),
            "/rpc/wallet/getaccountresource"=>json!({"NetLimit":10000,"EnergyLimit":20}),
            "/rpc/wallet/getcontract"=>json!({"contract_address":token.to_hex(),"origin_address":origin.to_hex(),"consume_user_resource_percent":40,"origin_energy_limit":45}),
            _=>panic!("unexpected path {}",req.target),
        };
        (200,body)
    }).await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let request = tron_rpc_types::TransactionRequest::default()
        .with_contract(tron_rpc_types::ContractType::TriggerSmartContract(call));
    let raw = wallet.with_signer(signer()).build_transaction(request).await.unwrap();
    let quote = wallet.preflight(&raw, 1).await.unwrap();
    assert_eq!(quote.deployer_energy_contribution, 30);
    assert_eq!(quote.caller_energy_required, 70);
    assert_eq!(quote.energy_shortfall, 50);
    assert_eq!(quote.total_burn.as_sun(), 500);
    assert_eq!(quote.trx_balance_shortfall.as_sun(), 400);
    server.await.unwrap();
}
