use std::{env, time::Duration};

use tron_primitives::{Address, B256, Bytes, Trc10Amount, Trx};
use tron_rpc_types::{
    ContractType, CreateSmartContract, ReceiptConfirmation, TransactionInfo, TransactionRequest,
    TransferContract, TriggerSmartContract,
};
use tron_signer::LocalSigner;
use tronvia::{Client, NILE, PendingTransaction, SigningWallet};

const NILE_GENESIS: &str = "0000000000000000d698d4192c56cb6be724a558448e2684802de4d6cd8690dc";
const DEPLOY_FEE_LIMIT_SUN: i64 = 20_000_000;
const CALL_FEE_LIMIT_SUN: i64 = 10_000_000;
const MIN_BALANCE_SUN: i64 = 35_000_000;

struct Nile {
    client: Client,
    alchemy_key: Option<String>,
}

impl Nile {
    fn connect() -> Self {
        let alchemy_key = env::var("ALCHEMY_API_KEY").ok().filter(|key| !key.is_empty());
        let builder = if let Some(key) = &alchemy_key {
            assert!(
                key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
                "ALCHEMY_API_KEY must be a single URL segment"
            );
            Client::builder(format!("https://tron-testnet.g.alchemy.com/v2/{key}"))
        } else {
            let builder = Client::builder(NILE);
            match env::var("TRONVIA_API_KEY") {
                Ok(key) if !key.is_empty() => builder.api_key(key),
                _ => builder,
            }
        };
        let client = builder
            .request_timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| panic!("could not initialize the Nile client"));
        Self { client, alchemy_key }
    }

    fn check<T>(&self, stage: &str, result: tronvia::Result<T>) -> T {
        result.unwrap_or_else(|error| {
            let message = error.to_string();
            let message = match &self.alchemy_key {
                Some(key) => message.replace(key.as_str(), "[redacted]"),
                None => message,
            };
            panic!("{stage} failed: {message}. Transaction ID: {:?}", error.tx_id());
        })
    }

    async fn funded_signer(&self, minimum_balance_sun: i64) -> (SigningWallet, Address) {
        let private_key = env::var("TRONVIA_E2E_PRIVATE_KEY")
            .expect("set TRONVIA_E2E_PRIVATE_KEY to a funded, disposable Nile account");
        let signer = LocalSigner::from_hex(&private_key)
            .unwrap_or_else(|_| panic!("invalid TRONVIA_E2E_PRIVATE_KEY"));
        let recipient = env::var("TRONVIA_E2E_RECIPIENT")
            .expect("set TRONVIA_E2E_RECIPIENT to a separate Nile account address")
            .parse::<Address>()
            .unwrap_or_else(|_| panic!("invalid TRONVIA_E2E_RECIPIENT"));
        let wallet = self.client.wallet();
        let genesis = self
            .check("Nile genesis check", wallet.get_block_by_number(0).await)
            .expect("endpoint did not return a genesis block");
        assert_eq!(genesis.hash, NILE_GENESIS.parse::<B256>().unwrap(), "expected Nile testnet");

        let owner = signer.address();
        if let Some(expected) = env::var_os("TRONVIA_NILE_SENDER_ADDRESS") {
            let expected = expected
                .to_str()
                .and_then(|address| address.parse::<Address>().ok())
                .expect("invalid TRONVIA_NILE_SENDER_ADDRESS");
            assert_eq!(owner, expected, "unexpected Nile sender");
        }
        assert_ne!(owner, recipient, "use a separate testnet recipient");
        let sender = self.check("read funded sender", wallet.get_account(owner).await);
        assert!(
            sender.balance().as_sun() >= minimum_balance_sun,
            "fund the sender with at least {minimum_balance_sun} Nile sun"
        );
        eprintln!("Nile genesis verified, sender balance {} sun", sender.balance().as_sun());
        (wallet.with_signer(signer), recipient)
    }

    async fn confirm(&self, label: &str, pending: PendingTransaction) -> TransactionInfo {
        let id = pending.tx_id();
        eprintln!("{label} broadcast on Nile: {id}");
        let receipt = self.check(
            label,
            pending
                .with_timeout(Duration::from_secs(120))
                .get_solidified_receipt(&self.client.solidity())
                .await,
        );
        assert_eq!(receipt.tx_id, id, "{label}");
        assert_eq!(receipt.confirmation(), ReceiptConfirmation::Solidified, "{label}");
        assert!(
            receipt.is_success(),
            "{label} failed on-chain: {id}, status {:?}, TVM {:?}",
            receipt.status(),
            receipt.vm_status(),
        );
        let included = self
            .check(label, self.client.wallet().get_transaction_by_id(id).await)
            .expect("solidified transaction missing from FullNode");
        assert_eq!(included.tx_id(), id, "{label}");
        eprintln!(
            "{label} solidified: energy {}, fee {} sun",
            receipt.energy_usage_total(),
            receipt.fee.as_sun()
        );
        receipt
    }
}

#[tokio::test]
#[ignore = "spends Nile testnet TRX using TRONVIA_E2E_PRIVATE_KEY and TRONVIA_E2E_RECIPIENT"]
async fn nile_builds_signs_broadcasts_and_confirms_trx_and_contract_calls() {
    let nile = Nile::connect();
    let (signing, recipient) = nile.funded_signer(MIN_BALANCE_SUN).await;
    let wallet = signing.wallet();
    let owner = signing.signer_address();
    let before = nile.check("read recipient", wallet.get_account(recipient).await);
    let before = before.balance();
    let amount = Trx::from_sun(1_000).unwrap();
    let transfer =
        TransactionRequest::default().with_contract(ContractType::Transfer(TransferContract {
            owner_address: owner,
            to_address: recipient,
            amount,
        }));
    let pending = nile.check("send TRX", signing.send_transaction(transfer).await);
    nile.confirm("TRX transfer", pending).await;
    let after = nile.check("read recipient after transfer", wallet.get_account(recipient).await);
    let after = after.active_balance().expect("transfer should activate the recipient");
    assert!(after.as_sun() >= before.as_sun() + amount.as_sun());

    // The fixture stores 42 in slot zero and returns it as a 32-byte TVM word.
    // The 12-byte init program copies and returns the 15-byte runtime.
    let bytecode =
        Bytes::from(hex::decode("600f600c600039600f6000f3602a600055602a60005260206000f3").unwrap());
    let deployment = TransactionRequest::default()
        .with_contract(ContractType::CreateSmartContract(CreateSmartContract {
            owner_address: owner,
            bytecode,
            abi: Default::default(),
            call_value: Trx::ZERO,
            consume_user_resource_percent: 100,
            origin_energy_limit: 10_000_000,
            name: "TronviaNileFixture".into(),
        }))
        .with_fee_limit(Trx::from_sun(DEPLOY_FEE_LIMIT_SUN).unwrap());
    let pending = nile.check("send fixture deployment", signing.send_transaction(deployment).await);
    let deployed = nile.confirm("fixture deployment", pending).await;
    let contract = deployed.contract_address.expect("deployment receipt should contain an address");
    let call = TransactionRequest::default().with_contract(ContractType::TriggerSmartContract(
        TriggerSmartContract {
            owner_address: owner,
            contract_address: contract,
            call_value: Trx::ZERO,
            data: Bytes::from_static(&[0x01, 0x02, 0x03, 0x04]),
            call_token_value: Trc10Amount::ZERO,
            token_id: 0,
        },
    ));
    let estimated =
        nile.check("automatic fixture fee", signing.build_transaction(call.clone()).await);
    let limit = estimated.details().unwrap().fee_limit;
    assert!((1..=CALL_FEE_LIMIT_SUN).contains(&limit.as_sun()), "unexpected fee cap {limit:?}");
    let quote = nile.check("fixture preflight", wallet.preflight(&estimated, 1).await);
    eprintln!(
        "fixture estimated energy {}, automatic cap {} sun",
        quote.energy_required,
        limit.as_sun()
    );
    let call = call.with_fee_limit(limit);
    let pending = nile.check("send fixture call", signing.send_transaction(call).await);
    let called = nile.confirm("fixture call", pending).await;
    assert_eq!(called.energy_usage_total() as u64, quote.energy_required, "fixed fixture energy");
    let mut word = [0; 32];
    word[31] = 42;
    assert_eq!(called.return_data.first().map(|data| data.as_ref()), Some(word.as_slice()));
}

#[cfg(feature = "contracts")]
#[tokio::test]
#[ignore = "deploys and transfers a TRC-20 fixture on Nile using a funded test signer"]
async fn nile_trc20_deploy_transfer_and_read_solidified_balances() {
    use tron_contract::{Trc20Ext as _, event::decode_logs, trc20::ITRC20};
    use tron_primitives::U256;

    const TRC20_DEPLOY_LIMIT: i64 = 100_000_000;
    const TRC20_TRANSFER_LIMIT: i64 = 50_000_000;
    let nile = Nile::connect();
    let (signing, recipient) = nile.funded_signer(TRC20_DEPLOY_LIMIT + TRC20_TRANSFER_LIMIT).await;
    let owner = signing.signer_address();
    // Rebuild with solc 0.8.35, Shanghai EVM and optimizer runs 200.
    let bytecode =
        Bytes::from(hex::decode(include_str!("fixtures/LocalToken.hex").trim()).unwrap());
    let request = TransactionRequest::default()
        .with_contract(ContractType::CreateSmartContract(CreateSmartContract {
            owner_address: owner,
            bytecode,
            abi: Default::default(),
            call_value: Trx::ZERO,
            consume_user_resource_percent: 100,
            origin_energy_limit: 10_000_000,
            name: "TronviaNileToken".into(),
        }))
        .with_fee_limit(Trx::from_sun(TRC20_DEPLOY_LIMIT).unwrap());
    let deployment = nile.check("send TRC-20 deployment", signing.send_transaction(request).await);
    let deployment = nile.confirm("TRC-20 deployment", deployment).await;
    let address = deployment.contract_address.expect("TRC-20 deployment has no contract address");
    eprintln!("Nile TRC-20 fixture address: {address}");

    let solidity = nile.client.solidity();
    let token = solidity.trc20(address).caller(owner);
    let balance = token.balance_of(owner).await.unwrap();
    assert_eq!(balance, U256::from(1_000_000_000_000u64));
    assert_eq!(token.balance_of(recipient).await.unwrap(), U256::ZERO);
    assert_eq!(token.decimals().await.unwrap(), 6);

    let amount = U256::from(25_000_000);
    let pending = signing
        .trc20(address)
        .transfer_call(recipient, amount)
        .fee_limit(Trx::from_sun(TRC20_TRANSFER_LIMIT).unwrap())
        .send()
        .await
        .unwrap();
    let receipt = nile.confirm("TRC-20 transfer", pending).await;
    assert_eq!(token.balance_of(owner).await.unwrap(), balance - amount);
    assert_eq!(token.balance_of(recipient).await.unwrap(), amount);
    let events =
        decode_logs::<ITRC20::Transfer>(&receipt.logs).collect::<Result<Vec<_>, _>>().unwrap();
    let [event] = events.as_slice() else {
        panic!("expected one Transfer event");
    };
    assert_eq!(receipt.logs[0].address, address);
    assert_eq!(event.from.as_slice(), owner.as_evm_bytes());
    assert_eq!(event.to.as_slice(), recipient.as_evm_bytes());
    assert_eq!(event.value, amount);
}
