use std::time::Duration;

use tronvia::{Client, NILE, SHASTA, indexer::Trc20BalanceQuery, primitives::Address};

fn client(endpoint: &str) -> Client {
    let mut builder = Client::builder(endpoint).request_timeout(Duration::from_secs(8));
    if let Ok(key) = std::env::var("TRONVIA_API_KEY") {
        builder = builder.api_key(key);
    }
    builder.build().unwrap()
}

#[tokio::test]
#[ignore = "requires a public Nile HTTP endpoint"]
async fn nile_reads_node_state() {
    let node = client(NILE).wallet();
    assert!(node.get_now_block().await.unwrap().number > 0);
    assert!(!node.get_energy_prices().await.unwrap().points.is_empty());
}

#[tokio::test]
#[ignore = "requires public Shasta FullNode, SolidityNode, and TronGrid v1 endpoints"]
async fn shasta_reads_solidified_receipt_and_indexed_balances() {
    let client = client(SHASTA);
    let id = "3f46a258eaf1f465b249a7ffa587e6627bef95a0f7f047dea98b7525e0781f11".parse().unwrap();
    let receipt = client.solidity().get_transaction_info(id).await.unwrap().unwrap();
    assert_eq!(receipt.tx_id, id);
    assert!(receipt.is_success());
    assert_eq!(client.wallet().get_transaction_by_id(id).await.unwrap().unwrap().tx_id(), id);

    let account: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse().unwrap();
    let contract: Address = "TG3XXyExBkPp9nzdajDZsozEu4BkaSJozs".parse().unwrap();
    let mut query = Trc20BalanceQuery::default();
    query.contract_address = Some(contract);
    let balances = client.indexer().trc20_balances(account, &query).await.unwrap();
    assert!(!balances.records.is_empty());
}

#[cfg(feature = "jsonrpc")]
#[tokio::test]
#[ignore = "requires Nile JSON-RPC history"]
async fn nile_rpc_transaction_and_receipts() {
    use tronvia::jsonrpc::BlockSelector;
    let rpc = Client::builder(NILE).request_timeout(Duration::from_secs(15)).build().unwrap().rpc();
    let id = "914bd30e70eddffff78f52200ecf0f33ed11728814a0eb20065a567739497f8f".parse().unwrap();
    let tx = rpc.get_transaction_by_hash(id).await.unwrap().unwrap();
    let receipt = rpc.get_transaction_receipt(id).await.unwrap().unwrap();
    assert_eq!(tx.block_hash, receipt.block_hash);
    assert_eq!(tx.transaction_index, receipt.transaction_index);
    assert!(receipt.success);
    let block =
        rpc.get_block_receipts(BlockSelector::Number(tx.block_number)).await.unwrap().unwrap();
    assert!(block.iter().any(|r| r.transaction_hash == id && r.logs == receipt.logs));
}

#[cfg(feature = "jsonrpc")]
#[tokio::test]
#[ignore = "requires Nile JSON-RPC and historical balance lookup"]
async fn nile_sync_and_balance_trace() {
    let client = Client::builder(NILE).request_timeout(Duration::from_secs(15)).build().unwrap();
    client.rpc().syncing().await.unwrap();
    let hash = "00000000046a005b3c74b017b419a96c63dc003c33ecf5382b564d85a79a00d1".parse().unwrap();
    let trace = client.wallet().get_block_balance(74_055_771, hash).await.unwrap();
    assert_eq!(trace.timestamp_ms, 1_798_721_442_000);
    assert!(trace.transactions.iter().flat_map(|t| &t.operations).any(|op| op.amount_sun < 0));
}

#[tokio::test]
#[ignore = "requires mainnet SolidityNode transaction history"]
async fn mainnet_unfreeze_bandwidth_matches_receipts() {
    use tronvia::{MAINNET, primitives::ResourceCode, types::ContractType};
    let node = client(MAINNET).solidity();
    for (id, height, resource, amount, bandwidth) in [
        (
            "7af1d85a74e620f5abca87bb2a4700f75f46b6b0ab911985440ec3f9343552c6",
            79_100_000,
            ResourceCode::Bandwidth,
            1_000_000_000,
            254,
        ),
        (
            "1532ef6963b7c31aac534e9994d425725d76d93c9f8edf20cb5ed70cba9f027e",
            79_100_034,
            ResourceCode::Energy,
            13_000_000,
            255,
        ),
    ] {
        let id = id.parse().unwrap();
        let tx = node.get_transaction_by_id(id).await.unwrap().unwrap();
        let Some(ContractType::UnfreezeBalanceV2(op)) =
            tx.details().unwrap().contracts[0].decode_operation().unwrap()
        else {
            panic!("expected Stake 2.0 unfreeze");
        };
        assert_eq!(op.resource, resource);
        assert_eq!(op.unfreeze_balance.as_sun(), amount);
        assert_eq!(tx.estimate_bandwidth(), bandwidth);
        let info = node.get_transaction_info(id).await.unwrap().unwrap();
        assert!(info.is_success());
        assert_eq!(info.block_number, height);
        assert_eq!(info.net_usage(), bandwidth as i64);
        assert_eq!(info.fee.as_sun(), 0);
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
