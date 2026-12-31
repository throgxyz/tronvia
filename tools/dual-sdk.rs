use grpc::{
    Address,
    contract::SolCall as _,
    rpc::types::{RawTransaction, proto, proto::transaction::contract::ContractType},
};
use http_sdk::types::ContractType as Decoded;
use prost::Message as _;

grpc::tron_sol! {
    #[sol(rpc)]
    interface Token { function decimals() external view returns (uint8); }
}
grpc::tron_sol! {
    #[sol(rpc)]
    JsonToken, r#"[{"type":"function","name":"decimals","inputs":[],"outputs":[{"name":"","type":"uint8"}],"stateMutability":"view"}]"#
}
#[test]
fn contract_bindings_accept_http_providers() {
    fn read<P: grpc::ContractReadProvider>() {}
    fn write<P: grpc::ContractWriteProvider>() {}
    fn pending<P: grpc::PendingContractTx>() {}
    read::<http_sdk::wallet::Wallet>();
    read::<http_sdk::solidity::Solidity>();
    write::<http_sdk::SigningWallet>();
    pending::<http_sdk::PendingTransaction>();
    let wallet = http_sdk::Client::mainnet().build().unwrap().wallet();
    let account: http_sdk::primitives::Address = owner();
    let _token = Token::new(account, wallet.clone());
    let _json = JsonToken::new(account, wallet.clone());
    assert_eq!(Token::decimalsCall {}.abi_encode(), JsonToken::decimalsCall {}.abi_encode());
    assert_eq!(Token::decimalsCall::SELECTOR, [0x31, 0x3c, 0xe5, 0x67]);
    let _signed = wallet.with_signer(grpc::LocalSigner::from_slice(&[1; 32]).unwrap());
}

#[test]
fn stake_v2_transactions_share_core_types() {
    for (n, raw) in [
        freeze(1_000_000),
        unfreeze(1_000_000),
        delegate(Some(0)),
        delegate(None),
        delegate(Some(10)),
        reclaim(),
        withdraw(),
    ]
    .into_iter()
    .enumerate()
    {
        let id: http_sdk::primitives::TxId = raw.tx_id();
        let http: http_sdk::types::RawTransaction = raw;
        let op = http.details().unwrap().contracts[0].decode_operation().unwrap().unwrap();
        assert_eq!(op.owner_address(), owner());
        assert_eq!(id, http.tx_id());
        match (n, op) {
            (0, Decoded::FreezeBalanceV2(c)) => assert_eq!(c.frozen_balance.as_sun(), 1_000_000),
            (1, Decoded::UnfreezeBalanceV2(c)) => {
                assert_eq!(c.unfreeze_balance.as_sun(), 1_000_000)
            }
            (2..=4, Decoded::DelegateResource(c)) => {
                assert_eq!(c.lock_period, [Some(0), None, Some(10)][n - 2]);
                assert_eq!(c.receiver_address, receiver());
                assert_eq!(c.resource, grpc::ResourceCode::Energy);
            }
            (5, Decoded::UnDelegateResource(c)) => assert_eq!(c.receiver_address, receiver()),
            (6, Decoded::WithdrawExpireUnfreeze(_)) => {}
            _ => panic!("unexpected decoded operation"),
        }
    }
}

#[tokio::test]
#[ignore = "requires mainnet SolidityNode HTTP and gRPC history"]
async fn live_mainnet_header() {
    let height = 79_100_000;
    let http = http_sdk::Client::mainnet().build().unwrap().solidity();
    let h = http.get_block_by_number(height).await.unwrap().unwrap();
    println!("Solidity HTTP {height} {:#x}", h.hash);
    let g = tokio::time::timeout(std::time::Duration::from_secs(25), async {
        let p = grpc::SolidityProvider::connect(grpc::TRONGRID_MAINNET_SOLIDITY).await.unwrap();
        p.get_block_by_number(height).await.unwrap().unwrap()
    })
    .await
    .unwrap();
    println!("Solidity gRPC {height} {:#x}", g.hash);
    assert_eq!(h, g);
}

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

#[tokio::test]
#[ignore = "requires mainnet SolidityNode HTTP and gRPC history"]
async fn live_mainnet_receipt() {
    let txid: grpc::primitives::TxId =
        "7af1d85a74e620f5abca87bb2a4700f75f46b6b0ab911985440ec3f9343552c6".parse().unwrap();
    let http = http_sdk::Client::mainnet().build().unwrap().solidity();
    let h: grpc::rpc::types::TransactionInfo =
        http.get_transaction_info(txid).await.unwrap().unwrap();
    let g: http_sdk::types::TransactionInfo =
        tokio::time::timeout(std::time::Duration::from_secs(25), async {
            let p = grpc::SolidityProvider::connect(grpc::TRONGRID_MAINNET_SOLIDITY).await.unwrap();
            p.get_transaction_info(txid).await.unwrap().unwrap()
        })
        .await
        .unwrap();
    assert_eq!(h.tx_id, txid);
    assert_eq!(h.block_number, 79_100_000);
    assert_eq!(h.confirmation(), http_sdk::types::ReceiptConfirmation::Solidified);
    assert!(h.is_success());
    assert_eq!(h, g);
}
