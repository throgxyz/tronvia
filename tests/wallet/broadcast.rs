use super::*;

async fn rejected_transfer(status: u16, reply: Value) -> (TxId, Error) {
    let signer = signer();
    let owner = signer.address();
    let recipient = Address::from_evm_bytes([2; 20]);
    let response = node_transaction(
        "TransferContract",
        proto::TransferContract {
            owner_address: owner.as_bytes().to_vec(),
            to_address: recipient.as_bytes().to_vec(),
            amount: 77,
        },
    );
    let tx_id = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
    let (url, server) = serve_responses(2, move |request| match request.target.as_str() {
        "/rpc/wallet/createtransaction" => (200, response.clone()),
        "/rpc/wallet/broadcasttransaction" => {
            assert_eq!(request.body["txID"], hex::encode(tx_id));
            (status, reply.clone())
        }
        path => panic!("unexpected path: {path}"),
    })
    .await;
    let wallet = Client::builder(url).read_retries(2).build().unwrap().wallet().with_signer(signer);
    let error = wallet
        .send_transaction(tron_rpc_types::TransactionRequest::default().with_contract(
            tron_rpc_types::ContractType::Transfer(TransferContract {
                owner_address: owner,
                to_address: recipient,
                amount: Trx::from_sun(77).unwrap(),
            }),
        ))
        .await
        .err()
        .unwrap();
    server.await.unwrap();
    (tx_id, error)
}

#[tokio::test]
async fn lost_broadcast_acknowledgement_preserves_the_transaction_id() {
    let (tx_id, error) = rejected_transfer(503, json!({})).await;
    assert!(matches!(error, Error::BroadcastUnconfirmed { .. }));
    assert_eq!(error.tx_id(), Some(tx_id));
}

#[tokio::test]
async fn duplicate_broadcasts_preserve_the_id_while_signature_errors_are_final() {
    // java-tron can report a duplicate from its recent-ID cache or its transaction store.
    for message in ["Transaction already exists.", "Dup transaction."] {
        let duplicate = json!({
            "result": false, "code": "DUP_TRANSACTION_ERROR", "message": hex::encode(message)
        });
        let (tx_id, error) = rejected_transfer(200, duplicate).await;
        assert!(matches!(error, Error::BroadcastUnconfirmed { .. }));
        assert_eq!(error.tx_id(), Some(tx_id));
    }
    let invalid = json!({
        "result": false, "code": "SIGERROR", "message": hex::encode("Invalid signature")
    });
    let (_, error) = rejected_transfer(200, invalid).await;
    assert_eq!(error.tx_id(), None);
    assert!(matches!(error, Error::NodeError(message) if message == "Invalid signature"));
}

#[tokio::test]
async fn signed_proposal_matches_the_transaction_rebuilt_from_broadcast_json() {
    // Encode protobuf map entries in the order java-tron reads them from the JSON array.
    #[derive(Clone, PartialEq, prost::Message)]
    struct OrderedProposal {
        #[prost(bytes = "vec", tag = "1")]
        owner_address: Vec<u8>,
        #[prost(message, repeated, tag = "2")]
        parameters: Vec<Parameter>,
    }

    #[derive(Clone, PartialEq, prost::Message)]
    struct Parameter {
        #[prost(int64, tag = "1")]
        key: i64,
        #[prost(int64, tag = "2")]
        value: i64,
    }

    fn from_json(body: &Value) -> OrderedProposal {
        OrderedProposal {
            owner_address: hex::decode(body["owner_address"].as_str().unwrap()).unwrap(),
            parameters: body["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| Parameter {
                    key: entry["key"].as_i64().unwrap(),
                    value: entry["value"].as_i64().unwrap(),
                })
                .collect(),
        }
    }

    let signer = signer();
    let owner = signer.address();
    let proposal = tron_rpc_types::ProposalCreateContract {
        owner_address: owner,
        parameters: [(12, 34), (1, 2)].into_iter().collect(),
    };
    let (url, server) = serve(2, move |request| {
        assert_eq!(request.method, "POST");
        if request.target == "/rpc/wallet/proposalcreate" {
            assert_eq!(
                request.body["parameters"],
                json!([{"key":1,"value":2},{"key":12,"value":34}])
            );
            let mut proposal = from_json(&request.body);
            // A node or external signer can supply a different map order.
            proposal.parameters.reverse();
            return node_transaction("ProposalCreateContract", proposal);
        }
        assert_eq!(request.target, "/rpc/wallet/broadcasttransaction");
        let json_raw = &request.body["raw_data"];
        let json_contract = &json_raw["contract"][0];
        assert_eq!(json_contract["type"], "ProposalCreateContract");
        let parameter = &json_contract["parameter"];
        let rebuilt = proto::transaction::Raw {
            ref_block_bytes: hex::decode(json_raw["ref_block_bytes"].as_str().unwrap()).unwrap(),
            ref_block_hash: hex::decode(json_raw["ref_block_hash"].as_str().unwrap()).unwrap(),
            expiration: json_raw["expiration"].as_i64().unwrap(),
            timestamp: json_raw["timestamp"].as_i64().unwrap(),
            contract: vec![proto::transaction::Contract {
                r#type: proto::transaction::contract::ContractType::ProposalCreateContract as i32,
                parameter: Some(prost_types::Any {
                    type_url: parameter["type_url"].as_str().unwrap().to_owned(),
                    value: from_json(&parameter["value"]).encode_to_vec(),
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rebuilt_id = id_for(&rebuilt);
        assert_eq!(request.body["raw_data_hex"], hex::encode(rebuilt.encode_to_vec()));
        let signature = hex::decode(request.body["signature"][0].as_str().unwrap()).unwrap();
        let signature = tron_primitives::RecoverableSignature::from_bytes(&signature).unwrap();
        assert_eq!(signature.recover_address_from_prehash(rebuilt_id).unwrap(), owner);
        json!({"result":true,"txid":hex::encode(rebuilt_id)})
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet().with_signer(signer);
    let request = tron_rpc_types::TransactionRequest::default()
        .with_contract(tron_rpc_types::ContractType::ProposalCreate(proposal));
    wallet.send_transaction(request).await.unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn json_broadcast_and_permission_queries_preserve_the_signed_envelope() {
    let response = node_transaction(
        "TransferContract",
        proto::TransferContract {
            owner_address: owner().as_bytes().to_vec(),
            to_address: receiver().as_bytes().to_vec(),
            amount: 7,
        },
    );
    let raw = RawTransaction::decode(
        proto::Transaction {
            raw_data: Some(
                proto::transaction::Raw::decode(
                    hex::decode(response["raw_data_hex"].as_str().unwrap()).unwrap().as_slice(),
                )
                .unwrap(),
            ),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let mut signature = [1; 65];
    signature[64] = 0;
    let signed = tron_rpc_types::SignedTransaction::new(
        raw,
        vec![tron_primitives::RecoverableSignature::from_bytes(&signature).unwrap()],
    )
    .unwrap();
    let id = signed.tx_id();
    let (url, server) = serve(4, move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.body["txID"], hex::encode(id));
        assert_eq!(request.body["raw_data_hex"], response["raw_data_hex"]);
        assert_eq!(request.body["signature"][0], hex::encode(signature));
        match request.target.as_str() {
            "/rpc/wallet/broadcasttransaction" => json!({"result":true,"txid":hex::encode(id)}),
            "/rpc/wallet/getapprovedlist" => json!({"approved_list":[owner().to_hex()]}),
            "/rpc/wallet/getsignweight" => json!({"approved_list":[owner().to_hex()],
                "current_weight":3,"permission":{"threshold":4}}),
            other => panic!("unexpected request {other}"),
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert_eq!(wallet.broadcast(&signed).await.unwrap(), id);
    assert_eq!(wallet.broadcast_pending(&signed).await.unwrap().tx_id(), id);
    assert_eq!(wallet.get_approved_list(&signed).await.unwrap(), [owner()]);
    let weight = wallet.get_sign_weight(&signed).await.unwrap();
    assert_eq!(weight.approved_list, [owner()]);
    assert_eq!(weight.current_weight, 3);
    assert_eq!(weight.required_weight, 4);
    server.await.unwrap();
}
