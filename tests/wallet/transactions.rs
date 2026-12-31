use super::*;

#[tokio::test]
async fn historical_transaction_preserves_execution_result_without_charging_bandwidth_for_it() {
    let signer = signer();
    let unsigned = node_transaction(
        "TransferContract",
        proto::TransferContract {
            owner_address: signer.address().as_bytes().to_vec(),
            to_address: Address::from_evm_bytes([2; 20]).as_bytes().to_vec(),
            amount: 50,
        },
    );
    let id: TxId = unsigned["txID"].as_str().unwrap().parse().unwrap();
    let signature = signer.sign_hash_sync(&id).unwrap();
    let expected_bandwidth = tron_rpc_types::estimate_bandwidth_from_raw_data_hex(
        unsigned["raw_data_hex"].as_str().unwrap(),
        1,
    )
    .unwrap();

    let (url, server) = serve(2, move |request| {
        let mut response = unsigned.clone();
        response["ret"] = json!([{
            "ret": "FAILED", "contractRet": "OUT_OF_ENERGY", "fee": 3,
            "orderId": "0102",
            "orderDetails": [{"makerOrderId": "03", "fillSellQuantity": 7}],
            "cancel_unfreezeV2_amount": [{"key": "ENERGY", "value": 12}],
        }]);
        if request.target.ends_with("/gettransactionbyid") {
            assert_eq!(request.body["value"], hex::encode(id));
            response["signature"] = json!([hex::encode(signature.to_bytes())]);
        } else {
            assert!(request.target.ends_with("/createtransaction"));
        }
        response
    })
    .await;

    let provider = Client::builder(url).build().unwrap().wallet();
    let historical = provider.get_transaction_by_id(id).await.unwrap().unwrap();
    assert_eq!(historical.tx_id(), id);
    assert_eq!(historical.signatures(), vec![signature]);
    assert_eq!(historical.estimate_bandwidth(), expected_bandwidth);
    let encoded = historical.encode().unwrap();
    let proto = proto::Transaction::decode(encoded.as_ref()).unwrap();
    let ret = &proto.ret[0];
    assert_eq!(ret.ret, proto::transaction::result::Code::Failed as i32);
    assert_eq!(ret.contract_ret, proto::transaction::result::ContractResult::OutOfEnergy as i32);
    assert_eq!(ret.fee, 3);
    assert_eq!(ret.order_id, [1, 2]);
    assert_eq!(ret.order_details[0].maker_order_id, [3]);
    assert_eq!(ret.order_details[0].fill_sell_quantity, 7);
    assert_eq!(ret.cancel_unfreeze_v2_amount["ENERGY"], 12);

    let err = tron_rpc_types::SignedTransaction::try_from(historical).unwrap_err();
    assert!(err.to_string().contains("executed transaction"));

    let error = provider
        .transfer_trx(TransferContract {
            owner_address: signer.address(),
            to_address: Address::from_evm_bytes([2; 20]),
            amount: Trx::from_sun(50).unwrap(),
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("already has execution results"));
    server.await.unwrap();
}

#[tokio::test]
async fn rejects_a_node_built_transfer_that_changes_the_recipient() {
    let owner = Address::from_evm_bytes([1; 20]);
    let to_address = Address::from_evm_bytes([2; 20]);
    let (url, server) = serve(1, move |_| {
        node_transaction(
            "TransferContract",
            proto::TransferContract {
                owner_address: owner.as_bytes().to_vec(),
                to_address: Address::from_evm_bytes([3; 20]).as_bytes().to_vec(),
                amount: 100,
            },
        )
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let error = wallet
        .transfer_trx(TransferContract {
            owner_address: owner,
            to_address,
            amount: Trx::from_sun(100).unwrap(),
        })
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Malformed(message) if message.contains("different contract")));
    server.await.unwrap();
}

#[tokio::test]
async fn signing_wallet_builds_unsigned_transactions_and_reports_its_signer() {
    let signer = signer();
    let sender = signer.address();
    let response = node_transaction(
        "TransferContract",
        proto::TransferContract {
            owner_address: sender.as_bytes().to_vec(),
            to_address: receiver().as_bytes().to_vec(),
            amount: 7,
        },
    );
    let id = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
    let (url, server) = serve(1 + usize::from(cfg!(feature = "contracts")), move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.target, "/rpc/wallet/createtransaction");
        assert_eq!(request.body["owner_address"], sender.to_hex());
        assert_eq!(request.body["to_address"], receiver().to_hex());
        assert_eq!(request.body["amount"], 7);
        response.clone()
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet().with_signer(signer);
    let request = tron_rpc_types::TransactionRequest::default().with_contract(
        tron_rpc_types::ContractType::Transfer(TransferContract {
            owner_address: sender,
            to_address: receiver(),
            amount: Trx::from_sun(7).unwrap(),
        }),
    );
    assert_eq!(wallet.signer_address(), sender);
    assert_eq!(wallet.build_transaction(request.clone()).await.unwrap().tx_id(), id);
    #[cfg(feature = "contracts")]
    {
        use tron_contract::ContractWriteProvider;
        assert_eq!(ContractWriteProvider::signer_address(&wallet), Some(sender));
        assert_eq!(
            ContractWriteProvider::build_transaction(&wallet, request).await.unwrap().tx_id(),
            id
        );
    }
    server.await.unwrap();
}
