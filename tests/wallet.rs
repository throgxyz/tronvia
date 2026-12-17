mod support;

use prost::Message as _;
use serde_json::{Value, json};
#[cfg(feature = "contracts")]
use support::Request;
use support::{serve, serve_responses};
use tron_primitives::{Address, B256, Bytes, ResourceCode, Trx, TxId};
#[cfg(feature = "contracts")]
use tron_primitives::{RecoverableSignature, U256};
use tron_rpc_types::{
    FreezeBalanceV2Contract, ProposalState, RawTransaction, TransferContract, TriggerSmartContract,
    proto,
};
use tron_signer::{LocalSigner, TronSignerSync};
use tronvia::{Client, Error};

fn node_transaction(kind: &str, contract: impl prost::Message) -> Value {
    node_transaction_with_fee(kind, contract, 0)
}

fn node_transaction_with_fee(kind: &str, contract: impl prost::Message, fee_limit: i64) -> Value {
    let contract_type = proto::transaction::contract::ContractType::from_str_name(kind).unwrap();
    let raw_data = proto::transaction::Raw {
        ref_block_bytes: vec![0x12, 0x34],
        ref_block_hash: vec![0x56; 8],
        timestamp: 1_000,
        expiration: 2_000,
        fee_limit,
        contract: vec![proto::transaction::Contract {
            r#type: contract_type as i32,
            parameter: Some(prost_types::Any {
                type_url: format!("type.googleapis.com/protocol.{kind}"),
                value: contract.encode_to_vec(),
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    json!({
        "txID": hex::encode(id_for(&raw_data)),
        "raw_data_hex": hex::encode(raw_data.encode_to_vec()),
    })
}

fn id_for(raw: &proto::transaction::Raw) -> TxId {
    RawTransaction::decode(
        proto::Transaction { raw_data: Some(raw.clone()), ..Default::default() }.encode_to_vec(),
    )
    .unwrap()
    .tx_id()
}

fn signer() -> LocalSigner {
    LocalSigner::from_hex(&"01".repeat(32)).unwrap()
}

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
async fn fetches_header_only_blocks_and_block_receipts_with_legacy_header_fallback() {
    let mut calls = 0;
    let tx_id = TxId::from([42; 32]);
    let (url, server) = serve_responses(6, move |request| {
        assert_eq!(request.method, "POST");
        calls += 1;
        match (calls, request.target.as_str()) {
            (1, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"detail": false}));
            }
            (2, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"id_or_num": "10", "detail": false}));
            }
            (3, "/rpc/wallet/getblock") => {
                assert_eq!(request.body, json!({"id_or_num": "10", "detail": false}));
                return (404, json!({}));
            }
            (4, "/rpc/wallet/getblockbynum") => {
                assert_eq!(request.body, json!({"num": 10}));
            }
            (5 | 6, "/rpc/wallet/gettransactioninfobyblocknum") => {
                assert_eq!(request.body, json!({"num": 10, "visible": false}));
                return (200, json!([{
                    "id": hex::encode(tx_id),
                    "blockNumber": if calls == 5 { 10 } else { 11 },
                    "receipt": {"result": "SUCCESS"},
                    "log": [{"address": "0202020202020202020202020202020202020202", "data": "abcd"}],
                }]));
            }
            _ => panic!("unexpected request: {}", request.target),
        }
        (200, json!({
            "blockID": hex::encode([8; 32]),
            "block_header": {"raw_data": {"number": 10, "timestamp": 1234}},
        }))
    }).await;

    let provider = Client::builder(url).build().unwrap().wallet();
    let latest = provider.get_now_block().await.unwrap();
    assert_eq!(latest.number, 10);
    assert_eq!(provider.get_block_by_number(10).await.unwrap(), Some(latest.clone()));
    assert_eq!(provider.get_block_by_number(10).await.unwrap(), Some(latest));
    let receipts = provider.get_transaction_infos_by_block(10).await.unwrap();
    assert_eq!(receipts[0].tx_id, tx_id);
    assert!(receipts[0].is_success());
    assert_eq!(receipts[0].logs.len(), 1);
    let mismatch = provider.get_transaction_infos_by_block(10).await.unwrap_err();
    assert!(mismatch.to_string().contains("different block"));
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

#[tokio::test]
async fn lost_broadcast_acknowledgement_preserves_the_transaction_id() {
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
            (503, json!({}))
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
    assert!(matches!(error, Error::BroadcastUnconfirmed { .. }));
    assert_eq!(error.tx_id(), Some(tx_id));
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

// Each transaction builder must preserve the exact contract bytes returned by the node.
macro_rules! stake_or_asset_builder {
    ($method:ident, $route:literal, $kind:ident, $params:expr, $wire:expr, $body:expr) => {
        #[tokio::test]
        async fn $method() {
            let wire = $wire;
            let response = node_transaction(stringify!($kind), wire);
            let tx_id = response["txID"].as_str().unwrap().parse::<TxId>().unwrap();
            let body = $body;
            let (url, server) = serve(1, move |request| {
                assert_eq!(request.method, "POST");
                assert_eq!(request.target, concat!("/rpc/wallet/", $route));
                assert_eq!(request.body, body);
                response.clone()
            })
            .await;
            let wallet = Client::builder(url).build().unwrap().wallet();
            assert_eq!(wallet.$method($params).await.unwrap().tx_id(), tx_id);
            server.await.unwrap();
        }
    };
}

fn owner() -> Address {
    Address::from_evm_bytes([3; 20])
}
fn receiver() -> Address {
    Address::from_evm_bytes([4; 20])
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
    unfreeze_asset,
    "unfreezeasset",
    UnfreezeAssetContract,
    tron_rpc_types::UnfreezeAssetContract { owner_address: owner() },
    proto::UnfreezeAssetContract { owner_address: owner().as_bytes().to_vec() },
    json!({"owner_address":owner().to_hex()})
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
    server.await.unwrap();
}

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
            return node_transaction("ProposalCreateContract", from_json(&request.body));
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
    let (url, server) = serve(3, move |request| {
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
    assert_eq!(wallet.get_approved_list(&signed).await.unwrap(), [owner()]);
    let weight = wallet.get_sign_weight(&signed).await.unwrap();
    assert_eq!(weight.approved_list, [owner()]);
    assert_eq!(weight.current_weight, 3);
    assert_eq!(weight.required_weight, 4);
    server.await.unwrap();
}

#[tokio::test]
async fn pending_receipts_poll_fullnode_and_solidity_with_configured_deadlines() {
    use std::time::Duration;

    let id = TxId::from([7; 32]);
    let mut attempts = 0;
    let (url, server) = serve(3, move |request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.body, json!({"value":hex::encode(id)}));
        attempts += 1;
        match attempts {
            1 | 2 => assert_eq!(request.target, "/rpc/wallet/gettransactioninfobyid"),
            3 => assert_eq!(request.target, "/rpc/walletsolidity/gettransactioninfobyid"),
            _ => unreachable!(),
        }
        if attempts == 1 {
            json!({})
        } else {
            json!({"id":hex::encode(id),"blockNumber":42,"receipt":{"result":"SUCCESS"}})
        }
    })
    .await;
    let client = Client::builder(url).build().unwrap();
    let signing_wallet = client.wallet().with_signer(signer());
    let pending = || {
        tronvia::PendingTransaction::new(signing_wallet.wallet().clone(), id)
            .with_poll_interval(Duration::from_millis(1))
            .with_timeout(Duration::from_secs(3))
    };
    assert_eq!(pending().tx_id(), id);
    assert_eq!(
        pending().get_receipt().await.unwrap().confirmation(),
        tron_rpc_types::ReceiptConfirmation::Included
    );
    assert_eq!(
        pending().get_solidified_receipt(&client.solidity()).await.unwrap().confirmation(),
        tron_rpc_types::ReceiptConfirmation::Solidified
    );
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

#[tokio::test]
async fn pending_timeout_keeps_the_id_and_last_transient_failure() {
    use std::time::Duration;

    let id = TxId::from([7; 32]);
    let (url, server) = serve_responses(1, move |request| {
        assert_eq!(request.target, "/rpc/wallet/gettransactioninfobyid");
        assert_eq!(request.body, json!({"value":hex::encode(id)}));
        (503, json!({}))
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let error = tronvia::PendingTransaction::new(wallet, id)
        .with_poll_interval(Duration::from_secs(2))
        .with_timeout(Duration::from_millis(250))
        .get_receipt()
        .await
        .unwrap_err();
    assert_eq!(error.tx_id(), Some(id));
    assert!(matches!(error, Error::ConfirmationTimeout { last_error: Some(source), .. }
        if source.status_code() == Some(reqwest::StatusCode::SERVICE_UNAVAILABLE)));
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
async fn regression_receipt_fields() {
    let id = TxId::from([7; 32]);
    let mut replies = [
        json!({"contract_address":"ab"}),
        json!({"log":[{"address":"ab".repeat(20),"topics":["00"]}]}),
        json!({"log":[{"address":"ab".repeat(20),"topics":["00".repeat(32)]}]}),
    ]
    .into_iter();
    let (url, server) = serve(3, move |_| {
        let mut reply = replies.next().unwrap();
        reply["id"] = json!(hex::encode(id));
        reply
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    for _ in 0..2 {
        assert!(matches!(wallet.get_transaction_info(id).await, Err(Error::Malformed(_))));
    }
    assert!(wallet.get_transaction_info(id).await.unwrap().is_some());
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
