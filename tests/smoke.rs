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
