use tronvia::{Address, Client, indexer::Trc20TransactionQuery};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: Address = std::env::args().nth(1).ok_or("provide an account address")?.parse()?;
    let client = Client::mainnet().maybe_api_key(std::env::var("TRONVIA_API_KEY").ok()).build()?;
    let mut query = Trc20TransactionQuery::default();
    query.filters.only_confirmed = Some(true);
    let page = client.indexer().trc20_transactions(address, &query).await?;
    println!("Confirmed transactions on this page: {}", page.records.len());
    println!("Next page available: {}", page.next_fingerprint.is_some());
    Ok(())
}
