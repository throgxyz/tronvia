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

async fn assert_unsupported_preflight(tx: &RawTransaction) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let wallet = Client::builder(format!("http://{}", listener.local_addr().unwrap()))
        .build()
        .unwrap()
        .wallet();
    tokio::select! {
        result = wallet.preflight(tx, 1) => {
            assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
        }
        _ = listener.accept() => panic!("unsupported preflight contacted the node"),
    }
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
            let tx = wallet.$method($params).await.unwrap();
            assert_eq!(tx.tx_id(), tx_id);
            if !matches!(
                tx.details().unwrap().contracts[0].kind,
                tron_rpc_types::ContractKind::TransferAsset
                    | tron_rpc_types::ContractKind::CreateAccount
                    | tron_rpc_types::ContractKind::UnfreezeBalanceV2
                    | tron_rpc_types::ContractKind::DelegateResource
                    | tron_rpc_types::ContractKind::UnDelegateResource
                    | tron_rpc_types::ContractKind::WithdrawExpireUnfreeze
            ) {
                assert_unsupported_preflight(&tx).await;
            }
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

#[path = "wallet/account.rs"]
mod account;
#[path = "wallet/assets.rs"]
mod assets;
#[path = "wallet/broadcast.rs"]
mod broadcast;
#[path = "wallet/contracts.rs"]
mod contracts;
#[path = "wallet/governance.rs"]
mod governance;
#[path = "wallet/preflight.rs"]
mod preflight;
#[path = "wallet/queries.rs"]
mod queries;
#[path = "wallet/receipts.rs"]
mod receipts;
#[path = "wallet/stake.rs"]
mod stake;
#[path = "wallet/transactions.rs"]
mod transactions;
