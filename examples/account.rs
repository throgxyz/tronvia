use tronvia::{Address, Client, TRONGRID_NILE};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder(TRONGRID_NILE)
        .maybe_api_key(std::env::var("TRONVIA_API_KEY").ok())
        .build()?;

    let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;
    let block = client.wallet().get_now_block().await?;
    let account = client.solidity().get_account(address).await?;
    println!("Latest block: {}", block.number);
    println!("Solidified account: {account:?}");
    Ok(())
}
