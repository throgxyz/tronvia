//! Paired HTTP and gRPC responses from the same in-process node snapshot.
use std::time::Duration;

use axum::{
    Json, Router,
    body::Bytes,
    http::{HeaderMap, Uri},
    response::{IntoResponse, Response},
};
use http_body_util::{BodyExt, Full};
use serde_json::json;

use super::*;

const PARAMETERS: &[(&str, i64)] = &[
    ("getUnfreezeDelayDays", 14),
    ("getAllowDelegateResource", 1),
    ("getMaxDelegateLockPeriod", 100_000),
    ("getMultiSignFee", 1_000_000),
    ("getTransactionFee", 1000),
    ("getCreateNewAccountBandwidthRate", 2),
    ("getCreateNewAccountFeeInSystemContract", 1_000_000),
    ("getCreateAccountFee", 100_000),
    ("getEnergyFee", 100),
];

#[derive(Clone, Copy, Default)]
pub(super) struct Snapshot {
    pub heights: &'static [i64],
    pub broadcast: Option<proto::r#return::ResponseCode>,
    pub wrong_contract: bool,
    pub reward: i64,
}

pub(super) async fn clients(
    snapshot: Snapshot,
) -> (http_sdk::wallet::Wallet, impl grpc::TronProvider) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .fallback(move |uri: Uri, body: Bytes| async move { snapshot.respond(uri.path(), &body) });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let timeout = Duration::from_secs(3);
    let http = http_sdk::Client::builder(&url)
        .connect_timeout(timeout)
        .request_timeout(timeout)
        .maybe_api_key(None::<String>)
        .build()
        .unwrap()
        .wallet();
    let grpc = grpc::ProviderBuilder::new()
        .with_connect_timeout(timeout)
        .with_request_timeout(timeout)
        .maybe_api_key(None::<String>)
        .with_strict_signer(grpc::LocalSigner::from_slice(&[1; 32]).unwrap())
        .connect_grpc(url)
        .await
        .unwrap();
    (http, grpc)
}

// A single uncompressed unary message, followed by the gRPC status trailer.
fn unary(message: impl prost::Message) -> Response {
    let mut frame = vec![0];
    frame.extend_from_slice(&(message.encoded_len() as u32).to_be_bytes());
    message.encode(&mut frame).unwrap();
    let body = Full::new(Bytes::from(frame)).with_trailers(async {
        let mut trailers = HeaderMap::new();
        trailers.insert("grpc-status", "0".parse().unwrap());
        Some(Ok(trailers))
    });
    Response::builder()
        .header("content-type", "application/grpc")
        .body(axum::body::Body::new(body))
        .unwrap()
}

fn block(number: i64) -> proto::BlockExtention {
    proto::BlockExtention {
        blockid: vec![number as u8; 32],
        block_header: Some(proto::BlockHeader {
            raw_data: Some(proto::block_header::Raw {
                number,
                timestamp: 5000,
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn header(number: i64) -> serde_json::Value {
    json!({"blockID":hex::encode([number as u8;32]),"block_header":{"raw_data":{"number":number,"timestamp":5000}}})
}

impl Snapshot {
    fn respond(self, path: &str, body: &[u8]) -> Response {
        let grpc = path.starts_with("/protocol.Wallet/");
        let method = path.rsplit('/').next().unwrap().to_ascii_lowercase();
        macro_rules! reply {
            ($pb:expr, $json:expr) => {
                if grpc { unary($pb) } else { Json($json).into_response() }
            };
        }
        let owner_bytes = owner().as_bytes().to_vec();
        let other = receiver().as_bytes().to_vec();
        match method.as_str() {
            "getblockbynum2" | "getnowblock2" | "getblock" => {
                let height = self.heights.first().copied().unwrap_or(7);
                reply!(block(height), header(height))
            }
            "getblockbylimitnext2"
            | "getblockbylimitnext"
            | "getblockbylatestnum2"
            | "getblockbylatestnum" => {
                reply!(
                    proto::BlockListExtention {
                        block: self.heights.iter().copied().map(block).collect()
                    },
                    json!({"block":self.heights.iter().copied().map(header).collect::<Vec<_>>()})
                )
            }
            "getchainparameters" => reply!(
                proto::ChainParameters {
                    chain_parameter: PARAMETERS
                        .iter()
                        .map(|&(k, value)| proto::chain_parameters::ChainParameter {
                            key: k.into(),
                            value
                        })
                        .collect()
                },
                json!({"chainParameter":PARAMETERS.iter().map(|(k,v)|json!({"key":k,"value":v})).collect::<Vec<_>>()})
            ),
            "getrewardinfo" | "getreward" => {
                reply!(proto::NumberMessage { num: self.reward }, json!({"reward":self.reward}))
            }
            "getaccount" => {
                let address = if grpc {
                    proto::Account::decode(&body[5..]).unwrap().address
                } else {
                    hex::decode(
                        serde_json::from_slice::<serde_json::Value>(body).unwrap()["address"]
                            .as_str()
                            .unwrap(),
                    )
                    .unwrap()
                };
                if address == other {
                    reply!(
                        proto::Account { address: other, ..Default::default() },
                        json!({"address":receiver().to_hex()})
                    )
                } else if address == owner_bytes {
                    reply!(
                        proto::Account {
                            address,
                            frozen_v2: vec![proto::account::FreezeV2 {
                                r#type: 1,
                                amount: 1_000_000
                            }],
                            unfrozen_v2: vec![proto::account::UnFreezeV2 {
                                r#type: 1,
                                unfreeze_amount: 1_000_000,
                                unfreeze_expire_time: 5000
                            }],
                            ..Default::default()
                        },
                        json!({"address":owner().to_hex(),"frozenV2":[{"type":"ENERGY","amount":1000000}],
                        "unfrozenV2":[{"type":"ENERGY","unfreeze_amount":1000000,"unfreeze_expire_time":5000}]})
                    )
                } else {
                    reply!(proto::Account::default(), json!({}))
                }
            }
            "getaccountresource" => reply!(
                proto::AccountResourceMessage { free_net_limit: 1000, ..Default::default() },
                json!({"freeNetLimit":1000})
            ),
            "getavailableunfreezecount" => reply!(
                proto::GetAvailableUnfreezeCountResponseMessage { count: 1 },
                json!({"count":1})
            ),
            "getcandelegatedmaxsize" => reply!(
                proto::CanDelegatedMaxSizeResponseMessage { max_size: 1_000_000 },
                json!({"max_size":1000000})
            ),
            "getcanwithdrawunfreezeamount" => reply!(
                proto::CanWithdrawUnfreezeAmountResponseMessage { amount: 1_000_000 },
                json!({"amount":1000000})
            ),
            "getdelegatedresource" | "getdelegatedresourcev2" => {
                let amount = if method.ends_with("v2") { 1_000_000 } else { 2_000_000 };
                reply!(
                    proto::DelegatedResourceList {
                        delegated_resource: vec![proto::DelegatedResource {
                            from: owner_bytes,
                            to: other,
                            frozen_balance_for_energy: amount,
                            ..Default::default()
                        }]
                    },
                    json!({"delegatedResource":[{"from":owner().to_hex(),"to":receiver().to_hex(),"frozen_balance_for_energy":amount}]})
                )
            }
            "getcontract" | "getcontractinfo" => {
                let address = if self.wrong_contract { owner() } else { receiver() };
                let contract = proto::SmartContract {
                    contract_address: address.as_bytes().to_vec(),
                    origin_address: owner_bytes,
                    consume_user_resource_percent: 100,
                    origin_energy_limit: 100,
                    ..Default::default()
                };
                let data = json!({"contract_address":address.to_hex(),"origin_address":owner().to_hex(),"consume_user_resource_percent":100,"origin_energy_limit":100});
                if method == "getcontract" {
                    reply!(contract, data)
                } else {
                    reply!(
                        proto::SmartContractDataWrapper {
                            smart_contract: Some(contract),
                            ..Default::default()
                        },
                        json!({"smart_contract":data})
                    )
                }
            }
            "triggerconstantcontract" => reply!(
                proto::TransactionExtention {
                    result: Some(proto::Return { result: true, ..Default::default() }),
                    energy_used: 100,
                    ..Default::default()
                },
                json!({"result":{"result":true},"energy_used":100,"transaction":{"ret":[{"ret":"SUCESS","contractRet":"SUCCESS"}]}})
            ),
            "broadcasttransaction" => {
                let code = self.broadcast.expect("unexpected broadcast");
                reply!(
                    proto::Return {
                        result: false,
                        code: code as i32,
                        message: b"rejected".to_vec()
                    },
                    json!({"result":false,"code":code.as_str_name(),"message":hex::encode("rejected")})
                )
            }
            "gettransactioninfobyid" => reply!(
                proto::TransactionInfo {
                    id: vec![7; 32].into(),
                    block_number: 12,
                    result: 1,
                    ..Default::default()
                },
                json!({"id":hex::encode([7;32]),"blockNumber":12,"result":"FAILED","receipt":{"result":"REVERT"}})
            ),
            _ => panic!("unexpected request {path}"),
        }
    }
}
