use super::*;

stake_or_asset_builder!(
    vote_witness,
    "votewitnessaccount",
    VoteWitnessContract,
    tron_rpc_types::VoteWitnessContract {
        owner_address: owner(),
        votes: vec![tron_rpc_types::SrVote { vote_address: receiver(), vote_count: 7 }],
    },
    proto::VoteWitnessContract {
        owner_address: owner().as_bytes().to_vec(),
        support: false,
        votes: vec![proto::vote_witness_contract::Vote {
            vote_address: receiver().as_bytes().to_vec(),
            vote_count: 7
        }],
    },
    json!({"owner_address":owner().to_hex(),"support":false,"votes":[{"vote_address":receiver().to_hex(),"vote_count":7}]})
);

stake_or_asset_builder!(
    create_account,
    "createaccount",
    AccountCreateContract,
    tron_rpc_types::CreateAccountContract { owner_address: owner(), account_address: receiver() },
    proto::AccountCreateContract {
        owner_address: owner().as_bytes().to_vec(),
        account_address: receiver().as_bytes().to_vec(),
        r#type: 0,
    },
    json!({"owner_address":owner().to_hex(),"account_address":receiver().to_hex()})
);

stake_or_asset_builder!(
    update_account,
    "updateaccount",
    AccountUpdateContract,
    tron_rpc_types::UpdateAccountContract { owner_address: owner(), name: "alice".into() },
    proto::AccountUpdateContract {
        owner_address: owner().as_bytes().to_vec(),
        account_name: b"alice".to_vec(),
    },
    json!({"account_name":hex::encode(b"alice"),"owner_address":owner().to_hex()})
);

stake_or_asset_builder!(
    proposal_delete,
    "proposaldelete",
    ProposalDeleteContract,
    tron_rpc_types::ProposalDeleteContract { owner_address: owner(), proposal_id: 7 },
    proto::ProposalDeleteContract { owner_address: owner().as_bytes().to_vec(), proposal_id: 7 },
    json!({"owner_address":owner().to_hex(),"proposal_id":7})
);

stake_or_asset_builder!(
    create_witness,
    "createwitness",
    WitnessCreateContract,
    tron_rpc_types::CreateWitnessContract {
        owner_address: owner(),
        url: "https://sr.example".into()
    },
    proto::WitnessCreateContract {
        owner_address: owner().as_bytes().to_vec(),
        url: b"https://sr.example".to_vec(),
    },
    json!({"owner_address":owner().to_hex(),"url":hex::encode(b"https://sr.example")})
);

stake_or_asset_builder!(
    update_brokerage,
    "updateBrokerage",
    UpdateBrokerageContract,
    tron_rpc_types::UpdateBrokerageContract { owner_address: owner(), brokerage: 20 },
    proto::UpdateBrokerageContract { owner_address: owner().as_bytes().to_vec(), brokerage: 20 },
    json!({"owner_address":owner().to_hex(),"brokerage":20})
);

stake_or_asset_builder!(
    set_account_id,
    "setaccountid",
    SetAccountIdContract,
    tron_rpc_types::SetAccountIdContract { owner_address: owner(), account_id: "alice".into() },
    proto::SetAccountIdContract {
        owner_address: owner().as_bytes().to_vec(),
        account_id: b"alice".to_vec(),
    },
    json!({"account_id":hex::encode(b"alice"),"owner_address":owner().to_hex()})
);

fn permission(
    id: i32,
    name: &str,
    operations: tron_rpc_types::OperationSet,
) -> tron_rpc_types::Permission {
    tron_rpc_types::Permission {
        id,
        permission_name: name.into(),
        threshold: 1,
        keys: vec![tron_rpc_types::PermissionKey { address: owner(), weight: 1 }],
        operations,
    }
}

#[tokio::test]
async fn update_account_permission_keeps_the_active_bitmap_only() {
    let mut operations = tron_rpc_types::OperationSet::empty();
    operations.insert(tron_rpc_types::ContractKind::Transfer).unwrap();
    let params = tron_rpc_types::AccountPermissionUpdateContract {
        owner_address: owner(),
        owner: Some(permission(0, "owner", tron_rpc_types::OperationSet::empty())),
        witness: Some(permission(1, "witness", tron_rpc_types::OperationSet::empty())),
        actives: vec![permission(2, "active", operations)],
    };
    let wire = tron_rpc_types::codec::account_permission_update_to_proto(params.clone());
    let response = node_transaction("AccountPermissionUpdateContract", wire);
    let tx_id = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.target, "/rpc/wallet/accountpermissionupdate");
        assert_eq!(request.body["owner_address"], owner().to_hex());
        assert_eq!(request.body["owner"]["type"], "Owner");
        assert_eq!(request.body["witness"]["type"], "Witness");
        assert_eq!(request.body["actives"][0]["type"], "Active");
        assert!(request.body["owner"].get("operations").is_none());
        assert!(request.body["owner"].get("parent_id").is_none());
        assert!(request.body["witness"].get("operations").is_none());
        let bitmap = request.body["actives"][0]["operations"].as_str().unwrap();
        assert_eq!(bitmap.len(), 64);
        assert!(bitmap.starts_with("02"));
        response.clone()
    })
    .await;
    let tx = Client::builder(url)
        .build()
        .unwrap()
        .wallet()
        .update_account_permission(params)
        .await
        .unwrap();
    assert_eq!(tx.tx_id(), tx_id);
    assert_unsupported_preflight(&tx).await;
    server.await.unwrap();
}

stake_or_asset_builder!(
    proposal_approve,
    "proposalapprove",
    ProposalApproveContract,
    tron_rpc_types::ProposalApproveContract {
        owner_address: owner(),
        proposal_id: 9,
        is_add_approval: true,
    },
    proto::ProposalApproveContract {
        owner_address: owner().as_bytes().to_vec(),
        proposal_id: 9,
        is_add_approval: true,
    },
    json!({"owner_address": owner().to_hex(), "proposal_id": 9, "is_add_approval": true})
);

stake_or_asset_builder!(
    update_witness,
    "updatewitness",
    WitnessUpdateContract,
    tron_rpc_types::UpdateWitnessContract {
        owner_address: owner(),
        update_url: "https://sr.example".into(),
    },
    proto::WitnessUpdateContract {
        owner_address: owner().as_bytes().to_vec(),
        update_url: b"https://sr.example".to_vec(),
    },
    json!({
        "owner_address": owner().to_hex(),
        "update_url": hex::encode(b"https://sr.example")
    })
);

stake_or_asset_builder!(
    proposal_create,
    "proposalcreate",
    ProposalCreateContract,
    tron_rpc_types::ProposalCreateContract {
        owner_address: owner(),
        parameters: [(1, 2)].into_iter().collect(),
    },
    proto::ProposalCreateContract {
        owner_address: owner().as_bytes().to_vec(),
        parameters: [(1, 2)].into_iter().collect(),
    },
    json!({"owner_address":owner().to_hex(),"parameters":[{"key":1,"value":2}]})
);
