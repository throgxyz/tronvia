mod support;

use prost::Message as _;
use serde_json::{Value, json};
use support::{Request, serve};
use tron_primitives::{Address, Trx};
use tron_rpc_types::{RawTransaction, proto, proto::transaction::contract::ContractType};
use tronvia::{Client, Error, ResourcePreflight, Result};

fn owner() -> Address {
    Address::from_evm_bytes([1; 20])
}

fn receiver() -> Address {
    Address::from_evm_bytes([2; 20])
}

fn transaction(kind: ContractType, parameter: impl prost::Message) -> RawTransaction {
    let raw = proto::transaction::Raw {
        ref_block_bytes: vec![1; 2],
        ref_block_hash: vec![2; 8],
        timestamp: 1_700_000_000_000,
        expiration: 1_700_000_060_000,
        contract: vec![proto::transaction::Contract {
            r#type: kind as i32,
            parameter: Some(prost_types::Any {
                type_url: format!("type.googleapis.com/protocol.{}", kind.as_str_name()),
                value: parameter.encode_to_vec(),
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    RawTransaction::decode(
        proto::Transaction { raw_data: Some(raw), ..Default::default() }.encode_to_vec(),
    )
    .unwrap()
}

fn freeze(amount: i64) -> RawTransaction {
    transaction(
        ContractType::FreezeBalanceV2Contract,
        proto::FreezeBalanceV2Contract {
            owner_address: owner().as_bytes().to_vec(),
            frozen_balance: amount,
            resource: 1,
        },
    )
}

fn unfreeze(amount: i64) -> RawTransaction {
    transaction(
        ContractType::UnfreezeBalanceV2Contract,
        proto::UnfreezeBalanceV2Contract {
            owner_address: owner().as_bytes().to_vec(),
            unfreeze_balance: amount,
            resource: 1,
        },
    )
}

fn delegate(period: Option<i64>) -> RawTransaction {
    transaction(
        ContractType::DelegateResourceContract,
        proto::DelegateResourceContract {
            owner_address: owner().as_bytes().to_vec(),
            receiver_address: receiver().as_bytes().to_vec(),
            balance: 1_000_000,
            resource: 1,
            lock: period.is_some(),
            lock_period: period.unwrap_or_default(),
        },
    )
}

fn reclaim() -> RawTransaction {
    transaction(
        ContractType::UnDelegateResourceContract,
        proto::UnDelegateResourceContract {
            owner_address: owner().as_bytes().to_vec(),
            receiver_address: receiver().as_bytes().to_vec(),
            balance: 1_000_000,
            resource: 1,
        },
    )
}

fn withdraw() -> RawTransaction {
    transaction(
        ContractType::WithdrawExpireUnfreezeContract,
        proto::WithdrawExpireUnfreezeContract { owner_address: owner().as_bytes().to_vec() },
    )
}

fn response(req: &Request) -> Value {
    let route = req.target.strip_prefix("/rpc/wallet/").unwrap();
    assert_eq!(req.method, if route == "getchainparameters" { "GET" } else { "POST" });
    match route {
        "getaccount" if req.body["address"] == receiver().to_hex() => {
            json!({"address":receiver().to_hex()})
        }
        "getaccount" => {
            assert_eq!(req.body["address"], owner().to_hex());
            json!({"address":owner().to_hex(),"balance":0,
                "frozenV2":[{"type":"ENERGY","amount":10_000_000}],
                "unfrozenV2":[{"unfreeze_amount":500000,"unfreeze_expire_time":1234},
                    {"unfreeze_amount":2000000,"unfreeze_expire_time":1235}]})
        }
        "getchainparameters" => json!({"chainParameter":[
            {"key":"getTransactionFee","value":1000},
            {"key":"getMultiSignFee","value":1000000},
            {"key":"getMemoFee","value":50000},
            {"key":"getAllowDelegateResource","value":1},
            {"key":"getUnfreezeDelayDays","value":14},
            {"key":"getMaxDelegateLockPeriod","value":100000}
        ]}),
        "getaccountresource" => json!({"NetLimit":50,"freeNetLimit":40}),
        "getblock" => {
            json!({"blockID":hex::encode([7;32]),"block_header":{"raw_data":{"number":7,"timestamp":1234}}})
        }
        "getavailableunfreezecount" => json!({"count":1}),
        "getcandelegatedmaxsize" => {
            assert_eq!(req.body["type"], 1);
            assert_eq!(req.body["owner_address"], owner().to_hex());
            json!({"max_size":10_000_000})
        }
        "getdelegatedresourcev2" => {
            assert_eq!(req.body["fromAddress"], owner().to_hex());
            assert_eq!(req.body["toAddress"], receiver().to_hex());
            json!({"delegatedResource":[{"from":owner().to_hex(),"to":receiver().to_hex(),
                "frozen_balance_for_energy":10_000_000,"expire_time_for_energy":1233}]})
        }
        "getcanwithdrawunfreezeamount" => {
            assert_eq!(req.body["timestamp"], 1234);
            json!({"amount":500_000})
        }
        _ => panic!("unexpected request {route}"),
    }
}

async fn quote(
    tx: RawTransaction,
    signatures: u64,
    requests: usize,
    customize: impl Fn(&str, &mut Value) + Send + 'static,
) -> Result<ResourcePreflight> {
    let (url, server) = serve(requests, move |req| {
        let mut reply = response(&req);
        customize(req.target.trim_start_matches("/rpc/wallet/"), &mut reply);
        reply
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    let result = wallet.preflight(&tx, signatures).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), server).await.unwrap().unwrap();
    result
}

#[tokio::test]
async fn stake_bandwidth_matches_fixed_mainnet_receipts() {
    // Synthetic payloads match raw byte lengths and signature counts from blocks
    // 79_000_000 (both delegations), 79_000_001 (withdraw), 79_000_010 (freeze).
    // Freeze paid net_fee at 1000 sun per byte. The remaining receipts used quota.
    for (tx, requests, size, bandwidth, fee) in [
        (freeze(1_000_000), 3, 119, 252, 252_000),
        (delegate(Some(1)), 7, 147, 281, 0),
        (reclaim(), 5, 145, 279, 0),
        (withdraw(), 5, 120, 253, 0),
    ] {
        assert_eq!(tx.raw_data_bytes().unwrap().len(), size);
        let result = quote(tx, 1, requests, move |route, value| {
            if route == "getaccountresource" && fee == 0 {
                value["freeNetLimit"] = json!(bandwidth);
            }
        })
        .await
        .unwrap();
        assert_eq!(result.bandwidth_required, bandwidth);
        assert_eq!(result.total_burn.as_sun(), fee);
    }
}

#[tokio::test]
async fn unfreeze_quotes_match_mainnet_receipts() {
    // See mainnet_unfreeze_bandwidth_matches_receipts for the source transactions.
    for (resource, amount, bandwidth) in [(0, 1_000_000_000, 254), (1, 13_000_000, 255)] {
        let tx = transaction(
            ContractType::UnfreezeBalanceV2Contract,
            proto::UnfreezeBalanceV2Contract {
                owner_address: owner().as_bytes().to_vec(),
                unfreeze_balance: amount,
                resource,
            },
        );
        let quote = quote(tx, 1, 4, move |route, value| match route {
            "getaccount" => value["frozenV2"] = json!([{"type": resource, "amount": amount}]),
            "getaccountresource" => value["freeNetLimit"] = json!(bandwidth),
            _ => {}
        })
        .await
        .unwrap();
        assert_eq!(quote.bandwidth_required, bandwidth);
        assert_eq!(quote.total_burn, Trx::ZERO);
        assert_eq!(quote.trx_balance_shortfall, Trx::ZERO);
    }
}

#[tokio::test]
async fn stake_fees_and_liquid_principal_are_separate() {
    for (tx, requests, principal) in [
        (freeze(1_000_000), 3, 1_000_000),
        (unfreeze(10_000_000), 4, 0),
        (delegate(None), 5, 0),
        (reclaim(), 5, 0),
        (withdraw(), 5, 0),
    ] {
        let bandwidth = tx.estimate_bandwidth(1).unwrap();
        let result = quote(tx, 1, requests, |_, _| {}).await.unwrap();
        assert_eq!(result.bandwidth_required, bandwidth);
        assert_eq!(result.bandwidth_shortfall, bandwidth - 50);
        assert_eq!(result.bandwidth_fee.as_sun(), bandwidth as i64 * 1000);
        assert_eq!(result.total_burn, result.bandwidth_fee);
        assert_eq!(result.trx_balance_shortfall.as_sun(), principal + result.total_burn.as_sun());
        assert_eq!(result.energy_required, 0);
        assert_eq!(result.activation_fee, Trx::ZERO);
        assert!(!result.activates_recipient);
    }
}

#[tokio::test]
async fn stake_preflight_rejects_ineligible_amounts_and_accounts() {
    for (tx, requests, route, replacement) in [
        (freeze(999_999), 3, "", Value::Null),
        (unfreeze(10_000_001), 3, "", Value::Null),
        (unfreeze(1), 4, "getavailableunfreezecount", json!({})),
        (delegate(None), 4, "getcandelegatedmaxsize", json!({"max_size":999999})),
        (delegate(None), 5, "getaccount", json!({"type":"Contract","address":receiver().to_hex()})),
        (delegate(Some(100_001)), 5, "", Value::Null),
        (
            reclaim(),
            5,
            "getdelegatedresourcev2",
            json!({"delegatedResource":[{"from":owner().to_hex(),"to":receiver().to_hex(),"frozen_balance_for_energy":10_000_000,"expire_time_for_energy":1234}]}),
        ),
    ] {
        let error = quote(tx, 1, requests, move |path, value| {
            if path == route && (path != "getaccount" || value["address"] == receiver().to_hex()) {
                *value = replacement.clone();
            }
        })
        .await
        .unwrap_err();
        assert!(matches!(error, Error::InvalidInput(_)), "{error:?}");
    }
}

#[tokio::test]
async fn delegation_must_not_shorten_existing_lock() {
    for (period, ok) in [(Some(0), true), (Some(1), false), (Some(2), true)] {
        let result = quote(delegate(period), 1, 7, |path, value| {
            if path == "getdelegatedresourcev2" {
                value["delegatedResource"][0]["expire_time_for_energy"] = json!(7234);
            }
        })
        .await;
        if ok {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(Error::InvalidInput(_))));
        }
    }
}

#[tokio::test]
async fn stake_preflight_rejects_malformed_or_unavailable_state() {
    for (tx, requests, path, reply) in [
        (freeze(1_000_000), 3, "getchainparameters", json!({"chainParameter":[]})),
        (
            freeze(1_000_000),
            3,
            "getchainparameters",
            json!({"chainParameter":[{"key":"getUnfreezeDelayDays","value":1},{"key":"getTransactionFee","value":i64::MAX}]}),
        ),
        (unfreeze(1), 4, "getavailableunfreezecount", json!({"count":-1})),
        (
            reclaim(),
            5,
            "getdelegatedresourcev2",
            json!({"delegatedResource":[{"from":receiver().to_hex(),"to":owner().to_hex()}]}),
        ),
        (withdraw(), 5, "getcanwithdrawunfreezeamount", json!({"amount":1})),
    ] {
        let err = quote(tx, 1, requests, move |target, value| {
            if target == path {
                *value = reply.clone()
            }
        })
        .await
        .unwrap_err();
        assert!(matches!(err, Error::Malformed(_)), "{err:?}");
    }
    assert!(matches!(quote(freeze(1_000_000), 0, 0, |_, _| {}).await, Err(Error::InvalidInput(_))));
    let disabled = quote(freeze(1_000_000), 1, 3, |path, value| {
        if path == "getchainparameters" {
            *value = json!({"chainParameter":[{"key":"getUnfreezeDelayDays"}]});
        }
    })
    .await;
    assert!(matches!(disabled, Err(Error::Unsupported(_))));
}

#[tokio::test]
async fn stake_with_memo_and_multiple_signatures_uses_one_flat_fee() {
    let tx = freeze(1_000_000);
    let mut raw = proto::transaction::Raw::decode(tx.raw_data_bytes().unwrap()).unwrap();
    raw.data = b"memo".to_vec().into();
    let tx = RawTransaction::decode(
        proto::Transaction { raw_data: Some(raw), ..Default::default() }.encode_to_vec(),
    )
    .unwrap();
    let bandwidth = tx.estimate_bandwidth(1).unwrap() + 134;
    let quote = quote(tx, 3, 3, move |route, value| {
        if route == "getaccountresource" {
            value["NetLimit"] = json!(bandwidth)
        }
    })
    .await
    .unwrap();
    assert_eq!(quote.bandwidth_required, bandwidth);
    assert_eq!(quote.bandwidth_fee, Trx::ZERO);
    assert_eq!(quote.memo_fee.as_sun(), 50_000);
    assert_eq!(quote.multi_sign_fee.as_sun(), 1_000_000);
    assert_eq!(quote.total_burn.as_sun(), 1_050_000);
    assert_eq!(quote.trx_balance_shortfall.as_sun(), 2_050_000);
}

#[tokio::test]
async fn withdrawal_needs_mature_stake_and_propagates_node_errors() {
    let result = quote(withdraw(), 1, 5, |route, value| match route {
        "getaccount" => value["unfrozenV2"][0]["unfreeze_expire_time"] = json!(1235),
        "getcanwithdrawunfreezeamount" => *value = json!({}),
        _ => {}
    })
    .await;
    assert!(matches!(result, Err(Error::InvalidInput(_))));
    let err = quote(withdraw(), 1, 5, |route, value| {
        if route == "getcanwithdrawunfreezeamount" {
            *value = json!({"Error":"temporarily unavailable"});
        }
    })
    .await
    .unwrap_err();
    assert!(matches!(err, Error::NodeError(message) if message=="temporarily unavailable"));
}

#[tokio::test]
async fn unfreeze_uses_full_bandwidth_charge_on_one_unit_deficit() {
    let tx = unfreeze(10_000_000);
    assert_eq!(tx.raw_data_bytes().unwrap().len(), 122);
    let result = quote(tx, 1, 4, |route, value| {
        if route == "getaccountresource" {
            value["freeNetLimit"] = json!(254);
        }
    })
    .await
    .unwrap();
    assert_eq!(result.bandwidth_required, 255);
    assert_eq!(result.bandwidth_shortfall, 1);
    assert_eq!(result.total_burn.as_sun(), 255_000);
}

#[tokio::test]
async fn zero_signatures_and_inconsistent_parameter_types_fail_before_http() {
    let transfer = transaction(
        ContractType::TransferContract,
        proto::TransferContract {
            owner_address: owner().as_bytes().to_vec(),
            to_address: receiver().as_bytes().to_vec(),
            amount: 1,
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let wallet = Client::builder(format!("http://{}", listener.local_addr().unwrap()))
        .build()
        .unwrap()
        .wallet();
    let reject_before_http = async |tx: RawTransaction, count| {
        tokio::select! {
            result = wallet.preflight(&tx, count) => {
                assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
            }
            _ = listener.accept() => panic!("invalid transaction reached the node"),
        }
    };
    reject_before_http(transfer, 0).await;
    // The two protobuf messages share the same field numbers and wire types.
    let mut raw = proto::Transaction::decode(freeze(1_000_000).encoded()).unwrap();
    for wrong_type in ["type.googleapis.com/protocol.UnfreezeBalanceV2Contract", ""] {
        raw.raw_data.as_mut().unwrap().contract[0].parameter.as_mut().unwrap().type_url =
            wrong_type.to_owned();
        reject_before_http(RawTransaction::decode(raw.encode_to_vec()).unwrap(), 1).await;
    }
}

#[tokio::test]
async fn free_bandwidth_exposes_full_fee_and_balance_fallback() {
    let tx = freeze(1_000_000);
    let bytes = tx.estimate_bandwidth(2).unwrap();
    let result = quote(tx, 2, 3, move |route, value| match route {
        "getaccount" => value["balance"] = json!(2_000_001),
        "getaccountresource" => value["freeNetLimit"] = json!(bytes),
        _ => {}
    })
    .await
    .unwrap();
    let full_charge = i64::try_from(bytes).unwrap() * 1000;
    assert!(result.relies_on_free_bandwidth);
    assert_eq!(result.total_burn, result.multi_sign_fee);
    assert_eq!(result.trx_balance_shortfall, Trx::ZERO);
    assert_eq!(result.total_burn_without_free_bandwidth.as_sun(), 1_000_000 + full_charge);
    assert_eq!(result.trx_balance_shortfall_without_free_bandwidth.as_sun(), full_charge - 1);

    for (staked, free) in [(0, bytes - 1), (bytes, bytes)] {
        let result = quote(freeze(1_000_000), 2, 3, move |route, value| {
            if route == "getaccountresource" {
                value["NetLimit"] = json!(staked);
                value["freeNetLimit"] = json!(free);
            }
        })
        .await
        .unwrap();
        assert!(!result.relies_on_free_bandwidth);
        assert_eq!(result.total_burn_without_free_bandwidth, result.total_burn);
        assert_eq!(
            result.trx_balance_shortfall_without_free_bandwidth,
            result.trx_balance_shortfall
        );
    }
}
