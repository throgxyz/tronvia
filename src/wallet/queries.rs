use serde::{Deserialize, Deserializer};
use tron_primitives::{Address, ResourceCode, Trx};
use tron_rpc_types::{
    AccountNet, AssetInfo, ExchangeInfo, MarketOrderPair, MarketPrice, NodeInfo, WitnessInfo,
};

use super::Wallet;
use crate::{Error, PriceSchedule, Result};

/// Result of `/wallet/validateaddress`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct AddressValidity {
    /// Whether the node accepted the address text.
    pub valid: bool,
    /// The node's format or rejection message.
    pub message: String,
}

impl Wallet {
    /// Ask the node whether an address string is hex, Base58Check, or Base64.
    pub async fn validate_address(&self, address: &str) -> Result<AddressValidity> {
        let response: ValidateAddressJson =
            self.post("validateaddress", serde_json::json!({"address": address})).await?;
        Ok(AddressValidity { valid: response.result, message: response.message })
    }

    /// Read the account's free and staked Bandwidth counters.
    ///
    /// Energy counters stay zero. `/wallet/getaccountnet` does not return them;
    /// use [`Wallet::get_account_resource`](super::Wallet::get_account_resource) for Energy.
    pub async fn get_account_net(&self, address: Address) -> Result<AccountNet> {
        let response: AccountNetJson = self
            .post(
                "getaccountnet",
                serde_json::json!({"address": address.to_hex(), "visible": false}),
            )
            .await?;
        let mut net = AccountNet::default();
        net.free_net_used = response.free_net_used;
        net.free_net_limit = response.free_net_limit;
        net.net_used = response.net_used;
        net.net_limit = response.net_limit;
        net.total_net_weight = response.total_net_weight;
        Ok(net)
    }

    /// Read the node's block heads and connected-peer count.
    pub async fn get_node_info(&self) -> Result<NodeInfo> {
        self.node.node_info_summary().await
    }

    /// Read the total number of transactions the node has indexed.
    pub async fn total_transaction(&self) -> Result<i64> {
        nonnegative_count(self.get::<NumberJson>("totaltransaction").await?.num, "totaltransaction")
    }

    /// Read the next maintenance time in unix milliseconds.
    pub async fn next_maintenance_time(&self) -> Result<i64> {
        Ok(self.get::<NumberJson>("getnextmaintenancetime").await?.num)
    }

    /// Read the total TRX burned on this chain.
    pub async fn burn_trx(&self) -> Result<Trx> {
        self.node.burn_trx().await
    }

    /// Read unclaimed voting reward for an account, in sun.
    pub async fn reward(&self, address: Address) -> Result<Trx> {
        self.node.reward(address).await
    }

    /// Read a witness's brokerage percentage.
    pub async fn brokerage(&self, address: Address) -> Result<i64> {
        self.node.brokerage(address).await
    }

    /// Read how many transactions are waiting in the node's pool.
    pub async fn pending_size(&self) -> Result<i64> {
        nonnegative_count(
            self.get::<PendingSizeJson>("getpendingsize").await?.pending_size,
            "getpendingsize",
        )
    }

    /// Read the node's historical memo-fee schedule.
    ///
    /// Each point's `price_sun` is the sun charged for a transaction memo.
    pub async fn memo_fee(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.get::<MemoFeeJson>("getmemofee").await?.prices)
    }

    /// Read the latest memo fee in sun. For the full schedule use [`Self::memo_fee`].
    pub async fn get_memo_fee(&self) -> Result<u64> {
        self.memo_fee().await?.latest_sun()?.try_into().map_err(Error::malformed)
    }

    /// List witness candidates known to the node.
    pub async fn list_witnesses(&self) -> Result<Vec<WitnessInfo>> {
        self.node.list_witnesses().await
    }

    /// Read one TRC-10 token by its numeric id.
    ///
    /// An unknown id is `None`.
    pub async fn get_asset_issue_by_id(&self, token_id: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_id(token_id).await
    }

    /// Read one TRC-10 token by its name.
    ///
    /// An unknown name is `None`.
    pub async fn get_asset_issue_by_name(&self, name: &str) -> Result<Option<AssetInfo>> {
        self.node.get_asset_issue_by_name(name).await
    }

    /// Read every TRC-10 token that uses this name.
    pub async fn get_asset_issue_list_by_name(&self, name: &str) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list_by_name(name).await
    }

    /// Read TRC-10 tokens issued by an account.
    pub async fn get_asset_issue_by_account(&self, address: Address) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_by_account(address).await
    }

    /// Read every TRC-10 token the node has indexed.
    pub async fn get_asset_issue_list(&self) -> Result<Vec<AssetInfo>> {
        self.node.get_asset_issue_list().await
    }

    /// Read one page of TRC-10 tokens.
    pub async fn get_paginated_asset_issue_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<AssetInfo>> {
        self.node.get_paginated_asset_issue_list(offset, limit).await
    }

    /// Read every Bancor exchange the node has indexed.
    pub async fn list_exchanges(&self) -> Result<Vec<ExchangeInfo>> {
        self.node.list_exchanges().await
    }

    /// Read one Bancor exchange by id.
    ///
    /// An unknown id is `None`.
    pub async fn get_exchange_by_id(&self, exchange_id: i64) -> Result<Option<ExchangeInfo>> {
        self.node.get_exchange_by_id(exchange_id).await
    }

    /// Read one page of Bancor exchanges.
    pub async fn get_paginated_exchange_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ExchangeInfo>> {
        self.node.get_paginated_exchange_list(offset, limit).await
    }

    /// Read the order-book pairs the node is tracking.
    pub async fn get_market_pair_list(&self) -> Result<Vec<MarketOrderPair>> {
        self.node.get_market_pair_list().await
    }

    /// Read price levels for one order-book pair.
    pub async fn get_market_price_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketPrice>> {
        self.node.get_market_price_by_pair(sell_token_id, buy_token_id).await
    }

    /// Read how many more unfreeze windows this account can open.
    pub async fn get_available_unfreeze_count(&self, address: Address) -> Result<i64> {
        self.node.get_available_unfreeze_count(address).await
    }

    /// Read how much staked TRX can still be delegated for Bandwidth or Energy.
    pub async fn get_can_delegated_max_size(
        &self,
        address: Address,
        resource: ResourceCode,
    ) -> Result<Trx> {
        self.node.get_can_delegated_max_size(address, resource).await
    }

    /// Read TRX that can be withdrawn from expired unfreeze windows at `timestamp_ms`.
    pub async fn get_can_withdraw_unfreeze_amount(
        &self,
        address: Address,
        timestamp_ms: i64,
    ) -> Result<Trx> {
        self.node.get_can_withdraw_unfreeze_amount(address, timestamp_ms).await
    }
}

fn nonnegative_count(value: i64, method: &str) -> Result<i64> {
    if value < 0 {
        return Err(Error::malformed(format!("{method} returned a negative transaction count")));
    }
    Ok(value)
}

fn flex_i64<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<i64, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Number(number) => {
            number.as_i64().ok_or_else(|| serde::de::Error::custom("integer is out of range"))
        }
        serde_json::Value::String(text) => text.parse().map_err(serde::de::Error::custom),
        _ => Err(serde::de::Error::custom("expected an integer")),
    }
}

#[derive(Deserialize)]
struct ValidateAddressJson {
    result: bool,
    message: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AccountNetJson {
    #[serde(default, deserialize_with = "flex_i64")]
    free_net_used: i64,
    #[serde(default, deserialize_with = "flex_i64")]
    free_net_limit: i64,
    #[serde(default, rename = "NetUsed", deserialize_with = "flex_i64")]
    net_used: i64,
    #[serde(default, rename = "NetLimit", deserialize_with = "flex_i64")]
    net_limit: i64,
    #[serde(default, rename = "TotalNetWeight", deserialize_with = "flex_i64")]
    total_net_weight: i64,
}

#[derive(Deserialize)]
struct NumberJson {
    #[serde(deserialize_with = "flex_i64")]
    num: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingSizeJson {
    #[serde(deserialize_with = "flex_i64")]
    pending_size: i64,
}

#[derive(Deserialize)]
struct MemoFeeJson {
    prices: String,
}
