mod support;

use std::time::Duration;

use futures::TryStreamExt;
use serde_json::json;
use tron_primitives::{Address, TxId};
use tronvia::{
    Client, Error,
    indexer::{
        AccountQuery, ContractTransactionQuery, IndexedEventQuery, TransactionQuery, TronGridClient,
    },
};

fn address() -> Address {
    Address::from_evm_bytes([4; 20])
}

async fn pagination_fixture(path: String) -> (TronGridClient, tokio::task::JoinHandle<()>) {
    let mut fingerprints = ["start+/=", "next+/="].into_iter();
    let (url, server) = support::serve(2, move |request| {
        assert_eq!(request.method, "GET");
        assert!(request.headers.contains("tron-pro-api-key: test-key\r\n"));
        let url = reqwest::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(url.path(), path);
        assert_eq!(query["only_confirmed"], "true");
        assert_eq!(query["limit"], "7");
        let fingerprint = fingerprints.next().unwrap();
        assert_eq!(query["fingerprint"], fingerprint);
        if fingerprint == "start+/=" {
            json!({"success":true,"data":[],"meta":{"fingerprint":"next+/="}})
        } else {
            json!({"success":true,"data":[]})
        }
    })
    .await;
    let client = Client::builder(url)
        .api_key("test-key")
        .request_timeout(Duration::from_secs(3))
        .build()
        .unwrap()
        .indexer();
    (client, server)
}

macro_rules! pagination {
    ($method:ident, $subject:expr, $query:ident, $path:expr) => {
        #[tokio::test]
        async fn $method() {
            let (client, server) = pagination_fixture($path).await;
            let mut query = $query::default();
            query.fingerprint = Some("start+/=".into());
            query.only_confirmed = Some(true);
            query.limit = Some(7);
            let pages: Vec<_> = client.$method($subject, query).try_collect().await.unwrap();
            assert_eq!(pages.len(), 2);
            assert!(pages.iter().all(|page| page.records.is_empty()));
            assert_eq!(pages[0].next_fingerprint.as_deref(), Some("next+/="));
            assert_eq!(pages[1].next_fingerprint, None);
            server.await.unwrap();
        }
    };
}

pagination!(
    account_transaction_pages,
    address(),
    TransactionQuery,
    format!("/rpc/v1/accounts/{}/transactions", address())
);
pagination!(
    contract_transaction_pages,
    address(),
    ContractTransactionQuery,
    format!("/rpc/v1/contracts/{}/transactions", address())
);
pagination!(
    transaction_event_pages,
    TxId::from([7; 32]),
    IndexedEventQuery,
    format!("/rpc/v1/transactions/{}/events", hex::encode([7; 32]))
);
pagination!(block_event_pages, 42, IndexedEventQuery, "/rpc/v1/blocks/42/events".into());

#[tokio::test]
async fn rejects_repeated_pagination_fingerprints() {
    let (url, server) = support::serve(2, |request| {
        assert!(request.target.contains("/v1/blocks/42/events"));
        json!({"success":true,"data":[],"meta":{"fingerprint":"repeat"}})
    })
    .await;
    let stream = Client::builder(url)
        .build()
        .unwrap()
        .indexer()
        .block_event_pages(42, IndexedEventQuery::default());
    futures::pin_mut!(stream);
    assert_eq!(
        stream.try_next().await.unwrap().unwrap().next_fingerprint.as_deref(),
        Some("repeat")
    );
    assert!(
        matches!(stream.try_next().await, Err(Error::Malformed(message)) if message.contains("repeated"))
    );
    server.await.unwrap();
}

#[test]
fn validates_client_configuration_without_network() {
    assert!(Client::mainnet().build().is_ok());
    for invalid in ["invalid\nheader", "", "has space", "密钥"] {
        assert!(matches!(Client::mainnet().api_key(invalid).build(), Err(Error::InvalidInput(_))));
    }
    for url in [
        "file:///tmp/example",
        "http://user@localhost",
        "http://localhost/?q=1",
        "http://localhost/#x",
    ] {
        assert!(matches!(Client::builder(url).build(), Err(Error::InvalidInput(_))), "{url}");
    }
}

#[tokio::test]
async fn retries_transient_gets_and_returns_failed_posts_once() {
    let mut count = 0;
    let (url, server) = support::serve_responses(3, move |request| {
        assert!(request.headers.contains("tron-pro-api-key: test-key\r\n"));
        count += 1;
        match count {
            1 | 2 => {
                assert_eq!(request.method, "GET");
                assert_eq!(request.target, "/rpc/wallet/totaltransaction");
                if count == 1 { (503, json!({})) } else { (200, json!({"num":12})) }
            }
            3 => {
                assert_eq!(request.method, "POST");
                assert_eq!(request.target, "/rpc/wallet/getaccount");
                (503, json!({}))
            }
            _ => unreachable!(),
        }
    })
    .await;
    let wallet = Client::builder(url)
        .api_key("test-key")
        .connect_timeout(Duration::from_secs(2))
        .request_timeout(Duration::from_secs(3))
        .read_retries(1)
        .build()
        .unwrap()
        .wallet();
    assert_eq!(wallet.total_transaction().await.unwrap(), 12);
    let error = wallet.get_account(address()).await.unwrap_err();
    assert_eq!(error.status_code(), Some(reqwest::StatusCode::SERVICE_UNAVAILABLE));
    assert!(error.is_retryable());
    assert_eq!(error.tx_id(), None);
    server.await.unwrap();
}

#[tokio::test]
async fn does_not_retry_permanent_indexer_errors() {
    let (url, server) = support::serve_responses(1, |_| (401, json!({}))).await;
    let indexer = Client::builder(url).read_retries(2).build().unwrap().indexer();
    let error = indexer.account(address(), &AccountQuery::default()).await.unwrap_err();
    assert_eq!(error.status_code(), Some(reqwest::StatusCode::UNAUTHORIZED));
    assert!(!error.is_retryable());
    server.await.unwrap();
}

#[tokio::test]
async fn configured_request_timeouts_are_applied_to_node_and_indexer_reads() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/rpc", listener.local_addr().unwrap());
    let timeout = Duration::from_millis(100);
    let wallet = Client::builder(url.clone()).request_timeout(timeout).build().unwrap().wallet();
    let indexer = Client::builder(url).request_timeout(timeout).build().unwrap().indexer();

    assert!(
        matches!(wallet.get_account(address()).await, Err(Error::Request(e)) if e.is_timeout())
    );
    assert!(matches!(indexer.account(address(), &AccountQuery::default()).await,
        Err(Error::Request(e)) if e.is_timeout()));
    drop(listener);
}

#[test]
fn reexported_bandwidth_estimator_accounts_for_signatures() {
    use tronvia::estimate_bandwidth_from_raw_data_hex;

    let unsigned = estimate_bandwidth_from_raw_data_hex("aabb", 0).unwrap();
    let signed = estimate_bandwidth_from_raw_data_hex("0xaabb", 1).unwrap();
    assert_eq!(signed - unsigned, 67);
    assert!(estimate_bandwidth_from_raw_data_hex("not hex", 1).is_err());
}

#[test]
fn trongrid_endpoints_keep_the_original_names_and_urls() {
    use tronvia::{MAINNET, NILE, SHASTA, TRONGRID_MAINNET, TRONGRID_NILE, TRONGRID_SHASTA};

    assert_eq!([MAINNET, NILE, SHASTA], [TRONGRID_MAINNET, TRONGRID_NILE, TRONGRID_SHASTA]);
    assert_eq!(TRONGRID_MAINNET, "https://api.trongrid.io");
    assert_eq!(TRONGRID_NILE, "https://nile.trongrid.io");
    assert_eq!(TRONGRID_SHASTA, "https://api.shasta.trongrid.io");
}

#[tokio::test]
async fn optional_api_key_only_replaces_a_key_when_present() {
    for (key, expected) in [(None, "original"), (Some("new"), "new")] {
        let (url, server) = support::serve(1, move |request| {
            assert!(request.headers.contains(&format!("tron-pro-api-key: {expected}\r\n")));
            json!({"num":12})
        })
        .await;
        let client = Client::builder(url)
            .api_key("original")
            .maybe_api_key(key)
            .connect_timeout(Duration::from_secs(1))
            .request_timeout(Duration::from_secs(3))
            .read_retries(1)
            .build()
            .unwrap();
        assert_eq!(client.wallet().total_transaction().await.unwrap(), 12);
        server.await.unwrap();
    }
}
