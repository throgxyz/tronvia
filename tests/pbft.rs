mod support;

use serde_json::json;
use support::serve;
use tron_primitives::{Address, Trx};
use tronvia::Client;

#[tokio::test]
async fn pbft_reads_use_the_walletpbft_namespace() {
    let account = Address::from_evm_bytes([1; 20]);
    let (url, server) = serve(1, move |request| {
        assert_eq!(request.target, "/rpc/walletpbft/getaccount");
        assert_eq!(request.body["address"], account.to_hex());
        json!({"address": hex::encode(account.as_bytes()), "balance": 8})
    })
    .await;
    let pbft = Client::builder(url).build().unwrap().pbft();
    let account = pbft.get_account(account).await.unwrap();
    assert_eq!(account.balance(), Trx::from_sun(8).unwrap());
    server.await.unwrap();
}
