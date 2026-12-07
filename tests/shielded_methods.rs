mod support;

use serde_json::json;
use tronvia::{Client, Error};

macro_rules! shielded {
    ($method:ident($($args:expr),*), $path:literal, $body:tt, $response:tt,
        $expected:expr, $($field:tt)+
    ) => {
        #[tokio::test]
        async fn $method() {
            let (url, server) = support::serve(1, |request| {
                assert_eq!(request.method, "POST");
                assert_eq!(request.target, concat!("/rpc/wallet/", $path));
                assert_eq!(request.body, json!($body));
                json!($response)
            }).await;
            let wallet = Client::builder(url).build().unwrap().wallet();
            assert_eq!(wallet.$method($($args),*).await.unwrap() $($field)+, $expected);
            server.await.unwrap();
        }
    };
}

shielded!(get_rcm(), "getrcm", {}, {"value":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(get_spending_key(), "getspendingkey", {}, {"value":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(get_ak_from_ask(&[1, 2]), "getakfromask", {"value":"0102"}, {"value":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(get_nk_from_nsk(&[3]), "getnkfromnsk", {"value":"03"}, {"value":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(get_diversifier(), "getdiversifier", {}, {"d":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(get_incoming_viewing_key(&[1], &[2]), "getincomingviewingkey", {"ak":"01","nk":"02"}, {"ivk":"aabb"}, [0xaa,0xbb], .as_ref());
shielded!(create_spend_auth_sig(&[1], &[2], &[3]), "createspendauthsig", {"ask":"01","tx_hash":"02","alpha":"03"}, {"value":"aabb"}, [0xaa,0xbb], .as_ref());

#[tokio::test]
async fn expands_a_spending_key_into_ask_nsk_and_ovk() {
    let (url, server) = support::serve(1, |request| {
        assert_eq!(request.target, "/rpc/wallet/getexpandedspendingkey");
        assert_eq!(request.body, json!({"value": "01"}));
        json!({"ask": "aa", "nsk": "bb", "ovk": "cc"})
    })
    .await;
    let key = Client::builder(url)
        .build()
        .unwrap()
        .wallet()
        .get_expanded_spending_key(&[1])
        .await
        .unwrap();
    assert_eq!(key.ask.as_ref(), [0xaa]);
    assert_eq!(key.nsk.as_ref(), [0xbb]);
    assert_eq!(key.ovk.as_ref(), [0xcc]);
    server.await.unwrap();
}

#[tokio::test]
async fn derives_a_payment_address_from_flat_ivk_and_diversifier() {
    let (url, server) = support::serve(1, |request| {
        assert_eq!(request.target, "/rpc/wallet/getzenpaymentaddress");
        assert_eq!(request.body, json!({"ivk": "01", "d": "02"}));
        json!({"d": {"d": "02"}, "pkD": "03", "payment_address": "ztron1example"})
    })
    .await;
    let address = Client::builder(url)
        .build()
        .unwrap()
        .wallet()
        .get_zen_payment_address(&[1], &[2])
        .await
        .unwrap();
    assert_eq!(address.diversifier.as_ref(), [0x02]);
    assert_eq!(address.pk_d.as_ref(), [0x03]);
    assert_eq!(address.payment_address, "ztron1example");
    server.await.unwrap();
}

#[tokio::test]
async fn reads_a_generated_shielded_address() {
    let (url, server) = support::serve(1, |request| {
        assert_eq!(request.target, "/rpc/wallet/getnewshieldedaddress");
        assert_eq!(request.body, json!({}));
        json!({
            "sk": "01", "ask": "02", "nsk": "03", "ovk": "04", "ak": "05", "nk": "06",
            "ivk": "07", "d": "08", "pkD": "09", "payment_address": "ztron1example"
        })
    })
    .await;
    let address =
        Client::builder(url).build().unwrap().wallet().get_new_shielded_address().await.unwrap();
    assert_eq!(address.sk.as_ref(), [0x01]);
    assert_eq!(address.pk_d.as_ref(), [0x09]);
    assert_eq!(address.payment_address, "ztron1example");
    server.await.unwrap();
}

#[tokio::test]
async fn rejects_missing_or_non_hex_shielded_bytes() {
    let mut responses = [json!({}), json!({"value":"not hex"})].into_iter();
    let (url, server) = support::serve(2, move |_| responses.next().unwrap()).await;
    let wallet = Client::builder(url).build().unwrap().wallet();
    assert!(matches!(wallet.get_rcm().await, Err(Error::Malformed(_))));
    assert!(matches!(wallet.get_rcm().await, Err(Error::Malformed(_))));
    server.await.unwrap();
}
