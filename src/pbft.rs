//! PBFT-confirmed reads under `/walletpbft`.

use tron_primitives::{Address, B256, ResourceCode, Trx, TxId};
use tron_rpc_types::{
    AccountInfo, AssetInfo, BlockInfo, ConstantCallResult, DelegatedResource,
    DelegatedResourceIndex, ExchangeInfo, MarketOrderInfo, MarketOrderPair, MarketPrice, NodeInfo,
    Transaction, TransactionInfo, TriggerSmartContract, WitnessInfo,
};

use crate::{PriceSchedule, Result, http::JsonClient, node::NodeReader};

/// Read-only handle for the PBFT HTTP API.
#[derive(Clone)]
pub struct Pbft {
    node: NodeReader,
}

impl Pbft {
    pub(crate) fn from_http(client: JsonClient) -> Self {
        Self { node: NodeReader::pbft(client) }
    }

    /// Read the PBFT-confirmed account.
    pub async fn get_account(&self, address: Address) -> Result<AccountInfo> {
        self.node.get_account(address).await
    }

    /// Read the account stored under an account id.
    pub async fn get_account_by_id(&self, account_id: &str) -> Result<Option<AccountInfo>> {
        self.node.get_account_by_id(account_id).await
    }

    /// Read the latest PBFT-confirmed block header.
    pub async fn get_now_block(&self) -> Result<BlockInfo> {
        self.node.get_now_block().await
    }

    /// Read a PBFT-confirmed block header by height.
    pub async fn get_block_by_number(&self, height: i64) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_number(height).await
    }

    /// Read a PBFT-confirmed block header by id.
    pub async fn get_block_by_id(&self, id: B256) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_id(id).await
    }

    /// Read PBFT-confirmed headers in `start..end`.
    pub async fn get_blocks_by_range(&self, start: i64, end: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_range(start, end).await
    }

    /// Read the newest PBFT-confirmed headers, from 1 through 99.
    pub async fn get_blocks_by_latest_num(&self, count: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_latest_num(count).await
    }

    /// Read how many transactions a PBFT-confirmed block contains.
    pub async fn get_transaction_count_by_block_num(&self, number: i64) -> Result<u64> {
        self.node.get_transaction_count_by_block_num(number).await
    }

    /// Read a PBFT-confirmed transaction.
    pub async fn get_transaction_by_id(&self, tx_id: TxId) -> Result<Option<Transaction>> {
        self.node.get_transaction_by_id(tx_id).await
    }

    /// Read a PBFT-confirmed receipt.
    pub async fn get_transaction_info(&self, tx_id: TxId) -> Result<Option<TransactionInfo>> {
        self.node.get_transaction_info(tx_id).await
    }

    /// Simulate a call against PBFT-confirmed state.
    pub async fn trigger_constant_contract(
        &self,
        params: TriggerSmartContract,
    ) -> Result<ConstantCallResult> {
        self.node.trigger_constant_contract(params).await
    }

    /// Estimate Energy against PBFT-confirmed state.
    pub async fn estimate_energy(&self, params: TriggerSmartContract) -> Result<i64> {
        self.node.estimate_energy(params).await
    }

    /// Read PBFT-confirmed witnesses.
    pub async fn list_witnesses(&self) -> Result<Vec<WitnessInfo>> {
        self.node.list_witnesses().await
    }

    /// Read one PBFT-confirmed TRC-10 token.
    pub async fn get_asset_issue_by_id(&self, token_id: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_id(token_id).await
    }

    /// Read one PBFT-confirmed TRC-10 token by name.
    pub async fn get_asset_issue_by_name(&self, name: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_name(name).await
    }

    /// Read PBFT-confirmed TRC-10 tokens that share a name.
    pub async fn get_asset_issue_list_by_name(&self, name: &str) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list_by_name(name).await
    }

    /// Read every PBFT-confirmed TRC-10 token.
    pub async fn get_asset_issue_list(&self) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list().await
    }

    /// Read one page of PBFT-confirmed TRC-10 tokens.
    pub async fn get_paginated_asset_issue_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<AssetInfo>> {
        self.node.get_paginated_asset_issue_list(offset, limit).await
    }

    /// Read one PBFT-confirmed Bancor exchange.
    pub async fn get_exchange_by_id(&self, exchange_id: i64) -> Result<Option<ExchangeInfo>> {
        self.node.get_exchange_by_id(exchange_id).await
    }

    /// Read every PBFT-confirmed Bancor exchange.
    pub async fn list_exchanges(&self) -> Result<Vec<ExchangeInfo>> {
        self.node.list_exchanges().await
    }

    /// Read Stake 1.0 delegation at PBFT height.
    pub async fn get_delegated_resource(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource(from, to).await
    }

    /// Read Stake 2.0 delegation at PBFT height.
    pub async fn get_delegated_resource_v2(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource_v2(from, to).await
    }

    /// Read the PBFT Stake 1.0 delegation index.
    pub async fn get_delegated_resource_index(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index(address).await
    }

    /// Read the PBFT Stake 2.0 delegation index.
    pub async fn get_delegated_resource_index_v2(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index_v2(address).await
    }

    /// Read one PBFT-confirmed market order.
    pub async fn get_market_order_by_id(&self, order_id: B256) -> Result<Option<MarketOrderInfo>> {
        self.node.get_market_order_by_id(order_id).await
    }

    /// Read PBFT-confirmed market orders for an account.
    pub async fn get_market_order_by_account(
        &self,
        address: Address,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_by_account(address).await
    }

    /// Read PBFT-confirmed market orders on one pair.
    pub async fn get_market_order_list_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_list_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read PBFT-confirmed order-book pairs.
    pub async fn get_market_pair_list(&self) -> Result<Vec<MarketOrderPair>> {
        self.node.get_market_pair_list().await
    }

    /// Read PBFT-confirmed prices for one pair.
    pub async fn get_market_price_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketPrice>> {
        self.node.get_market_price_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read how many more unfreeze windows the account can open.
    pub async fn get_available_unfreeze_count(&self, address: Address) -> Result<i64> {
        self.node.get_available_unfreeze_count(address).await
    }

    /// Read delegatable staked TRX at PBFT height.
    pub async fn get_can_delegated_max_size(
        &self,
        address: Address,
        resource: ResourceCode,
    ) -> Result<Trx> {
        self.node.get_can_delegated_max_size(address, resource).await
    }

    /// Read TRX withdrawable from expired unfreeze windows.
    pub async fn get_can_withdraw_unfreeze_amount(
        &self,
        address: Address,
        timestamp_ms: i64,
    ) -> Result<Trx> {
        self.node.get_can_withdraw_unfreeze_amount(address, timestamp_ms).await
    }

    /// Read the PBFT node's block heads and peer count.
    pub async fn get_node_info(&self) -> Result<NodeInfo> {
        self.node.node_info_summary().await
    }

    /// Read a witness brokerage percentage.
    pub async fn brokerage(&self, address: Address) -> Result<i64> {
        self.node.brokerage(address).await
    }

    /// Read unclaimed voting reward.
    pub async fn reward(&self, address: Address) -> Result<Trx> {
        self.node.reward(address).await
    }

    /// Read total burned TRX.
    pub async fn burn_trx(&self) -> Result<Trx> {
        self.node.burn_trx().await
    }

    /// Read the Energy price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one unit of Energy.
    pub async fn get_energy_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getenergyprices").await?)
    }

    /// Read the Bandwidth price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one byte of Bandwidth.
    pub async fn get_bandwidth_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getbandwidthprices").await?)
    }

    /// Read /walletpbft receipts by nonnegative height. Empty blocks return an empty list.
    /// Receipts carry Included confirmation. A mismatched height is a malformed response.
    pub async fn get_transaction_infos_by_block(
        &self,
        height: i64,
    ) -> Result<Vec<TransactionInfo>> {
        self.node.get_transaction_infos_by_block(height).await
    }

    /// Read /walletpbft witnesses with current votes. Offset and limit must be nonnegative.
    /// Empty pages return an empty list. Invalid witness addresses are errors.
    pub async fn get_paginated_now_witness_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<WitnessInfo>> {
        self.node.get_paginated_now_witness_list(offset, limit).await
    }
}
