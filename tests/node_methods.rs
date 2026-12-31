mod support;

use prost::Message as _;
use serde_json::{Value, json};
use tron_primitives::{Address, B256, Bytes, ResourceCode, Trc10Amount, Trx};
use tron_rpc_types::{RawTransaction, TriggerSmartContract, proto};
use tronvia::{Client, Error};

fn address() -> Address {
    Address::from_evm_bytes([1; 20])
}
fn receiver() -> Address {
    Address::from_evm_bytes([2; 20])
}
fn hash() -> B256 {
    B256::from([9; 32])
}

fn namespace(handle: &str) -> &str {
    match handle {
        "wallet" => "wallet",
        "solidity" => "walletsolidity",
        "pbft" => "walletpbft",
        _ => unreachable!(),
    }
}

async fn fixture(
    handle: &str,
    method: &str,
    endpoint: &str,
    request: Value,
    response: Value,
) -> (Client, tokio::task::JoinHandle<()>) {
    let path = if endpoint.starts_with('/') {
        endpoint.to_owned()
    } else {
        format!("/rpc/{}/{endpoint}", namespace(handle))
    };
    let method = method.to_owned();
    let (url, server) = support::serve(1, move |received| {
        assert_eq!(received.method, method);
        assert_eq!(received.target, path);
        assert_eq!(received.body, request, "{path}");
        response.clone()
    })
    .await;
    (Client::builder(url).build().unwrap(), server)
}

macro_rules! endpoint {
    ($test:ident, [$($handle:ident),+], $verb:literal, $path:literal,
        $body:expr, $response:expr, call $method:ident($($arg:expr),*) => $expected:expr $(, check $($field:tt)+)?
    ) => {
        #[tokio::test]
        async fn $test() {
            endpoint!(@each [$($handle),+], $verb, $path, $body, $response, $method,
                ($($arg),*), $expected, [$($($field)+)?]);
        }
    };
    (@each [$($handle:ident),+], $verb:literal, $path:literal, $body:expr, $response:expr,
        $method:ident, $args:tt, $expected:expr, $field:tt
    ) => {
        $(endpoint!(@one $handle, $verb, $path, $body, $response, $method, $args, $expected, $field);)+
    };
    (@one $handle:ident, $verb:literal, $path:literal, $body:expr, $response:expr,
        $method:ident, ($($arg:expr),*), $expected:expr, [$($field:tt)*]
    ) => {
        let (client, server) = fixture(stringify!($handle), $verb, $path, $body, $response).await;
        let result = client.$handle().$method($($arg),*).await.unwrap();
        assert_eq!(result $($field)*, $expected, "{}/{}", stringify!($handle), $path);
        server.await.unwrap();
    };
}

fn block() -> Value {
    json!({"blockID": hex::encode(hash()), "block_header": {"raw_data": {"number": 9}}})
}

fn transaction_bytes() -> Vec<u8> {
    proto::Transaction {
        raw_data: Some(proto::transaction::Raw {
            timestamp: 123,
            contract: vec![proto::transaction::Contract {
                r#type: proto::transaction::contract::ContractType::TransferContract as i32,
                parameter: Some(prost_types::Any {
                    type_url: "type.googleapis.com/protocol.TransferContract".into(),
                    value: proto::TransferContract {
                        owner_address: address().as_bytes().to_vec(),
                        to_address: receiver().as_bytes().to_vec(),
                        amount: 7,
                    }
                    .encode_to_vec(),
                }),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec()
}

fn transaction_id() -> B256 {
    RawTransaction::decode(transaction_bytes()).unwrap().tx_id()
}

fn transaction() -> Value {
    let tx = proto::Transaction::decode(transaction_bytes().as_slice()).unwrap();
    json!({"txID": hex::encode(transaction_id()), "raw_data_hex": hex::encode(tx.raw_data.unwrap().encode_to_vec())})
}

fn receipt() -> Value {
    json!({"id": hex::encode(hash()), "blockNumber": 9, "receipt": {"result": "SUCCESS"}})
}

fn trigger() -> TriggerSmartContract {
    TriggerSmartContract {
        owner_address: address(),
        contract_address: receiver(),
        data: Bytes::from_static(&[0xaa]),
        call_value: Trx::from_sun(12).unwrap(),
        call_token_value: Trc10Amount::from_raw(34).unwrap(),
        token_id: 1000001,
    }
}

fn trigger_body() -> Value {
    json!({"owner_address": address().to_hex(), "contract_address": receiver().to_hex(), "data": "aa",
        "call_value": 12, "call_token_value": 34, "token_id": 1000001})
}

fn asset() -> Value {
    json!({"id":"1000001","name":"414243","owner_address":address().to_hex(),"precision":"6"})
}

fn exchange() -> Value {
    json!({"exchange_id":"7","creator_address":address().to_hex(),"first_token_id":"5f"})
}

fn witness() -> Value {
    json!({"address":address().to_hex(),"voteCount":"31"})
}

fn delegation_body() -> Value {
    json!({"fromAddress":address().to_hex(),"toAddress":receiver().to_hex(),"visible":false})
}

fn delegation() -> Value {
    json!({"delegatedResource":[{"from":address().to_hex(),"to":receiver().to_hex(),
        "frozen_balance_for_energy":"21"}]})
}

fn address_value() -> Value {
    json!({"value":address().to_hex(),"visible":false})
}

fn delegation_index() -> Value {
    json!({"account":address().to_hex(),"toAccounts":[receiver().to_hex()]})
}

fn pair() -> Value {
    json!({"sell_token_id":"5f","buy_token_id":"31303030303031","visible":false})
}

fn order() -> Value {
    json!({"order_id":hex::encode(hash()),"owner_address":address().to_hex(),
        "sell_token_id":"5f","buy_token_id":"31303030303031","state":"ACTIVE"})
}

fn proposal() -> Value {
    json!({"proposal_id":"7","proposer_address":address().to_hex(),"parameters":{"12":34},"state":"APPROVED"})
}

fn peers() -> Value {
    json!({"nodes":[{"address":{"host":hex::encode("peer.example"),"port":18888}}]})
}

endpoint!(get_account, [wallet, solidity, pbft], "POST", "getaccount",
    json!({"address": address().to_hex(), "visible": false}), json!({"address": address().to_hex(), "balance": 42}), call get_account(address()) => 42, check .balance().as_sun());
endpoint!(get_account_by_id, [wallet, solidity, pbft], "POST", "getaccountbyid",
    json!({"account_id": "73646b", "visible": false}), json!({"address": address().to_hex(), "account_id": "73646b", "balance": 42}), call get_account_by_id("sdk") => 42, check .unwrap().balance().as_sun());
endpoint!(get_block_by_number, [wallet, pbft], "POST", "getblock",
    json!({"id_or_num": "9", "detail": false}), block(), call get_block_by_number(9) => hash(), check .unwrap().hash);
endpoint!(legacy_block_by_number, [solidity], "POST", "getblockbynum",
    json!({"num": 9}), block(), call get_block_by_number(9) => hash(), check .unwrap().hash);
endpoint!(get_now_block, [wallet, pbft], "POST", "getblock",
    json!({"detail": false}), block(), call get_now_block() => 9, check .number);
endpoint!(legacy_now_block, [solidity], "POST", "getnowblock",
    json!({}), block(), call get_now_block() => 9, check .number);
endpoint!(get_block_by_id, [wallet, solidity, pbft], "POST", "getblock",
    json!({"id_or_num": hex::encode(hash()), "detail": false}), block(), call get_block_by_id(hash()) => hash(), check .unwrap().hash);
endpoint!(get_blocks_by_range, [wallet, solidity, pbft], "POST", "getblockbylimitnext",
    json!({"startNum": 8, "endNum": 10, "visible": false}), json!({"block":[block()]}), call get_blocks_by_range(8, 10) => 9, check [0].number);
endpoint!(get_blocks_by_latest_num, [wallet, solidity, pbft], "POST", "getblockbylatestnum",
    json!({"num": 2}), json!({"block":[block()]}), call get_blocks_by_latest_num(2) => 9, check [0].number);
endpoint!(get_transaction_count_by_block_num, [wallet, solidity, pbft], "POST", "gettransactioncountbyblocknum",
    json!({"num": 9}), json!({"count": "3"}), call get_transaction_count_by_block_num(9) => 3);
endpoint!(get_transaction_by_id, [wallet, solidity, pbft], "POST", "gettransactionbyid",
    json!({"value": hex::encode(transaction_id())}), transaction(), call get_transaction_by_id(transaction_id()) => transaction_id(), check .unwrap().tx_id());
endpoint!(get_transaction_info, [wallet, solidity, pbft], "POST", "gettransactioninfobyid",
    json!({"value": hex::encode(hash())}), receipt(), call get_transaction_info(hash()) => 9, check .unwrap().block_number);
endpoint!(get_transaction_infos_by_block, [wallet, solidity, pbft], "POST", "gettransactioninfobyblocknum",
    json!({"num":9,"visible":false}), json!([receipt()]), call get_transaction_infos_by_block(9) => hash(), check [0].tx_id);
endpoint!(trigger_constant_contract, [wallet, solidity, pbft], "POST", "triggerconstantcontract",
    trigger_body(), json!({"result":{"result":true},"constant_result":["cafe"],"energy_used":17}), call trigger_constant_contract(trigger()) => [0xca, 0xfe], check .output.as_ref());
endpoint!(estimate_energy, [wallet, solidity, pbft], "POST", "estimateenergy",
    trigger_body(), json!({"result":{"result":true},"energy_required":29}), call estimate_energy(trigger()) => 29);
endpoint!(get_asset_issue_by_id, [wallet, solidity, pbft], "POST", "getassetissuebyid",
    json!({"value":"1000001"}), asset(), call get_asset_issue_by_id("1000001") => 6, check .unwrap().decimals);
endpoint!(get_asset_issue_by_name, [wallet, solidity, pbft], "POST", "getassetissuebyname",
    json!({"value":"414243","visible":false}), asset(), call get_asset_issue_by_name("ABC") => "ABC", check .unwrap().name);
endpoint!(get_asset_issue_list_by_name, [wallet, solidity, pbft], "POST", "getassetissuelistbyname",
    json!({"value":"414243","visible":false}), json!({"assetIssue":[asset()]}), call get_asset_issue_list_by_name("ABC") => "1000001", check [0].id);
endpoint!(get_asset_issue_list, [wallet, solidity, pbft], "GET", "getassetissuelist",
    Value::Null, json!({"assetIssue":[asset()]}), call get_asset_issue_list() => "ABC", check [0].name);
endpoint!(get_paginated_asset_issue_list, [wallet, solidity, pbft], "POST", "getpaginatedassetissuelist",
    json!({"offset":3,"limit":7}), json!({"assetIssue":[asset()]}), call get_paginated_asset_issue_list(3, 7) => address(), check [0].owner);
endpoint!(get_asset_issue_by_account, [wallet], "POST", "getassetissuebyaccount",
    json!({"address": address().to_hex(), "visible":false}), json!({"assetIssue":[asset()]}), call get_asset_issue_by_account(address()) => address(), check [0].owner);
endpoint!(get_exchange_by_id, [wallet, solidity, pbft], "POST", "getexchangebyid",
    json!({"id":7}), exchange(), call get_exchange_by_id(7) => "_", check .unwrap().first_token_id);
endpoint!(list_exchanges, [wallet, solidity, pbft], "GET", "listexchanges",
    Value::Null, json!({"exchanges":[exchange()]}), call list_exchanges() => 7, check [0].exchange_id);
endpoint!(get_paginated_exchange_list, [wallet], "POST", "getpaginatedexchangelist",
    json!({"offset":3,"limit":7}), json!({"exchanges":[exchange()]}), call get_paginated_exchange_list(3, 7) => 7, check [0].exchange_id);
endpoint!(list_witnesses, [wallet, solidity, pbft], "GET", "listwitnesses",
    Value::Null, json!({"witnesses":[witness()]}), call list_witnesses() => 31, check [0].vote_count);
endpoint!(get_paginated_now_witness_list, [wallet, solidity, pbft], "POST", "getpaginatednowwitnesslist",
    json!({"offset":3,"limit":7}), json!({"witnesses":[witness()]}), call get_paginated_now_witness_list(3, 7) => 31, check [0].vote_count);
endpoint!(get_delegated_resource, [wallet, solidity, pbft], "POST", "getdelegatedresource",
    delegation_body(), delegation(), call get_delegated_resource(address(), receiver()) => 21, check [0].energy_amount.as_sun());
endpoint!(get_delegated_resource_v1, [wallet, solidity, pbft], "POST", "getdelegatedresource",
    delegation_body(), delegation(), call get_delegated_resource_v1(address(), receiver()) => 21, check [0].energy_amount.as_sun());
endpoint!(get_delegated_resource_v2, [wallet, solidity, pbft], "POST", "getdelegatedresourcev2",
    delegation_body(), delegation(), call get_delegated_resource_v2(address(), receiver()) => 21, check [0].energy_amount.as_sun());
endpoint!(get_delegated_resource_index, [wallet, solidity, pbft], "POST", "getdelegatedresourceaccountindex",
    address_value(), delegation_index(), call get_delegated_resource_index(address()) => [receiver()], check .unwrap().to_accounts);
endpoint!(get_delegated_resource_index_v1, [wallet, solidity, pbft], "POST", "getdelegatedresourceaccountindex",
    address_value(), delegation_index(), call get_delegated_resource_index_v1(address()) => [receiver()], check .unwrap().to_accounts);
endpoint!(get_delegated_resource_index_v2, [wallet, solidity, pbft], "POST", "getdelegatedresourceaccountindexv2",
    address_value(), delegation_index(), call get_delegated_resource_index_v2(address()) => [receiver()], check .unwrap().to_accounts);
endpoint!(get_market_order_by_id, [wallet, solidity, pbft], "POST", "getmarketorderbyid",
    json!({"value":hex::encode(hash()),"visible":false}), order(), call get_market_order_by_id(hash()) => hash(), check .unwrap().order_id);
endpoint!(get_market_order_by_account, [wallet, solidity, pbft], "POST", "getmarketorderbyaccount",
    address_value(), json!({"orders":[order()]}), call get_market_order_by_account(address()) => address(), check [0].owner_address);
endpoint!(get_market_order_list_by_pair, [wallet, solidity, pbft], "POST", "getmarketorderlistbypair",
    pair(), json!({"orders":[order()]}), call get_market_order_list_by_pair("_", "1000001") => "1000001", check [0].buy_token_id);
endpoint!(get_market_pair_list, [wallet, solidity, pbft], "GET", "getmarketpairlist",
    Value::Null, json!({"orderPair":[{"sell_token_id":"5f","buy_token_id":"31303030303031"}]}), call get_market_pair_list() => "_", check [0].sell_token_id);
endpoint!(get_market_price_by_pair, [wallet, solidity, pbft], "POST", "getmarketpricebypair",
    pair(), json!({"prices":[{"sell_token_quantity":"11","buy_token_quantity":14}]}), call get_market_price_by_pair("_", "1000001") => 11, check [0].sell_token_quantity);
endpoint!(get_available_unfreeze_count, [wallet, solidity, pbft], "POST", "getavailableunfreezecount",
    json!({"owner_address":address().to_hex(),"visible":false}), json!({"count":"4"}), call get_available_unfreeze_count(address()) => 4);
endpoint!(get_can_delegated_max_size, [wallet, solidity, pbft], "POST", "getcandelegatedmaxsize",
    json!({"owner_address":address().to_hex(),"type":1,"visible":false}), json!({"max_size":"22"}), call get_can_delegated_max_size(address(), ResourceCode::Energy) => 22, check .as_sun());
endpoint!(get_can_withdraw_unfreeze_amount, [wallet, solidity, pbft], "POST", "getcanwithdrawunfreezeamount",
    json!({"owner_address":address().to_hex(),"timestamp":1234,"visible":false}), json!({"amount":"29"}), call get_can_withdraw_unfreeze_amount(address(), 1234) => 29, check .as_sun());
endpoint!(get_node_info, [wallet, solidity, pbft], "GET", "getnodeinfo",
    Value::Null, json!({"block":"Num:9","solidityBlock":"Num:8","currentConnectCount":4}), call get_node_info() => 4, check .peer_num);
endpoint!(brokerage, [wallet, solidity, pbft], "POST", "getBrokerage",
    json!({"address":address().to_hex()}), json!({"brokerage":20}), call brokerage(address()) => 20);
endpoint!(reward, [wallet, solidity, pbft], "POST", "getReward",
    json!({"address":address().to_hex()}), json!({"reward":"250"}), call reward(address()) => 250, check .as_sun());
endpoint!(burn_trx, [wallet, solidity, pbft], "GET", "getburntrx",
    Value::Null, json!({"burnTrxAmount":"100"}), call burn_trx() => 100, check .as_sun());
endpoint!(total_transaction, [wallet], "GET", "totaltransaction",
    Value::Null, json!({"num":12}), call total_transaction() => 12);
endpoint!(next_maintenance_time, [wallet], "GET", "getnextmaintenancetime",
    Value::Null, json!({"num":99}), call next_maintenance_time() => 99);
endpoint!(pending_size, [wallet], "GET", "getpendingsize",
    Value::Null, json!({"pendingSize":7}), call pending_size() => 7);
endpoint!(get_memo_fee, [wallet], "GET", "getmemofee",
    Value::Null, json!({"prices":"0:100,10:200"}), call get_memo_fee() => 200);
endpoint!(get_energy_price, [wallet, solidity, pbft], "GET", "getenergyprices",
    Value::Null, json!({"prices":"0:10,11:9"}), call get_energy_price() => 9);
endpoint!(get_energy_prices, [wallet, solidity, pbft], "GET", "getenergyprices",
    Value::Null, json!({"prices":"0:100"}), call get_energy_prices() => 100, check .points[0].price_sun);
endpoint!(get_bandwidth_prices, [wallet, solidity, pbft], "GET", "getbandwidthprices",
    Value::Null, json!({"prices":"0:10"}), call get_bandwidth_prices() => 10, check .points[0].price_sun);
endpoint!(list_proposals, [wallet], "GET", "listproposals",
    Value::Null, json!({"proposals":[proposal()]}), call list_proposals() => 7, check [0].proposal_id);
endpoint!(get_proposal_by_id, [wallet], "POST", "getproposalbyid",
    json!({"id":7}), proposal(), call get_proposal_by_id(7) => 34, check .unwrap().parameters[&12]);
endpoint!(get_paginated_proposal_list, [wallet], "POST", "getpaginatedproposallist",
    json!({"offset":3,"limit":7}), json!({"proposals":[proposal()]}), call get_paginated_proposal_list(3, 7) => 7, check [0].proposal_id);
endpoint!(get_pending_transaction_ids, [wallet], "GET", "gettransactionlistfrompending",
    Value::Null, json!({"txId":[hex::encode(hash())]}), call get_pending_transaction_ids() => [hash()]);
endpoint!(missing_pending_transaction, [wallet], "POST", "gettransactionfrompending",
    json!({"value":hex::encode(transaction_id())}), json!({}), call get_transaction_from_pending(transaction_id()) => true, check .is_none());
endpoint!(get_transaction_from_pending, [wallet], "POST", "gettransactionfrompending",
    json!({"value":hex::encode(transaction_id())}), transaction(), call get_transaction_from_pending(transaction_id()) => transaction_id(), check .unwrap().tx_id());
endpoint!(get_account_balance, [wallet], "POST", "getaccountbalance",
    json!({"account_identifier":{"address":address().to_hex()},"block_identifier":{"hash":hex::encode(hash()),"number":9},"visible":false}), json!({"balance":"99"}), call get_account_balance(address(), 9, hash()) => 99, check .as_sun());
endpoint!(list_nodes, [wallet], "GET", "listnodes",
    Value::Null, peers(), call list_nodes() => 18888, check [0].port);
endpoint!(list_network_nodes, [wallet], "GET", "/rpc/net/listnodes",
    Value::Null, peers(), call list_network_nodes() => "peer.example", check [0].host);
endpoint!(get_account_resource, [wallet], "POST", "getaccountresource",
    json!({"address":address().to_hex(),"visible":false}), json!({"EnergyUsed":18,"EnergyLimit":77}), call get_account_resource(address()) => 77, check .energy_limit);
endpoint!(get_chain_parameters, [wallet], "GET", "getchainparameters",
    Value::Null, json!({"chainParameter":[{"key":"getEnergyFee","value":100}]}), call get_chain_parameters() => 100, check ["getEnergyFee"]);

#[tokio::test]
async fn transaction_counts_accept_zero_and_reject_negative_values() {
    let (url, server) = support::serve(4, {
        let mut replies = [
            json!({"num":0}),
            json!({"pendingSize":"0"}),
            json!({"num":"-1"}),
            json!({"pendingSize":-1}),
        ]
        .into_iter();
        move |_| replies.next().unwrap()
    })
    .await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert_eq!(wallet.total_transaction().await.unwrap(), 0);
    assert_eq!(wallet.pending_size().await.unwrap(), 0);
    assert!(matches!(wallet.total_transaction().await, Err(Error::Malformed(_))));
    assert!(matches!(wallet.pending_size().await, Err(Error::Malformed(_))));
    server.await.unwrap();
}

#[tokio::test]
async fn brokerage_must_be_a_percentage() {
    for value in [-1, 0, 100, 101] {
        let (client, server) = fixture(
            "wallet",
            "POST",
            "getBrokerage",
            json!({"address":address().to_hex()}),
            json!({"brokerage":value.to_string()}),
        )
        .await;
        let response = client.wallet().brokerage(address()).await;
        if (0..=100).contains(&value) {
            assert_eq!(response.unwrap(), value);
        } else {
            assert!(matches!(response, Err(Error::Malformed(_))));
        }
        server.await.unwrap();
    }
}

#[tokio::test]
async fn invalid_block_ranges_and_delegation_inputs_skip_http() {
    let client = Client::builder("http://127.0.0.1:1").build().unwrap();
    assert!(matches!(client.pbft().get_block_by_number(-1).await, Err(Error::InvalidInput(_))));
    assert!(matches!(
        client.solidity().get_blocks_by_range(0, 101).await,
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        client.wallet().get_blocks_by_latest_num(100).await,
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        client.pbft().get_can_delegated_max_size(address(), ResourceCode::TronPower).await,
        Err(Error::InvalidInput(_))
    ));
    assert!(client.wallet().get_blocks_by_range(9, 9).await.unwrap().is_empty());
}

#[cfg(feature = "contracts")]
#[tokio::test]
async fn contract_read_traits_use_the_corresponding_node_namespace() {
    use tron_contract::ContractReadProvider;
    use tron_signer::LocalSigner;

    async fn assert_reads(provider: impl ContractReadProvider, caller: Option<Address>) {
        assert_eq!(provider.default_caller(), caller);
        assert_eq!(provider.call_contract(trigger()).await.unwrap().output.as_ref(), [0xca, 0xfe]);
        assert_eq!(provider.estimate_contract_energy(trigger()).await.unwrap(), 29);
        assert_eq!(provider.estimate_energy_via_constant_call(trigger()).await.unwrap(), 17);
        assert_eq!(provider.transaction_info(hash()).await.unwrap().unwrap().tx_id, hash());
        assert_eq!(provider.transaction_infos_by_block(9).await.unwrap()[0].tx_id, hash());
        assert_eq!(provider.latest_block_number().await.unwrap(), 9);
    }

    async fn serve_contract_reads(prefix: &'static str) -> (Client, tokio::task::JoinHandle<()>) {
        let (url, server) = support::serve(6, move |request| {
            assert_eq!(request.method, "POST");
            let path = request.target.strip_prefix(prefix).unwrap();
            match path {
                "/triggerconstantcontract" => {
                    assert_eq!(request.body, trigger_body());
                    json!({"result":{"result":true},"constant_result":["cafe"],"energy_used":17})
                }
                "/estimateenergy" => {
                    assert_eq!(request.body, trigger_body());
                    json!({"result":{"result":true},"energy_required":29})
                }
                "/gettransactioninfobyid" => {
                    assert_eq!(request.body, json!({"value":hex::encode(hash())}));
                    receipt()
                }
                "/gettransactioninfobyblocknum" => {
                    assert_eq!(request.body, json!({"num":9,"visible":false}));
                    json!([receipt()])
                }
                "/getblock" if prefix == "/rpc/wallet" => {
                    assert_eq!(request.body, json!({"detail":false}));
                    block()
                }
                "/getnowblock" if prefix == "/rpc/walletsolidity" => {
                    assert_eq!(request.body, json!({}));
                    block()
                }
                _ => panic!("unexpected contract read {}", request.target),
            }
        })
        .await;
        (Client::builder(url).build().unwrap(), server)
    }

    let (client, server) = serve_contract_reads("/rpc/wallet").await;
    assert_reads(client.wallet(), None).await;
    server.await.unwrap();

    let (client, server) = serve_contract_reads("/rpc/walletsolidity").await;
    assert_reads(client.solidity(), None).await;
    server.await.unwrap();

    let (client, server) = serve_contract_reads("/rpc/wallet").await;
    let signer = LocalSigner::from_hex(&"01".repeat(32)).unwrap();
    let signer_address = signer.address();
    assert_reads(client.wallet().with_signer(signer), Some(signer_address)).await;
    server.await.unwrap();
}
