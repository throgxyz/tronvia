use tronvia::{
    Client, NILE,
    primitives::{Address, Trx},
    types::{ContractType, TransactionRequest, TransferContract},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let owner_address: Address = args.next().ok_or("provide a Nile sender")?.parse()?;
    let to_address: Address = args.next().ok_or("provide a Nile recipient")?.parse()?;
    let mut builder = Client::builder(NILE);
    if let Ok(key) = std::env::var("TRONVIA_API_KEY") {
        builder = builder.api_key(key);
    }
    let wallet = builder.build()?.wallet();
    let request =
        TransactionRequest::default().with_contract(ContractType::Transfer(TransferContract {
            owner_address,
            to_address,
            amount: Trx::from_sun(1_000_000)?,
        }));
    let raw = wallet.build_transaction(&request).await?;
    let estimate = wallet.preflight(&raw, 1).await?;
    println!("Estimated fees in sun: {}", estimate.total_burn.as_sun());
    println!("Balance shortfall in sun: {}", estimate.trx_balance_shortfall.as_sun());
    Ok(())
}
