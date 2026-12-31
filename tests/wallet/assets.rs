use super::*;

stake_or_asset_builder!(
    transfer_asset,
    "transferasset",
    TransferAssetContract,
    tron_rpc_types::TransferAssetContract {
        owner_address: owner(),
        to_address: receiver(),
        token_id: "1000001".into(),
        amount: 250
    },
    proto::TransferAssetContract {
        owner_address: owner().as_bytes().to_vec(),
        to_address: receiver().as_bytes().to_vec(),
        asset_name: b"1000001".to_vec(),
        amount: 250,
    },
    json!({"owner_address":owner().to_hex(),"to_address":receiver().to_hex(),"asset_name":"31303030303031","amount":250})
);

stake_or_asset_builder!(
    unfreeze_asset,
    "unfreezeasset",
    UnfreezeAssetContract,
    tron_rpc_types::UnfreezeAssetContract { owner_address: owner() },
    proto::UnfreezeAssetContract { owner_address: owner().as_bytes().to_vec() },
    json!({"owner_address":owner().to_hex()})
);

stake_or_asset_builder!(
    market_cancel_order,
    "marketcancelorder",
    MarketCancelOrderContract,
    tron_rpc_types::MarketCancelOrderContract {
        owner_address: owner(),
        order_id: B256::from([9; 32])
    },
    proto::MarketCancelOrderContract {
        owner_address: owner().as_bytes().to_vec(),
        order_id: vec![9; 32],
    },
    json!({"owner_address":owner().to_hex(),"order_id":hex::encode([9u8; 32])})
);

stake_or_asset_builder!(
    create_asset_issue,
    "createassetissue",
    AssetIssueContract,
    tron_rpc_types::AssetIssueContract {
        owner_address: owner(),
        name: "MyToken".into(),
        abbr: "MTK".into(),
        description: "desc".into(),
        url: "https://token.example".into(),
        total_supply: 1_000,
        precision: 6,
        trx_num: 1,
        num: 10,
        start_time: 1_000,
        end_time: 2_000,
        free_asset_net_limit: 100,
        public_free_asset_net_limit: 1_000,
        frozen_supply: vec![tron_rpc_types::FrozenSupply { frozen_amount: 40, frozen_days: 3 }],
    },
    tron_rpc_types::codec::asset_issue_to_proto(tron_rpc_types::AssetIssueContract {
        owner_address: owner(),
        name: "MyToken".into(),
        abbr: "MTK".into(),
        description: "desc".into(),
        url: "https://token.example".into(),
        total_supply: 1_000,
        precision: 6,
        trx_num: 1,
        num: 10,
        start_time: 1_000,
        end_time: 2_000,
        free_asset_net_limit: 100,
        public_free_asset_net_limit: 1_000,
        frozen_supply: vec![tron_rpc_types::FrozenSupply { frozen_amount: 40, frozen_days: 3 }],
    }),
    json!({
        "owner_address": owner().to_hex(),
        "name": hex::encode(b"MyToken"),
        "abbr": hex::encode(b"MTK"),
        "total_supply": 1_000,
        "frozen_supply": [{"frozen_amount": 40, "frozen_days": 3}],
        "trx_num": 1,
        "precision": 6,
        "num": 10,
        "start_time": 1_000,
        "end_time": 2_000,
        "description": hex::encode(b"desc"),
        "url": hex::encode(b"https://token.example"),
        "free_asset_net_limit": 100,
        "public_free_asset_net_limit": 1_000
    })
);

stake_or_asset_builder!(
    participate_asset_issue,
    "participateassetissue",
    ParticipateAssetIssueContract,
    tron_rpc_types::ParticipateAssetIssueContract {
        owner_address: owner(),
        to_address: receiver(),
        token_id: "1000001".into(),
        amount: Trx::from_sun(25).unwrap(),
    },
    proto::ParticipateAssetIssueContract {
        owner_address: owner().as_bytes().to_vec(),
        to_address: receiver().as_bytes().to_vec(),
        asset_name: b"1000001".to_vec(),
        amount: 25,
    },
    json!({
        "owner_address": owner().to_hex(),
        "to_address": receiver().to_hex(),
        "asset_name": hex::encode(b"1000001"),
        "amount": 25
    })
);

stake_or_asset_builder!(
    update_asset,
    "updateasset",
    UpdateAssetContract,
    tron_rpc_types::UpdateAssetContract {
        owner_address: owner(),
        description: "desc".into(),
        url: "https://token.example".into(),
        new_limit: 50,
        new_public_limit: 500,
    },
    proto::UpdateAssetContract {
        owner_address: owner().as_bytes().to_vec(),
        description: b"desc".to_vec(),
        url: b"https://token.example".to_vec(),
        new_limit: 50,
        new_public_limit: 500,
    },
    json!({
        "owner_address": owner().to_hex(),
        "description": hex::encode(b"desc"),
        "url": hex::encode(b"https://token.example"),
        "new_limit": 50,
        "new_public_limit": 500
    })
);

stake_or_asset_builder!(
    exchange_create,
    "exchangecreate",
    ExchangeCreateContract,
    tron_rpc_types::ExchangeCreateContract {
        owner_address: owner(),
        first_token_id: "_".into(),
        first_token_balance: 1_000,
        second_token_id: "1000001".into(),
        second_token_balance: 50,
    },
    proto::ExchangeCreateContract {
        owner_address: owner().as_bytes().to_vec(),
        first_token_id: b"_".to_vec(),
        first_token_balance: 1_000,
        second_token_id: b"1000001".to_vec(),
        second_token_balance: 50,
    },
    json!({
        "owner_address": owner().to_hex(),
        "first_token_id": hex::encode(b"_"),
        "first_token_balance": 1_000,
        "second_token_id": hex::encode(b"1000001"),
        "second_token_balance": 50
    })
);

stake_or_asset_builder!(
    exchange_inject,
    "exchangeinject",
    ExchangeInjectContract,
    tron_rpc_types::ExchangeInjectContract {
        owner_address: owner(),
        exchange_id: 3,
        token_id: "_".into(),
        quant: 10,
    },
    proto::ExchangeInjectContract {
        owner_address: owner().as_bytes().to_vec(),
        exchange_id: 3,
        token_id: b"_".to_vec(),
        quant: 10,
    },
    json!({
        "owner_address": owner().to_hex(),
        "exchange_id": 3,
        "token_id": hex::encode(b"_"),
        "quant": 10
    })
);

stake_or_asset_builder!(
    exchange_withdraw,
    "exchangewithdraw",
    ExchangeWithdrawContract,
    tron_rpc_types::ExchangeWithdrawContract {
        owner_address: owner(),
        exchange_id: 3,
        token_id: "1000001".into(),
        quant: 4,
    },
    proto::ExchangeWithdrawContract {
        owner_address: owner().as_bytes().to_vec(),
        exchange_id: 3,
        token_id: b"1000001".to_vec(),
        quant: 4,
    },
    json!({
        "owner_address": owner().to_hex(),
        "exchange_id": 3,
        "token_id": hex::encode(b"1000001"),
        "quant": 4
    })
);

stake_or_asset_builder!(
    exchange_transaction,
    "exchangetransaction",
    ExchangeTransactionContract,
    tron_rpc_types::ExchangeTransactionContract {
        owner_address: owner(),
        exchange_id: 3,
        token_id: "_".into(),
        quant: 8,
        expected: 2,
    },
    proto::ExchangeTransactionContract {
        owner_address: owner().as_bytes().to_vec(),
        exchange_id: 3,
        token_id: b"_".to_vec(),
        quant: 8,
        expected: 2,
    },
    json!({
        "owner_address": owner().to_hex(),
        "exchange_id": 3,
        "token_id": hex::encode(b"_"),
        "quant": 8,
        "expected": 2
    })
);

stake_or_asset_builder!(
    market_sell_asset,
    "marketsellasset",
    MarketSellAssetContract,
    tron_rpc_types::MarketSellAssetContract {
        owner_address: owner(),
        sell_token_id: "_".into(),
        sell_token_quantity: 12,
        buy_token_id: "1000001".into(),
        buy_token_quantity: 3,
    },
    proto::MarketSellAssetContract {
        owner_address: owner().as_bytes().to_vec(),
        sell_token_id: b"_".to_vec(),
        sell_token_quantity: 12,
        buy_token_id: b"1000001".to_vec(),
        buy_token_quantity: 3,
    },
    json!({
        "owner_address": owner().to_hex(),
        "sell_token_id": hex::encode(b"_"),
        "sell_token_quantity": 12,
        "buy_token_id": hex::encode(b"1000001"),
        "buy_token_quantity": 3
    })
);
