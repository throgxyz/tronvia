use tronvia::{Client, indexer::Trc20TransactionQuery, primitives::Address};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: Address = std::env::args().nth(1).ok_or("provide an account address")?.parse()?;
    let mut builder = Client::mainnet();
    if let Ok(key) = std::env::var("TRONVIA_API_KEY") {
        builder = builder.api_key(key);
    }
    let client = builder.build()?;
    let mut query = Trc20TransactionQuery::default();
    query.filters.only_confirmed = Some(true);
    let page = client.indexer().trc20_transactions(address, &query).await?;
    println!("Confirmed transactions on this page: {}", page.records.len());
    println!("Next page available: {}", page.next_fingerprint.is_some());
    Ok(())
}
