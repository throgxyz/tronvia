use super::*;

#[tokio::test]
async fn reads_account_stake_votes_permissions_and_token_balances_over_http() {
    let owner = Address::from_evm_bytes([1; 20]);
    let witness = Address::from_evm_bytes([2; 20]);
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.target, "/rpc/wallet/getaccount");
        assert_eq!(request.body["address"], owner.to_hex());
        json!({
            "address": owner.to_hex(),
            "balance": 1000,
            "account_name": "74657374",
            "frozenV2": [{"type": "ENERGY", "amount": 100}],
            "unfrozenV2": [{"unfreeze_amount": 10, "unfreeze_expire_time": 500}],
            "votes": [{"vote_address": witness.to_hex(), "vote_count": 2}],
            "owner_permission": {"threshold": 1, "keys": [{"address": owner.to_hex(), "weight": 1}]},
            "assetV2": [{"key": "1000016", "value": 250}],
        })
    })
    .await;
    let provider = Client::builder(url).build().unwrap().wallet();
    let account = provider.get_account(owner).await.unwrap();
    assert!(account.is_activated());
    assert_eq!(account.balance().as_sun(), 1000);
    assert_eq!(account.name, "test");
    assert_eq!(account.frozen_v2[0].amount.as_sun(), 100);
    assert_eq!(account.unfrozen_v2[0].expire_time_ms, 500);
    assert_eq!(account.votes[0].vote_address, witness);
    assert_eq!(account.permissions.by_id(0).unwrap().keys[0].address, owner);
    assert_eq!(account.trc10_balances["1000016"], 250);
    server.await.unwrap();
}

#[tokio::test]
async fn distinguishes_absent_accounts_from_payloads_without_identity() {
    let address = Address::from_evm_bytes([1; 20]);
    let mut responses =
        [json!({}), json!({"address": "", "balance": 42}), json!({"address": address.to_hex()})]
            .into_iter();
    let (url, server) = serve(3, move |request| {
        assert_eq!(request.target, "/rpc/wallet/getaccount");
        responses.next().unwrap()
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();

    let absent = wallet.get_account(address).await.unwrap();
    assert_eq!(absent.active_balance(), None);
    assert!(!absent.is_activated());
    assert!(matches!(wallet.get_account(address).await, Err(Error::Malformed(_))));
    let active = wallet.get_account(address).await.unwrap();
    assert_eq!(active.active_balance(), Some(Trx::ZERO));
    assert!(active.is_activated());
    server.await.unwrap();
}

#[tokio::test]
async fn reads_account_net_witnesses_rewards_and_chain_counters() {
    let account = Address::from_evm_bytes([1; 20]);
    let witness = Address::from_evm_bytes([2; 20]);
    let (url, server) = serve(11, move |request| {
        let path = request.target.split('?').next().unwrap();
        match path {
            "/rpc/wallet/validateaddress" => {
                assert_eq!(request.method, "POST");
                assert_eq!(request.body["address"], "not-an-address");
                json!({"result": false, "message": "Length error"})
            }
            "/rpc/wallet/getaccountnet" => {
                assert_eq!(request.body["address"], account.to_hex());
                assert_eq!(request.body["visible"], false);
                json!({"freeNetLimit": "600", "NetUsed": 5, "TotalNetWeight": 9})
            }
            "/rpc/wallet/getnodeinfo" => {
                assert_eq!(request.method, "GET");
                json!({"block": "Num:3", "solidityBlock": "Num:2", "currentConnectCount": 4})
            }
            "/rpc/wallet/totaltransaction" => json!({"num": "42"}),
            "/rpc/wallet/getnextmaintenancetime" => json!({"num": 99}),
            "/rpc/wallet/getburntrx" => json!({"burnTrxAmount": 1_000_000}),
            "/rpc/wallet/getReward" => {
                assert_eq!(request.body["address"], account.to_hex());
                json!({"reward": "2500000"})
            }
            "/rpc/wallet/getBrokerage" => json!({"brokerage": 20}),
            "/rpc/wallet/getpendingsize" => json!({"pendingSize": 7}),
            "/rpc/wallet/getmemofee" => json!({"prices": "0:1,100:2"}),
            "/rpc/wallet/listwitnesses" => json!({
                "witnesses": [{
                    "address": hex::encode(witness.as_bytes()),
                    "voteCount": 8,
                    "url": "https://witness.example",
                    "totalProduced": 3,
                    "totalMissed": 1,
                    "isJobs": true,
                }]
            }),
            path => panic!("unexpected path: {path}"),
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let validity = wallet.validate_address("not-an-address").await.unwrap();
    assert!(!validity.valid);
    assert_eq!(validity.message, "Length error");

    let net = wallet.get_account_net(account).await.unwrap();
    assert_eq!(net.free_net_limit, 600);
    assert_eq!(net.net_used, 5);
    assert_eq!(net.total_net_weight, 9);
    assert_eq!(net.energy_used, 0);

    let info = wallet.get_node_info().await.unwrap();
    assert_eq!(info.block, "Num:3");
    assert_eq!(info.solidity_block, "Num:2");
    assert_eq!(info.peer_num, 4);
    assert_eq!(wallet.total_transaction().await.unwrap(), 42);
    assert_eq!(wallet.next_maintenance_time().await.unwrap(), 99);
    assert_eq!(wallet.burn_trx().await.unwrap(), Trx::from_sun(1_000_000).unwrap());
    assert_eq!(wallet.reward(account).await.unwrap(), Trx::from_sun(2_500_000).unwrap());
    assert_eq!(wallet.brokerage(account).await.unwrap(), 20);
    assert_eq!(wallet.pending_size().await.unwrap(), 7);
    let memo = wallet.memo_fee().await.unwrap();
    assert_eq!(memo.points[0].timestamp_ms, 0);
    assert_eq!(memo.points[0].price_sun, 1);
    assert_eq!(memo.points[1].timestamp_ms, 100);
    assert_eq!(memo.points[1].price_sun, 2);
    let witnesses = wallet.list_witnesses().await.unwrap();
    assert_eq!(witnesses.len(), 1);
    assert_eq!(witnesses[0].address, witness);
    assert!(witnesses[0].is_active);
    assert_eq!(witnesses[0].vote_count, 8);
    server.await.unwrap();
}
