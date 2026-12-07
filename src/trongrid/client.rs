use std::{collections::HashSet, future::Future, num::NonZeroU64, time::Duration};

use futures::{Stream, stream};
use progenitor_client::ResponseValue;
use reqwest::header::RETRY_AFTER;
use tron_primitives::{Address, TxId};

use super::{
    convert,
    generated::{self, types::Page},
    types::{
        AccountQuery, AccountTransaction, ContractEventQuery, ContractTransactionQuery,
        IndexedAccount, IndexedContractEvent, IndexedEventQuery, IndexedInternalTransaction,
        IndexedTrc20Balance, TransactionPage, TransactionQuery, Trc20BalanceQuery,
        Trc20Transaction, Trc20TransactionQuery,
    },
};
use crate::{
    Error, Result,
    http::{JsonClient, request_error},
};

/// Client for a TronGrid v1 indexer or a compatible endpoint.
#[derive(Clone)]
pub struct TronGridClient {
    http: JsonClient,
    generated: generated::Client,
}

impl TronGridClient {
    pub(crate) fn from_http(client: JsonClient) -> Self {
        let generated =
            generated::Client::new_with_client(&client.progenitor_base(), client.reqwest());
        Self { http: client, generated }
    }

    /// Fetch one page of indexed transactions for the account.
    pub async fn account_transactions(
        &self,
        address: Address,
        query: &TransactionQuery,
    ) -> Result<TransactionPage<AccountTransaction>> {
        query.validate()?;
        let account = address.to_string();
        let page: TransactionPage<AccountTransaction> = self
            .read(|| {
                self.generated.account_transactions(
                    &account,
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.max_timestamp,
                    query.min_timestamp,
                    query.only_confirmed,
                    query.only_from,
                    query.only_to,
                    query.only_unconfirmed,
                    query.order_by.as_deref(),
                )
            })
            .await?;
        for contract in page.records.iter().flat_map(|tx| &tx.contracts) {
            if matches!(contract.kind.as_str(), "TransferContract" | "TransferAssetContract") {
                validate_participants(
                    address,
                    contract.value.owner_address,
                    contract.value.to_address,
                    query,
                )?;
            }
        }
        Ok(page)
    }

    /// Fetch one page of indexed TRC-20 transfers and approvals for the account.
    pub async fn trc20_transactions(
        &self,
        address: Address,
        query: &Trc20TransactionQuery,
    ) -> Result<TransactionPage<Trc20Transaction>> {
        query.filters.validate()?;
        let account = address.to_string();
        let contract = query.contract_address.map(|value| value.to_string());
        let page: TransactionPage<Trc20Transaction> = self
            .read(|| {
                self.generated.trc20_transactions(
                    &account,
                    contract.as_deref(),
                    query.filters.fingerprint.as_deref(),
                    page_limit(query.filters.limit),
                    query.filters.max_timestamp,
                    query.filters.min_timestamp,
                    query.filters.only_confirmed,
                    query.filters.only_from,
                    query.filters.only_to,
                    query.filters.only_unconfirmed,
                    query.filters.order_by.as_deref(),
                )
            })
            .await?;
        for tx in &page.records {
            validate_participants(address, Some(tx.from), Some(tx.to), &query.filters)?;
            if query.contract_address.is_some_and(|contract| tx.token_info.address != contract) {
                return Err(Error::malformed("indexed transfer has a different token contract"));
            }
        }
        Ok(page)
    }

    /// Follow the fingerprint cursor across native account transaction pages.
    pub fn account_transaction_pages(
        &self,
        address: Address,
        query: TransactionQuery,
    ) -> impl Stream<Item = Result<TransactionPage<AccountTransaction>>> + use<> {
        let client = self.clone();
        pages(query.fingerprint.clone(), move |fingerprint| {
            let client = client.clone();
            let mut query = query.clone();
            query.fingerprint = fingerprint;
            async move { client.account_transactions(address, &query).await }
        })
    }

    /// Follow the fingerprint cursor across TRC-20 account transaction pages.
    pub fn trc20_transaction_pages(
        &self,
        address: Address,
        query: Trc20TransactionQuery,
    ) -> impl Stream<Item = Result<TransactionPage<Trc20Transaction>>> + use<> {
        let client = self.clone();
        pages(query.filters.fingerprint.clone(), move |fingerprint| {
            let client = client.clone();
            let mut query = query.clone();
            query.filters.fingerprint = fingerprint;
            async move { client.trc20_transactions(address, &query).await }
        })
    }

    /// Query the aggregated account state, if TronGrid has a record for the address.
    pub async fn account(
        &self,
        address: Address,
        query: &AccountQuery,
    ) -> Result<Option<IndexedAccount>> {
        query.validate()?;
        let account = address.to_string();
        let page: TransactionPage<IndexedAccount> = self
            .read(|| {
                self.generated.indexed_account(
                    &account,
                    query.only_confirmed,
                    query.only_unconfirmed,
                )
            })
            .await?;
        match page.records.as_slice() {
            [] => Ok(None),
            [record] if record.address == address => Ok(page.records.into_iter().next()),
            _ => Err(Error::malformed("unexpected indexed account response")),
        }
    }

    /// Fetch one page of indexed TRC-20 balances for an account.
    pub async fn trc20_balances(
        &self,
        address: Address,
        query: &Trc20BalanceQuery,
    ) -> Result<TransactionPage<IndexedTrc20Balance>> {
        query.validate()?;
        let account = address.to_string();
        let contract = query.contract_address.map(|value| value.to_string());
        self.read(|| {
            self.generated.trc20_balances(
                &account,
                contract.as_deref(),
                query.fingerprint.as_deref(),
                page_limit(query.limit),
            )
        })
        .await
    }

    /// Fetch one page of indexed internal transactions involving an account.
    pub async fn internal_transactions(
        &self,
        address: Address,
        query: &TransactionQuery,
    ) -> Result<TransactionPage<IndexedInternalTransaction>> {
        query.validate()?;
        if query.only_to == Some(true) && query.only_from == Some(true) {
            return Err(Error::invalid(
                "only_to and only_from cannot both be true for internal transactions",
            ));
        }
        let account = address.to_string();
        let page: TransactionPage<IndexedInternalTransaction> = self
            .read(|| {
                self.generated.internal_transactions(
                    &account,
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.max_timestamp,
                    query.min_timestamp,
                    query.only_confirmed,
                    query.only_from,
                    query.only_to,
                    query.only_unconfirmed,
                    query.order_by.as_deref(),
                )
            })
            .await?;
        for tx in &page.records {
            validate_participants(address, Some(tx.from_address), tx.to_address, query)?;
        }
        Ok(page)
    }

    /// Fetch one page of events emitted by a contract.
    pub async fn contract_events(
        &self,
        address: Address,
        query: &ContractEventQuery,
    ) -> Result<TransactionPage<IndexedContractEvent>> {
        query.validate()?;
        let account = address.to_string();
        let page: TransactionPage<IndexedContractEvent> = self
            .read(|| {
                self.generated.contract_events(
                    &account,
                    query.block_number.as_deref(),
                    query.event_name.as_deref(),
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.max_timestamp,
                    query.min_timestamp,
                    query.only_confirmed,
                    query.only_unconfirmed,
                    query.order_by.as_deref(),
                )
            })
            .await?;
        if page.records.iter().any(|event| event.contract_address != address) {
            return Err(Error::malformed("indexed event has a different emitting contract"));
        }
        Ok(page)
    }

    /// Fetch one page of transactions that called a contract.
    pub async fn contract_transactions(
        &self,
        address: Address,
        query: &ContractTransactionQuery,
    ) -> Result<TransactionPage<AccountTransaction>> {
        query.validate()?;
        let account = address.to_string();
        let page: TransactionPage<AccountTransaction> = self
            .read(|| {
                self.generated.contract_transactions(
                    &account,
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.max_timestamp,
                    query.min_timestamp,
                    query.only_confirmed,
                    query.only_unconfirmed,
                    query.order_by.as_deref(),
                )
            })
            .await?;
        for tx in &page.records {
            let mentions = tx
                .contracts
                .iter()
                .any(|contract| contract.value.contract_address == Some(address));
            let conflicts = tx.contracts.iter().any(|contract| {
                contract.value.contract_address.is_some_and(|found| found != address)
            });
            if !mentions || conflicts {
                return Err(Error::malformed(
                    "indexed transaction does not reference the requested contract",
                ));
            }
        }
        Ok(page)
    }

    /// Follow the fingerprint cursor across contract transaction pages.
    pub fn contract_transaction_pages(
        &self,
        address: Address,
        query: ContractTransactionQuery,
    ) -> impl Stream<Item = Result<TransactionPage<AccountTransaction>>> + use<> {
        let client = self.clone();
        pages(query.fingerprint.clone(), move |fingerprint| {
            let client = client.clone();
            let mut query = query.clone();
            query.fingerprint = fingerprint;
            async move { client.contract_transactions(address, &query).await }
        })
    }

    /// Fetch one page of events emitted by a transaction.
    pub async fn transaction_events(
        &self,
        tx_id: TxId,
        query: &IndexedEventQuery,
    ) -> Result<TransactionPage<IndexedContractEvent>> {
        query.validate()?;
        let id = format!("{tx_id:x}");
        let page: TransactionPage<IndexedContractEvent> = self
            .read(|| {
                self.generated.transaction_events(
                    &id,
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.only_confirmed,
                    query.only_unconfirmed,
                )
            })
            .await?;
        if page.records.iter().any(|event| event.transaction_id != tx_id) {
            return Err(Error::malformed("indexed event has a different transaction"));
        }
        Ok(page)
    }

    /// Follow the fingerprint cursor across events for one transaction.
    pub fn transaction_event_pages(
        &self,
        tx_id: TxId,
        query: IndexedEventQuery,
    ) -> impl Stream<Item = Result<TransactionPage<IndexedContractEvent>>> + use<> {
        let client = self.clone();
        pages(query.fingerprint.clone(), move |fingerprint| {
            let client = client.clone();
            let mut query = query.clone();
            query.fingerprint = fingerprint;
            async move { client.transaction_events(tx_id, &query).await }
        })
    }

    /// Fetch one page of events emitted in a block.
    pub async fn block_events(
        &self,
        block_number: u64,
        query: &IndexedEventQuery,
    ) -> Result<TransactionPage<IndexedContractEvent>> {
        query.validate()?;
        let height = i64::try_from(block_number)
            .map_err(|_| Error::invalid("block number does not fit in the indexer response"))?;
        let block = block_number.to_string();
        let page: TransactionPage<IndexedContractEvent> = self
            .read(|| {
                self.generated.block_events(
                    &block,
                    query.fingerprint.as_deref(),
                    page_limit(query.limit),
                    query.only_confirmed,
                    query.only_unconfirmed,
                )
            })
            .await?;
        if page.records.iter().any(|event| event.block_number != height) {
            return Err(Error::malformed("indexed event has a different block"));
        }
        Ok(page)
    }

    /// Follow the fingerprint cursor across events in one block.
    pub fn block_event_pages(
        &self,
        block_number: u64,
        query: IndexedEventQuery,
    ) -> impl Stream<Item = Result<TransactionPage<IndexedContractEvent>>> + use<> {
        let client = self.clone();
        pages(query.fingerprint.clone(), move |fingerprint| {
            let client = client.clone();
            let mut query = query.clone();
            query.fingerprint = fingerprint;
            async move { client.block_events(block_number, &query).await }
        })
    }

    async fn read<T, Fut, Make>(&self, mut make: Make) -> Result<TransactionPage<T>>
    where
        T: serde::de::DeserializeOwned,
        Fut:
            Future<Output = std::result::Result<ResponseValue<Page>, progenitor_client::Error<()>>>,
        Make: FnMut() -> Fut,
    {
        let retries = self.http.read_retries();
        for attempt in 0..=retries {
            match make().await {
                Ok(response) => return convert::page(response.into_inner()),
                Err(error) if attempt < retries => {
                    let error = map_generated(error);
                    if !error.is_retryable() {
                        return Err(error);
                    }
                    let backoff = Duration::from_millis(100 * (1_u64 << attempt.min(6)));
                    let delay = match error {
                        Error::Http { retry_after: Some(delay), .. } => delay.max(backoff),
                        _ => backoff,
                    };
                    if delay > Duration::from_secs(10) {
                        return Err(error);
                    }
                    tokio::time::sleep(delay).await;
                }
                Err(error) => return Err(map_generated(error)),
            }
        }
        unreachable!("the last read attempt returns a result")
    }
}

fn page_limit(limit: Option<u16>) -> Option<NonZeroU64> {
    limit.and_then(|limit| NonZeroU64::new(u64::from(limit)))
}

fn map_generated(error: progenitor_client::Error<()>) -> Error {
    match error {
        progenitor_client::Error::CommunicationError(error)
        | progenitor_client::Error::InvalidUpgrade(error)
        | progenitor_client::Error::ResponseBodyError(error) => request_error(error),
        progenitor_client::Error::InvalidResponsePayload(_, error) => Error::malformed(error),
        progenitor_client::Error::InvalidRequest(message)
        | progenitor_client::Error::Custom(message) => Error::invalid(message),
        progenitor_client::Error::ErrorResponse(response) => {
            Error::Http { status: response.status(), retry_after: None }
        }
        progenitor_client::Error::UnexpectedResponse(response) => {
            let retry_after = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .map(Duration::from_secs);
            Error::Http { status: response.status(), retry_after }
        }
    }
}

fn pages<T, F, Fut>(
    fingerprint: Option<String>,
    fetch: F,
) -> impl Stream<Item = Result<TransactionPage<T>>>
where
    F: Fn(Option<String>) -> Fut,
    Fut: Future<Output = Result<TransactionPage<T>>>,
{
    let seen: HashSet<_> = fingerprint.iter().cloned().collect();
    stream::try_unfold(Some((fingerprint, seen, fetch)), |state| async move {
        let Some((cursor, mut seen, fetch)) = state else {
            return Ok(None);
        };
        let page = fetch(cursor).await?;
        let next = match page.next_fingerprint.clone() {
            Some(cursor) if !seen.insert(cursor.clone()) => {
                return Err(Error::malformed("indexer repeated a pagination fingerprint"));
            }
            Some(cursor) => Some((Some(cursor), seen, fetch)),
            None => None,
        };
        Ok(Some((page, next)))
    })
}

fn validate_participants(
    address: Address,
    from: Option<Address>,
    to: Option<Address>,
    query: &TransactionQuery,
) -> Result<()> {
    let from_matches = from == Some(address);
    let to_matches = to == Some(address);
    if !(from_matches || to_matches)
        || (query.only_from == Some(true) && !from_matches)
        || (query.only_to == Some(true) && !to_matches)
    {
        return Err(Error::malformed(
            "indexed transaction does not match the requested account and direction",
        ));
    }
    Ok(())
}
