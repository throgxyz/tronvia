//! Remaining FullNode reads: governance, markets, delegation, peers, and pending pool.

use serde_json::Value;
use tron_primitives::{Address, B256, Trx, TxId};
use tron_rpc_types::{
    AccountInfo, DelegatedResource, DelegatedResourceIndex, MarketOrderInfo, NodeAddress,
    ProposalInfo, SignedTransaction, Transaction, WitnessInfo,
};

use super::{Wallet, transaction::broadcast_json};
use crate::{Result, types::SignWeight};

impl Wallet {
    /// Read one page of witnesses with live vote counts.
    pub async fn get_paginated_now_witness_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<WitnessInfo>> {
        self.node.get_paginated_now_witness_list(offset, limit).await
    }

    /// Read every governance proposal.
    pub async fn list_proposals(&self) -> Result<Vec<ProposalInfo>> {
        self.node.list_proposals().await
    }

    /// Read one proposal. An unknown id is `None`.
    pub async fn get_proposal_by_id(&self, proposal_id: i64) -> Result<Option<ProposalInfo>> {
        self.node.get_proposal_by_id(proposal_id).await
    }

    /// Read one page of proposals.
    pub async fn get_paginated_proposal_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ProposalInfo>> {
        self.node.get_paginated_proposal_list(offset, limit).await
    }

    /// Read one market order. An unknown id is `None`.
    pub async fn get_market_order_by_id(&self, order_id: B256) -> Result<Option<MarketOrderInfo>> {
        self.node.get_market_order_by_id(order_id).await
    }

    /// Read market orders placed by an account.
    pub async fn get_market_order_by_account(
        &self,
        address: Address,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_by_account(address).await
    }

    /// Read market orders on one trading pair.
    pub async fn get_market_order_list_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketOrderInfo>> {
        self.node.get_market_order_list_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read Stake 1.0 delegation from one account to another.
    pub async fn get_delegated_resource(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource(from, to).await
    }

    /// Read Stake 2.0 delegation from one account to another.
    pub async fn get_delegated_resource_v2(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        self.node.get_delegated_resource_v2(from, to).await
    }

    /// Read the Stake 1.0 delegation index for an account.
    pub async fn get_delegated_resource_index(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index(address).await
    }

    /// Read the Stake 2.0 delegation index for an account.
    pub async fn get_delegated_resource_index_v2(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        self.node.get_delegated_resource_index_v2(address).await
    }

    /// Read the account stored under an account id.
    pub async fn get_account_by_id(&self, account_id: &str) -> Result<Option<AccountInfo>> {
        self.node.get_account_by_id(account_id).await
    }

    /// Read peers from `/wallet/listnodes`.
    pub async fn list_nodes(&self) -> Result<Vec<NodeAddress>> {
        self.node.list_nodes().await
    }

    /// Read the same peer list from `/net/listnodes`.
    pub async fn list_network_nodes(&self) -> Result<Vec<NodeAddress>> {
        self.node.list_network_nodes().await
    }

    /// Read `/monitor/getstatsinfo`. The payload is the node's metrics document.
    #[expect(dead_code)]
    pub(crate) async fn metrics(&self) -> Result<Value> {
        self.node.metrics().await
    }

    /// Read the TRX balance trace for an account at one block.
    pub async fn get_account_balance(
        &self,
        address: Address,
        block_number: i64,
        block_hash: B256,
    ) -> Result<Trx> {
        self.node.get_account_balance(address, block_number, block_hash).await
    }

    /// Read the balance trace for one block. The value is the node's trace document.
    #[expect(dead_code)]
    pub(crate) async fn get_block_balance(&self, number: i64, hash: B256) -> Result<Value> {
        self.node.get_block_balance(number, hash).await
    }

    /// Read how the supplied signatures weigh against the transaction permission.
    pub async fn get_sign_weight(&self, tx: &SignedTransaction) -> Result<SignWeight> {
        self.node.get_sign_weight(broadcast_json(tx)?).await
    }

    /// Read addresses that have signed the transaction.
    pub async fn get_approved_list(&self, tx: &SignedTransaction) -> Result<Vec<Address>> {
        self.node.get_approved_list(broadcast_json(tx)?).await
    }

    /// Read one transaction still waiting in the node's pool.
    pub async fn get_transaction_from_pending(&self, tx_id: TxId) -> Result<Option<Transaction>> {
        self.node.get_transaction_from_pending(tx_id).await
    }

    /// Read the ids of transactions waiting in the node's pool.
    pub async fn get_pending_transaction_ids(&self) -> Result<Vec<TxId>> {
        self.node.get_pending_transaction_ids().await
    }
}
