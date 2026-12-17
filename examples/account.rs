use tronvia::{Client, NILE, primitives::Address};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = Client::builder(NILE);
    if let Ok(key) = std::env::var("TRONVIA_API_KEY") {
        builder = builder.api_key(key);
    }
    let client = builder.build()?;

    let address: Address = "TUoHaVjx7n5xz8LwPRDckgFrDWhMhuSuJM".parse()?;
    let block = client.wallet().get_now_block().await?;
    let account = client.solidity().get_account(address).await?;
    println!("Latest block: {}", block.number);
    println!("Solidified account: {account:?}");
    Ok(())
}
