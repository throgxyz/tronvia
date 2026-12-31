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

// The driver runs live checks serially. Space out pairs of public requests
// without changing either SDK's retry policy or hiding endpoint errors.
async fn pace_public_reads() {
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
}

#[tokio::test]
#[ignore = "requires mainnet SolidityNode HTTP and gRPC history"]
async fn live_mainnet_header() {
    pace_public_reads().await;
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
    pace_public_reads().await;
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

#[path = "dual-node.rs"]
mod node;

#[test]
fn network_aliases() {
    assert_eq!(http_sdk::TRONGRID_NILE, http_sdk::NILE);
    assert_eq!(http_sdk::TRONGRID_MAINNET, http_sdk::MAINNET);
    assert_eq!(http_sdk::TRONGRID_SHASTA, http_sdk::SHASTA);
    assert_ne!(http_sdk::TRONGRID_NILE, grpc::TRONGRID_NILE);
}

#[tokio::test]
#[ignore = "requires mainnet HTTP and gRPC FullNodes"]
async fn live_mainnet_memo_fee() {
    pace_public_reads().await;
    use grpc::TronProvider as _;
    let http = http_sdk::Client::mainnet().build().unwrap().wallet();
    let grpc = grpc::ProviderBuilder::new().connect_grpc(grpc::TRONGRID_MAINNET).await.unwrap();
    assert_eq!(http.get_memo_fee().await.unwrap(), grpc.get_memo_fee().await.unwrap());
}

use grpc::TronProvider as _;
use node::{Snapshot, clients};

#[tokio::test]
async fn block_identity_and_batch_boundaries() {
    for (heights, valid) in [
        (&[7, 8][..], true),
        (&[7], true),
        (&[7, 7], false),
        (&[8, 7], false),
        (&[7, 9], false),
        (&[7, 8, 9], false),
    ] {
        let (http, grpc) = clients(Snapshot { heights, ..Default::default() }).await;
        let h = http.get_blocks_by_range(7, 9).await;
        let g = grpc.get_blocks_by_range(7, 9).await;
        if valid {
            let h = h.unwrap();
            assert_eq!(h.iter().map(|b| b.number).collect::<Vec<_>>(), heights);
            assert_eq!(h, g.unwrap());
        } else {
            assert!(matches!(h, Err(http_sdk::Error::Malformed(_))));
            assert!(g.unwrap_err().as_transport_err().unwrap().is_malformed());
        }
        if heights[0] == 8 {
            assert!(http.get_block_by_number(7).await.is_err());
            assert!(grpc.get_block_by_number(7).await.is_err());
        }
        assert!(http.get_blocks_by_range(7, 7).await.unwrap().is_empty());
        assert!(grpc.get_blocks_by_range(7, 7).await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn rewards_use_checked_amounts() {
    for reward in [-1, 0, 1_000_000] {
        let (http, grpc) = clients(Snapshot { reward, ..Default::default() }).await;
        let h = http.reward(owner()).await;
        let g = grpc.get_reward(owner()).await;
        let raw = grpc.get_reward_info(owner()).await;
        if reward < 0 {
            assert!(matches!(h, Err(http_sdk::Error::Malformed(_))));
            assert!(g.unwrap_err().as_transport_err().unwrap().is_malformed());
            assert!(raw.unwrap_err().as_transport_err().unwrap().is_malformed());
        } else {
            assert_eq!(h.unwrap().as_sun(), reward);
            assert_eq!(g.unwrap().as_sun(), reward);
            assert_eq!(raw.unwrap(), reward as u64);
        }
    }
}

#[tokio::test]
async fn mismatched_contract_is_rejected() {
    let (http, grpc) = clients(Snapshot { wrong_contract: true, ..Default::default() }).await;
    assert!(matches!(http.get_contract_info(receiver()).await, Err(http_sdk::Error::Malformed(_))));
    assert!(
        grpc.get_contract_info(receiver())
            .await
            .unwrap_err()
            .as_transport_err()
            .unwrap()
            .is_malformed()
    );
    assert!(
        grpc.find_contract_info(receiver())
            .await
            .unwrap_err()
            .as_transport_err()
            .unwrap()
            .is_malformed()
    );
}

#[tokio::test]
async fn broadcast_outcomes_keep_the_same_id() {
    use grpc::{TronSignerSync as _, rpc::types::SignedTransaction};
    use proto::r#return::ResponseCode::{DupTransactionError, Sigerror};
    let signer = grpc::LocalSigner::from_slice(&[1; 32]).unwrap();
    let raw = transaction(
        ContractType::TransferContract,
        proto::TransferContract {
            owner_address: signer.address().as_bytes().to_vec(),
            to_address: receiver().as_bytes().to_vec(),
            amount: 7,
        },
    );
    let id = raw.tx_id();
    let signed = SignedTransaction::new(raw, vec![signer.sign_hash_sync(&id).unwrap()]).unwrap();
    for (code, expected) in [(DupTransactionError, Some(id)), (Sigerror, None)] {
        let (http, grpc) = clients(Snapshot { broadcast: Some(code), ..Default::default() }).await;
        let h = http.broadcast(&signed).await.unwrap_err();
        let g = grpc.broadcast(signed.clone()).await.err().unwrap();
        assert_eq!(h.tx_id(), expected);
        assert_eq!(g.tx_id(), expected);
        assert_eq!(matches!(h, http_sdk::Error::NodeError(_)), code == Sigerror);
        assert_eq!(g.is_node_error(), code == Sigerror);
    }
}

#[tokio::test]
async fn failed_execution_retains_receipt() {
    use grpc::providers::{PendingTransaction, PendingTransactionError};
    let (http, grpc) = clients(Snapshot::default()).await;
    let id = grpc::TxId::from([7; 32]);
    let h = http_sdk::PendingTransaction::new(http, id).require_success().get_receipt().await;
    let g = PendingTransaction::new(grpc.root().clone(), id).require_success().get_receipt().await;
    let Err(http_sdk::Error::Reverted(h)) = h else { panic!("{h:?}") };
    let Err(PendingTransactionError::Reverted(g)) = g else { panic!("{g:?}") };
    assert_eq!((h.tx_id, g.tx_id), (id, id));
    assert_eq!((h.block_number, g.block_number), (12, 12));
}

#[tokio::test]
async fn explicit_delegation_versions_and_legacy_routes() {
    let (http, grpc) = clients(Snapshot::default()).await;
    fn check(rows: Vec<http_sdk::types::DelegatedResource>, amount: i64) {
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].from, rows[0].to), (owner(), receiver()));
        assert_eq!(rows[0].energy_amount.as_sun(), amount);
    }
    check(http.get_delegated_resource_v1(owner(), receiver()).await.unwrap(), 2_000_000);
    check(http.get_delegated_resource_v2(owner(), receiver()).await.unwrap(), 1_000_000);
    check(http.get_delegated_resource(owner(), receiver()).await.unwrap(), 2_000_000);
    check(grpc.get_delegated_resource_v1(owner(), receiver()).await.unwrap(), 2_000_000);
    check(grpc.get_delegated_resource_v2(owner(), receiver()).await.unwrap(), 1_000_000);
    check(grpc.get_delegated_resource(owner(), receiver()).await.unwrap(), 1_000_000);
}

#[tokio::test]
async fn nine_preflight_quotes_on_the_same_snapshot() {
    let (http, grpc) = clients(Snapshot::default()).await;
    let from = owner().as_bytes().to_vec();
    let to = Address::from_evm_bytes([3; 20]).as_bytes().to_vec();
    let transfers = [
        transaction(
            ContractType::TransferContract,
            proto::TransferContract {
                owner_address: from.clone(),
                to_address: to.clone(),
                amount: 7,
            },
        ),
        transaction(
            ContractType::TransferAssetContract,
            proto::TransferAssetContract {
                owner_address: from.clone(),
                to_address: to.clone(),
                asset_name: b"1000001".to_vec(),
                amount: 7,
            },
        ),
        transaction(
            ContractType::AccountCreateContract,
            proto::AccountCreateContract {
                owner_address: from.clone(),
                account_address: to,
                r#type: 0,
            },
        ),
        transaction(
            ContractType::TriggerSmartContract,
            proto::TriggerSmartContract {
                owner_address: from,
                contract_address: receiver().as_bytes().to_vec(),
                ..Default::default()
            },
        ),
        freeze(1_000_000),
        unfreeze(1_000_000),
        delegate(None),
        reclaim(),
        withdraw(),
    ];
    for (index, tx) in transfers.iter().enumerate() {
        for count in [1, 3] {
            let h = http
                .preflight(tx, count)
                .await
                .unwrap_or_else(|e| panic!("HTTP case {index}: {e}"));
            let g = grpc
                .preflight(tx, count)
                .await
                .unwrap_or_else(|e| panic!("gRPC case {index}: {e}"));
            assert_eq!(h.multi_sign_fee.as_sun(), if count == 1 { 0 } else { 1_000_000 });
            assert_eq!(h.activates_recipient, index < 3);
            macro_rules! compare {
                ($($field:ident),*) => {$(assert_eq!(h.$field,g.$field,"case {index} {}",stringify!($field));)*};
            }
            compare!(
                activates_recipient,
                bandwidth_required,
                bandwidth_shortfall,
                energy_required,
                deployer_energy_contribution,
                caller_energy_required,
                energy_shortfall,
                relies_on_free_bandwidth,
                bandwidth_fee,
                energy_fee,
                activation_fee,
                memo_fee,
                multi_sign_fee,
                total_burn,
                trx_balance_shortfall,
                total_burn_without_free_bandwidth,
                trx_balance_shortfall_without_free_bandwidth,
                fee_limit_exceeded
            );
        }
    }
    for (tx, count) in [(freeze(1_000_000), 0), (freeze(999_999), 1), (unfreeze(1_000_001), 1)] {
        assert!(matches!(http.preflight(&tx, count).await, Err(http_sdk::Error::InvalidInput(_))));
        assert!(grpc.preflight(&tx, count).await.unwrap_err().is_local_usage_error());
    }
}
