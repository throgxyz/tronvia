//! SolidityNode HTTP calls against solidified state.

use tron_primitives::{Address, B256, ResourceCode, Trx, TxId};
use tron_rpc_types::{
    AccountInfo, AssetInfo, BlockInfo, ConstantCallResult, DelegatedResource,
    DelegatedResourceIndex, ExchangeInfo, MarketOrderInfo, MarketOrderPair, MarketPrice, NodeInfo,
    Transaction, TransactionInfo, TriggerSmartContract, WitnessInfo,
};

use crate::{PriceSchedule, Result, http::JsonClient, node::NodeReader};

/// Read-only handle for a SolidityNode.
#[derive(Clone)]
pub struct Solidity {
    pub(crate) node: NodeReader,
}

impl Solidity {
    pub(crate) fn from_http(client: JsonClient) -> Self {
        Self { node: NodeReader::solidity_node(client) }
    }

    /// Read the latest solidified block header.
    pub async fn get_now_block(&self) -> Result<BlockInfo> {
        self.node.get_now_block().await
    }

    /// Read a solidified block header by its height.
    pub async fn get_block_by_number(&self, height: i64) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_number(height).await
    }

    /// Look up a solidified block header by ID.
    pub async fn get_block_by_id(&self, id: B256) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_id(id).await
    }

    /// Read solidified headers in `start..end`, at most 100 heights.
    pub async fn get_blocks_by_range(&self, start: i64, end: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_range(start, end).await
    }

    /// Read the number of transactions in a solidified block.
    pub async fn get_transaction_count_by_block_num(&self, number: i64) -> Result<u64> {
        self.node.get_transaction_count_by_block_num(number).await
    }

    /// Read the account at the latest solidified height.
    pub async fn get_account(&self, address: Address) -> Result<AccountInfo> {
        self.node.get_account(address).await
    }

    /// Look up a solidified transaction.
    pub async fn get_transaction_by_id(&self, tx_id: TxId) -> Result<Option<Transaction>> {
        self.node.get_transaction_by_id(tx_id).await
    }

    /// Look up the receipt of a solidified transaction.
    pub async fn get_transaction_info(&self, tx_id: TxId) -> Result<Option<TransactionInfo>> {
        self.node.get_transaction_info(tx_id).await
    }

    /// Read receipts in a solidified block.
    pub async fn get_transaction_infos_by_block(
        &self,
        height: i64,
    ) -> Result<Vec<TransactionInfo>> {
        self.node.get_transaction_infos_by_block(height).await
    }

    /// Simulate against solidified contract state.
    pub async fn trigger_constant_contract(
        &self,
        params: TriggerSmartContract,
    ) -> Result<ConstantCallResult> {
        self.node.trigger_constant_contract(params).await
    }

    /// Use the dedicated estimator against solidified state, when enabled.
    pub async fn estimate_energy(&self, params: TriggerSmartContract) -> Result<i64> {
        self.node.estimate_energy(params).await
    }

    /// Read the newest solidified headers, from 1 through 99, oldest first.
    pub async fn get_blocks_by_latest_num(&self, count: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_latest_num(count).await
    }

    /// Read one solidified TRC-10 token by its numeric id.
    pub async fn get_asset_issue_by_id(&self, token_id: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_id(token_id).await
    }

    /// Read one solidified TRC-10 token by its name.
    pub async fn get_asset_issue_by_name(&self, name: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_name(name).await
    }

    /// Read solidified TRC-10 tokens that use this name.
    pub async fn get_asset_issue_list_by_name(&self, name: &str) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list_by_name(name).await
    }

    /// Read every solidified TRC-10 token.
    pub async fn get_asset_issue_list(&self) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list().await
    }

    /// Read one page of solidified TRC-10 tokens.
    pub async fn get_paginated_asset_issue_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<AssetInfo>> {
        self.node.get_paginated_asset_issue_list(offset, limit).await
    }

    /// Read every solidified Bancor exchange.
    pub async fn list_exchanges(&self) -> Result<Vec<ExchangeInfo>> {
        self.node.list_exchanges().await
    }

    /// Read one solidified Bancor exchange by id.
    pub async fn get_exchange_by_id(&self, exchange_id: i64) -> Result<Option<ExchangeInfo>> {
        self.node.get_exchange_by_id(exchange_id).await
    }

    /// Read solidified order-book pairs.
    pub async fn get_market_pair_list(&self) -> Result<Vec<MarketOrderPair>> {
        self.node.get_market_pair_list().await
    }

    /// Read solidified price levels for one order-book pair.
    pub async fn get_market_price_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketPrice>> {
        self.node.get_market_price_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read how many more unfreeze windows this account can open at solidified height.
    pub async fn get_available_unfreeze_count(&self, address: Address) -> Result<i64> {
        self.node.get_available_unfreeze_count(address).await
    }

    /// Read delegatable staked TRX for Bandwidth or Energy at solidified height.
    pub async fn get_can_delegated_max_size(
        &self,
        address: Address,
        resource: ResourceCode,
    ) -> Result<Trx> {
        self.node.get_can_delegated_max_size(address, resource).await
    }

    /// Read TRX withdrawable from expired unfreeze windows at solidified height.
    pub async fn get_can_withdraw_unfreeze_amount(
        &self,
        address: Address,
        timestamp_ms: i64,
    ) -> Result<Trx> {
        self.node.get_can_withdraw_unfreeze_amount(address, timestamp_ms).await
    }

    /// Read solidified witnesses.
    pub async fn list_witnesses(&self) -> Result<Vec<WitnessInfo>> {
        self.node.list_witnesses().await
    }

    /// Read one page of solidified witnesses with live vote counts.
    pub async fn get_paginated_now_witness_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<WitnessInfo>> {
        self.node.get_paginated_now_witness_list(offset, limit).await
    }

    /// Read Stake 1.0 delegation at solidified height.
    pub async fn get_delegated_resource(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource(from, to).await
    }

    /// Read Stake 2.0 delegation at solidified height.
    pub async fn get_delegated_resource_v2(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource_v2(from, to).await
    }

    /// Read the solidified Stake 1.0 delegation index.
    pub async fn get_delegated_resource_index(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index(address).await
    }

    /// Read the solidified Stake 2.0 delegation index.
    pub async fn get_delegated_resource_index_v2(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index_v2(address).await
    }

    /// Read the solidified account stored under an account id.
    pub async fn get_account_by_id(&self, account_id: &str) -> Result<Option<AccountInfo>> {
        self.node.get_account_by_id(account_id).await
    }

    /// Read a solidified market order.
    pub async fn get_market_order_by_id(&self, order_id: B256) -> Result<Option<MarketOrderInfo>> {
        self.node.get_market_order_by_id(order_id).await
    }

    /// Read solidified market orders placed by an account.
    pub async fn get_market_order_by_account(
        &self,
        address: Address,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_by_account(address).await
    }

    /// Read solidified market orders on one trading pair.
    pub async fn get_market_order_list_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_list_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read the SolidityNode's block heads and peer count.
    pub async fn get_node_info(&self) -> Result<NodeInfo> {
        self.node.node_info_summary().await
    }

    /// Read a witness brokerage percentage at solidified height.
    pub async fn brokerage(&self, address: Address) -> Result<i64> {
        self.node.brokerage(address).await
    }

    /// Read unclaimed voting reward at solidified height.
    pub async fn reward(&self, address: Address) -> Result<Trx> {
        self.node.reward(address).await
    }

    /// Read total burned TRX at solidified height.
    pub async fn burn_trx(&self) -> Result<Trx> {
        self.node.burn_trx().await
    }

    /// Read the solidified Energy price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one unit of Energy.
    pub async fn get_energy_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getenergyprices").await?)
    }

    /// Read the solidified Bandwidth price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one byte of Bandwidth.
    pub async fn get_bandwidth_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getbandwidthprices").await?)
    }
}
