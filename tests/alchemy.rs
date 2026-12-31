use std::time::Duration;

use tronvia::{Client, MAINNET, NILE, primitives::B256, types::ReceiptConfirmation};

async fn check_network(network: &str, reference: &str, genesis: &str, transaction: &str) {
    let key = std::env::var("ALCHEMY_API_KEY").expect("set ALCHEMY_API_KEY");
    assert!(
        !key.is_empty()
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    );
    let client = Client::builder(format!("https://tron-{network}.g.alchemy.com/v2/{key}"))
        .request_timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| panic!("failed to build Alchemy client"));
    let redact = |err: tronvia::Error| err.to_string().replace(&key, "[redacted]");
    let wallet = client.wallet();
    let origin = wallet.get_block_by_number(0).await.map_err(redact).unwrap().unwrap();
    assert_eq!(origin.hash, genesis.parse::<B256>().unwrap());
    let tip = wallet.get_now_block().await.map_err(redact).unwrap();
    assert!(tip.number > 0);
    eprintln!("{network} height {}", tip.number);
    let block = wallet.get_block_by_id(tip.hash).await.map_err(redact).unwrap().unwrap();
    assert_eq!(block.number, tip.number);
    assert_eq!(block.hash, tip.hash);

    let id = transaction.parse().unwrap();
    let tx = wallet.get_transaction_by_id(id).await.map_err(redact).unwrap().unwrap();
    assert_eq!(tx.tx_id(), id);
    let receipt = wallet.get_transaction_info(id).await.map_err(redact).unwrap().unwrap();
    assert_eq!(receipt.tx_id, id);
    assert!(receipt.is_success());
    let confirmed =
        client.solidity().get_transaction_info(id).await.map_err(redact).unwrap().unwrap();
    assert_eq!(confirmed.tx_id, id);
    assert_eq!(confirmed.block_number, receipt.block_number);
    assert_eq!(confirmed.fee, receipt.fee);
    assert!(confirmed.is_success());
    assert_eq!(receipt.confirmation(), ReceiptConfirmation::Included);
    assert_eq!(confirmed.confirmation(), ReceiptConfirmation::Solidified);

    // Compare the same historical height. Independent gateways can have different tips.
    let height = confirmed.block_number;
    let historical = wallet.get_block_by_number(height).await.map_err(redact).unwrap().unwrap();
    let mut grid = Client::builder(reference).request_timeout(Duration::from_secs(15));
    if let Ok(token) = std::env::var("TRONVIA_API_KEY") {
        grid = grid.api_key(token);
    }
    let grid = grid.build().unwrap();
    let expected = grid.wallet().get_block_by_number(height).await.unwrap().unwrap();
    assert_eq!(historical, expected);
}

#[tokio::test]
#[ignore = "requires ALCHEMY_API_KEY and mainnet history"]
async fn mainnet_reads() {
    check_network(
        "mainnet",
        MAINNET,
        "00000000000000001ebf88508a03865c71d452e25f4d51194196a1d22b6653dc",
        "7af1d85a74e620f5abca87bb2a4700f75f46b6b0ab911985440ec3f9343552c6",
    )
    .await;
}

#[tokio::test]
#[ignore = "requires ALCHEMY_API_KEY and Nile history"]
async fn nile_reads() {
    check_network(
        "testnet",
        NILE,
        "0000000000000000d698d4192c56cb6be724a558448e2684802de4d6cd8690dc",
        "914bd30e70eddffff78f52200ecf0f33ed11728814a0eb20065a567739497f8f",
    )
    .await;
}
