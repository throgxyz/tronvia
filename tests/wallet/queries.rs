use super::*;

#[tokio::test]
async fn reads_assets_exchanges_markets_and_stake_quotas() {
    let owner = Address::from_evm_bytes([3; 20]);
    let (url, server) = serve(16, move |request| {
        let path = request.target.split('?').next().unwrap();
        match path {
            "/rpc/wallet/getassetissuebyid" => {
                assert_eq!(request.body["value"], "1000001");
                asset(owner)
            }
            "/rpc/wallet/getassetissuebyname" => {
                assert_eq!(request.body["value"], hex::encode(b"BTT"));
                assert_eq!(request.body["visible"], false);
                json!({})
            }
            "/rpc/wallet/getassetissuelistbyname" => {
                assert_eq!(request.body["value"], hex::encode(b"BTT"));
                json!({"assetIssue": [asset(owner)]})
            }
            "/rpc/wallet/getassetissuebyaccount" => {
                assert_eq!(request.body["address"], owner.to_hex());
                assert_eq!(request.body["visible"], false);
                json!({"assetIssue": [asset(owner)]})
            }
            "/rpc/wallet/getassetissuelist" => {
                assert_eq!(request.method, "GET");
                json!({"assetIssue": [asset(owner)]})
            }
            "/rpc/wallet/getpaginatedassetissuelist" => {
                assert_eq!(request.body["offset"], 1);
                assert_eq!(request.body["limit"], 2);
                json!({"assetIssue": [asset(owner)]})
            }
            "/rpc/wallet/listexchanges" => {
                assert_eq!(request.method, "GET");
                json!({"exchanges": [exchange(owner)]})
            }
            "/rpc/wallet/getexchangebyid" => match request.body["id"].as_i64() {
                Some(99) => json!({}),
                Some(7) => exchange(owner),
                other => panic!("unexpected exchange id: {other:?}"),
            },
            "/rpc/wallet/getpaginatedexchangelist" => {
                assert_eq!(request.body["offset"], 0);
                assert_eq!(request.body["limit"], 10);
                json!({"exchanges": [exchange(owner)]})
            }
            "/rpc/wallet/getmarketpairlist" => {
                assert_eq!(request.method, "GET");
                json!({
                    "orderPair": [{
                        "sell_token_id": hex::encode(b"_"),
                        "buy_token_id": hex::encode(b"1000001"),
                    }]
                })
            }
            "/rpc/wallet/getmarketpricebypair" => {
                assert_eq!(request.body["sell_token_id"], hex::encode(b"_"));
                assert_eq!(request.body["buy_token_id"], hex::encode(b"1000001"));
                assert_eq!(request.body["visible"], false);
                json!({"prices": [{"sell_token_quantity": "10", "buy_token_quantity": 4}]})
            }
            "/rpc/wallet/getavailableunfreezecount" => {
                assert_eq!(request.body["owner_address"], owner.to_hex());
                json!({"count": 30})
            }
            "/rpc/wallet/getcandelegatedmaxsize" => {
                assert_eq!(request.body["type"], 1);
                json!({"max_size": 2_000_000})
            }
            "/rpc/wallet/getcanwithdrawunfreezeamount" => {
                assert_eq!(request.body["timestamp"], 123);
                json!({"amount": "500000"})
            }
            "/rpc/wallet/getblockbylatestnum" => {
                assert_eq!(request.body["num"], 2);
                json!({
                    "block": [
                        block(9),
                        block(10),
                    ]
                })
            }
            path => panic!("unexpected path: {path}"),
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let asset = wallet.get_asset_issue_by_id("1000001").await.unwrap().unwrap();
    assert_eq!(asset.id, "1000001");
    assert_eq!(asset.name, "BTT");
    assert_eq!(asset.abbr, "B");
    assert_eq!(asset.decimals, 6);
    assert_eq!(asset.owner, owner);
    assert_eq!(asset.total_supply, 1_000);
    assert_eq!(asset.url, "https://btt.example");
    assert!(wallet.get_asset_issue_by_name("BTT").await.unwrap().is_none());
    assert_eq!(wallet.get_asset_issue_list_by_name("BTT").await.unwrap().len(), 1);
    assert_eq!(wallet.get_asset_issue_by_account(owner).await.unwrap()[0].id, "1000001");
    assert_eq!(wallet.get_asset_issue_list().await.unwrap().len(), 1);
    assert_eq!(wallet.get_paginated_asset_issue_list(1, 2).await.unwrap().len(), 1);

    let exchange = wallet.get_exchange_by_id(7).await.unwrap().unwrap();
    assert_eq!(exchange.exchange_id, 7);
    assert_eq!(exchange.creator_address, owner);
    assert_eq!(exchange.create_time, 50);
    assert_eq!(exchange.first_token_id, "_");
    assert_eq!(exchange.first_token_balance, 3);
    assert_eq!(exchange.second_token_id, "1000001");
    assert_eq!(exchange.second_token_balance, 9);
    assert!(wallet.get_exchange_by_id(99).await.unwrap().is_none());
    assert_eq!(wallet.list_exchanges().await.unwrap().len(), 1);
    assert_eq!(wallet.get_paginated_exchange_list(0, 10).await.unwrap().len(), 1);

    let pairs = wallet.get_market_pair_list().await.unwrap();
    assert_eq!(pairs[0].sell_token_id, "_");
    assert_eq!(pairs[0].buy_token_id, "1000001");
    let prices = wallet.get_market_price_by_pair("_", "1000001").await.unwrap();
    assert_eq!(prices[0].sell_token_quantity, 10);
    assert_eq!(prices[0].buy_token_quantity, 4);
    assert_eq!(wallet.get_available_unfreeze_count(owner).await.unwrap(), 30);
    assert_eq!(
        wallet.get_can_delegated_max_size(owner, ResourceCode::Energy).await.unwrap(),
        Trx::from_sun(2_000_000).unwrap()
    );
    assert_eq!(
        wallet.get_can_withdraw_unfreeze_amount(owner, 123).await.unwrap(),
        Trx::from_sun(500_000).unwrap()
    );
    let blocks = wallet.get_blocks_by_latest_num(2).await.unwrap();
    assert_eq!(blocks.iter().map(|block| block.number).collect::<Vec<_>>(), vec![9, 10]);
    server.await.unwrap();

    let error =
        wallet.get_can_delegated_max_size(owner, ResourceCode::TronPower).await.unwrap_err();
    assert!(matches!(error, Error::InvalidInput(_)));
    assert!(wallet.get_paginated_exchange_list(-1, 1).await.is_err());
    assert!(wallet.get_blocks_by_latest_num(0).await.is_err());
    assert!(wallet.get_blocks_by_latest_num(100).await.is_err());
}

#[tokio::test]
async fn reads_proposals_orders_delegation_peers_and_shielded_bytes() {
    let owner = Address::from_evm_bytes([4; 20]);
    let peer = Address::from_evm_bytes([5; 20]);
    let order_id = B256::from([9; 32]);
    let pending = "ab".repeat(32);
    let pending_id = pending.clone();
    let (url, server) = serve(9, move |request| {
        let path = request.target.split('?').next().unwrap();
        match path {
            "/rpc/wallet/listproposals" => {
                assert_eq!(request.method, "GET");
                json!({"proposals": [{
                    "proposal_id": 3,
                    "proposer_address": hex::encode(owner.as_bytes()),
                    "parameters": [{"key": 0, "value": 1}],
                    "expiration_time": 9,
                    "create_time": 8,
                    "approvals": [hex::encode(peer.as_bytes())],
                    "state": "APPROVED",
                }]})
            }
            "/rpc/wallet/getproposalbyid" => {
                assert_eq!(request.body["id"], 99);
                json!({})
            }
            "/rpc/wallet/getmarketorderbyid" => {
                assert_eq!(request.body["value"], hex::encode(order_id));
                json!({
                    "order_id": hex::encode(order_id),
                    "owner_address": hex::encode(owner.as_bytes()),
                    "create_time": 4,
                    "sell_token_id": hex::encode(b"_"),
                    "buy_token_id": hex::encode(b"1000001"),
                    "sell_token_quantity": 10,
                    "buy_token_quantity": 2,
                    "sell_token_quantity_remain": 6,
                    "sell_token_quantity_return": 0,
                    "state": "ACTIVE",
                })
            }
            "/rpc/wallet/getdelegatedresource" => {
                assert_eq!(request.body["fromAddress"], owner.to_hex());
                assert_eq!(request.body["toAddress"], peer.to_hex());
                json!({"delegatedResource": [{
                    "from": hex::encode(owner.as_bytes()),
                    "to": hex::encode(peer.as_bytes()),
                    "frozen_balance_for_bandwidth": 1,
                    "frozen_balance_for_energy": 2,
                    "expire_time_for_bandwidth": 0,
                    "expire_time_for_energy": 3,
                }]})
            }
            "/rpc/wallet/listnodes" => json!({"nodes": [{
                "address": {"host": hex::encode(b"127.0.0.1"), "port": 18888},
            }]}),
            "/rpc/net/listnodes" => json!({"nodes": [{
                "address": {"host": hex::encode(b"10.0.0.2"), "port": 18888},
            }]}),
            "/rpc/wallet/gettransactionlistfrompending" => json!({"txId": [pending_id]}),
            "/rpc/wallet/getaccountbyid" => {
                assert_eq!(request.body["account_id"], hex::encode(b"abc"));
                json!({"address": hex::encode(owner.as_bytes()), "balance": 5})
            }
            "/rpc/wallet/getrcm" => json!({"value": "aa"}),
            path => panic!("unexpected path: {path}"),
        }
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let proposals = wallet.list_proposals().await.unwrap();
    assert_eq!(proposals[0].proposal_id, 3);
    assert_eq!(proposals[0].state, ProposalState::Approved);
    assert_eq!(proposals[0].approvals, vec![peer]);
    assert!(wallet.get_proposal_by_id(99).await.unwrap().is_none());
    let order = wallet.get_market_order_by_id(order_id).await.unwrap().unwrap();
    assert_eq!(order.owner_address, owner);
    assert_eq!(order.sell_token_id, "_");
    assert_eq!(order.buy_token_id, "1000001");
    assert_eq!(order.sell_token_quantity, 10);
    let delegated = wallet.get_delegated_resource(owner, peer).await.unwrap();
    assert_eq!(delegated[0].bandwidth_amount, Trx::from_sun(1).unwrap());
    assert_eq!(delegated[0].energy_amount, Trx::from_sun(2).unwrap());
    assert_eq!(delegated[0].energy_expire_time_ms, 3);
    assert_eq!(wallet.list_nodes().await.unwrap()[0].host, "127.0.0.1");
    assert_eq!(wallet.list_network_nodes().await.unwrap()[0].host, "10.0.0.2");
    let ids = wallet.get_pending_transaction_ids().await.unwrap();
    assert_eq!(ids[0], pending.parse::<TxId>().unwrap());
    let account = wallet.get_account_by_id("abc").await.unwrap().unwrap();
    assert_eq!(account.address, owner);
    assert_eq!(account.balance(), Trx::from_sun(5).unwrap());
    assert_eq!(wallet.get_rcm().await.unwrap().as_ref(), &[0xaa]);
    server.await.unwrap();
}

fn asset(owner: Address) -> Value {
    json!({
        "id": "1000001",
        "name": hex::encode(b"BTT"),
        "abbr": hex::encode(b"B"),
        "precision": 6,
        "owner_address": hex::encode(owner.as_bytes()),
        "total_supply": "1000",
        "url": hex::encode(b"https://btt.example"),
    })
}

fn exchange(owner: Address) -> Value {
    json!({
        "exchange_id": 7,
        "creator_address": hex::encode(owner.as_bytes()),
        "create_time": "50",
        "first_token_id": hex::encode(b"_"),
        "first_token_balance": 3,
        "second_token_id": hex::encode(b"1000001"),
        "second_token_balance": 9,
    })
}

fn block(number: i64) -> Value {
    json!({
        "blockID": hex::encode([number as u8; 32]),
        "block_header": {"raw_data": {"number": number, "timestamp": 1234}},
    })
}
