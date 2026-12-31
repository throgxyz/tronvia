use super::*;

#[tokio::test]
async fn builds_a_stake_v2_freeze() {
    let owner = Address::from_evm_bytes([1; 20]);
    let requested = proto::FreezeBalanceV2Contract {
        owner_address: owner.as_bytes().to_vec(),
        frozen_balance: 1_000_000,
        resource: ResourceCode::Energy.as_i32(),
    };
    let (url, server) = serve(1, {
        let requested = requested.clone();
        move |request| {
            assert!(request.target.ends_with("/freezebalancev2"));
            assert_eq!(request.body["owner_address"], owner.to_hex());
            assert_eq!(request.body["frozen_balance"], 1_000_000);
            assert_eq!(request.body["resource"], "ENERGY");
            node_transaction("FreezeBalanceV2Contract", requested.clone())
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let tx = wallet
        .freeze_balance_v2(FreezeBalanceV2Contract {
            owner_address: owner,
            frozen_balance: Trx::from_sun(1_000_000).unwrap(),
            resource: ResourceCode::Energy,
        })
        .await
        .unwrap();
    let raw = proto::transaction::Raw::decode(tx.raw_data_bytes().unwrap()).unwrap();
    let parameter = raw.contract[0].parameter.as_ref().unwrap();
    let decoded = proto::FreezeBalanceV2Contract::decode(parameter.value.as_slice()).unwrap();
    assert_eq!(decoded, requested);
    let details = tx.details().unwrap();
    let Some(tron_rpc_types::ContractType::FreezeBalanceV2(stake)) =
        details.contracts[0].decode_operation().unwrap()
    else {
        panic!("missing typed Stake 2.0 freeze");
    };
    assert_eq!(stake.owner_address, owner);
    assert_eq!(stake.frozen_balance.as_sun(), requested.frozen_balance);
    assert_eq!(stake.resource, ResourceCode::Energy);
    server.await.unwrap();
}

stake_or_asset_builder!(
    unfreeze_balance_v2,
    "unfreezebalancev2",
    UnfreezeBalanceV2Contract,
    tron_rpc_types::UnfreezeBalanceV2Contract {
        owner_address: owner(),
        unfreeze_balance: Trx::from_sun(250).unwrap(),
        resource: ResourceCode::Energy,
    },
    proto::UnfreezeBalanceV2Contract {
        owner_address: owner().as_bytes().to_vec(),
        unfreeze_balance: 250,
        resource: 1
    },
    json!({"owner_address":owner().to_hex(),"unfreeze_balance":250,"resource":"ENERGY"})
);

stake_or_asset_builder!(
    delegate_resource,
    "delegateresource",
    DelegateResourceContract,
    tron_rpc_types::DelegateResourceContract {
        owner_address: owner(),
        receiver_address: receiver(),
        balance: Trx::from_sun(250).unwrap(),
        resource: ResourceCode::Energy,
        lock_period: Some(14),
    },
    proto::DelegateResourceContract {
        owner_address: owner().as_bytes().to_vec(),
        receiver_address: receiver().as_bytes().to_vec(),
        balance: 250,
        resource: 1,
        lock: true,
        lock_period: 14,
    },
    json!({"owner_address":owner().to_hex(),"receiver_address":receiver().to_hex(),"resource":"ENERGY",
        "balance":250,"lock":true,"lock_period":14})
);

stake_or_asset_builder!(
    undelegate_resource,
    "undelegateresource",
    UnDelegateResourceContract,
    tron_rpc_types::UnDelegateResourceContract {
        owner_address: owner(),
        receiver_address: receiver(),
        balance: Trx::from_sun(250).unwrap(),
        resource: ResourceCode::Bandwidth,
    },
    proto::UnDelegateResourceContract {
        owner_address: owner().as_bytes().to_vec(),
        receiver_address: receiver().as_bytes().to_vec(),
        balance: 250,
        resource: 0,
    },
    json!({"owner_address":owner().to_hex(),"receiver_address":receiver().to_hex(),"resource":"BANDWIDTH","balance":250})
);

stake_or_asset_builder!(
    withdraw_expire_unfreeze,
    "withdrawexpireunfreeze",
    WithdrawExpireUnfreezeContract,
    tron_rpc_types::WithdrawExpireUnfreezeContract { owner_address: owner() },
    proto::WithdrawExpireUnfreezeContract { owner_address: owner().as_bytes().to_vec() },
    json!({"owner_address":owner().to_hex()})
);

stake_or_asset_builder!(
    cancel_all_unfreeze_v2,
    "cancelallunfreezev2",
    CancelAllUnfreezeV2Contract,
    tron_rpc_types::CancelAllUnfreezeV2Contract { owner_address: owner() },
    proto::CancelAllUnfreezeV2Contract { owner_address: owner().as_bytes().to_vec() },
    json!({"owner_address":owner().to_hex()})
);

stake_or_asset_builder!(
    withdraw_balance,
    "withdrawbalance",
    WithdrawBalanceContract,
    tron_rpc_types::WithdrawBalanceContract { owner_address: owner() },
    proto::WithdrawBalanceContract { owner_address: owner().as_bytes().to_vec() },
    json!({"owner_address":owner().to_hex()})
);

stake_or_asset_builder!(
    freeze_balance_v1,
    "freezebalance",
    FreezeBalanceContract,
    tron_rpc_types::FreezeBalanceV1Contract {
        owner_address: owner(),
        frozen_balance: Trx::from_sun(250).unwrap(),
        frozen_duration: 3,
        resource: ResourceCode::Energy,
        receiver_address: Some(receiver()),
    },
    proto::FreezeBalanceContract {
        owner_address: owner().as_bytes().to_vec(),
        frozen_balance: 250,
        frozen_duration: 3,
        resource: 1,
        receiver_address: receiver().as_bytes().to_vec(),
    },
    json!({"owner_address":owner().to_hex(),"frozen_balance":250,"frozen_duration":3,"resource":"ENERGY","receiver_address":receiver().to_hex()})
);

stake_or_asset_builder!(
    unfreeze_balance_v1,
    "unfreezebalance",
    UnfreezeBalanceContract,
    tron_rpc_types::UnfreezeBalanceV1Contract {
        owner_address: owner(),
        resource: ResourceCode::Bandwidth,
        receiver_address: None,
    },
    proto::UnfreezeBalanceContract {
        owner_address: owner().as_bytes().to_vec(),
        resource: 0,
        receiver_address: Vec::new(),
    },
    json!({"owner_address":owner().to_hex(),"resource":"BANDWIDTH"})
);
