//! Exchange, TRC-10, market, and stake-quota reads shared by both node APIs.

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tron_primitives::{Address, ResourceCode, Trx};
use tron_rpc_types::{AssetInfo, ExchangeInfo, MarketOrderPair, MarketPrice};

use super::{NodeReader, wire::hex_bytes};
use crate::{Error, Result};

impl NodeReader {
    pub(crate) async fn get_asset_issue_by_id(&self, token_id: &str) -> Result<Option<AssetInfo>> {
        let asset: AssetJson = self.post("getassetissuebyid", json!({"value": token_id})).await?;
        asset.into_asset()
    }

    pub(crate) async fn get_asset_issue_by_name(&self, name: &str) -> Result<Option<AssetInfo>> {
        let asset: AssetJson = self
            .post(
                "getassetissuebyname",
                json!({"value": hex::encode(name.as_bytes()), "visible": false}),
            )
            .await?;
        asset.into_asset()
    }

    pub(crate) async fn get_asset_issue_list_by_name(&self, name: &str) -> Result<Vec<AssetInfo>> {
        let list: AssetListJson = self
            .post(
                "getassetissuelistbyname",
                json!({"value": hex::encode(name.as_bytes()), "visible": false}),
            )
            .await?;
        assets(list)
    }

    pub(crate) async fn get_asset_issue_by_account(
        &self,
        address: Address,
    ) -> Result<Vec<AssetInfo>> {
        let list: AssetListJson = self
            .post("getassetissuebyaccount", json!({"address": address.to_hex(), "visible": false}))
            .await?;
        assets(list)
    }

    pub(crate) async fn get_asset_issue_list(&self) -> Result<Vec<AssetInfo>> {
        assets(self.get("getassetissuelist").await?)
    }

    pub(crate) async fn get_paginated_asset_issue_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<AssetInfo>> {
        let list: AssetListJson =
            self.post("getpaginatedassetissuelist", page(offset, limit)?).await?;
        assets(list)
    }

    pub(crate) async fn list_exchanges(&self) -> Result<Vec<ExchangeInfo>> {
        exchanges(self.get("listexchanges").await?)
    }

    pub(crate) async fn get_exchange_by_id(
        &self,
        exchange_id: i64,
    ) -> Result<Option<ExchangeInfo>> {
        let exchange: ExchangeJson =
            self.post("getexchangebyid", json!({"id": exchange_id})).await?;
        exchange.into_exchange()
    }

    pub(crate) async fn get_paginated_exchange_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ExchangeInfo>> {
        let list: ExchangeListJson =
            self.post("getpaginatedexchangelist", page(offset, limit)?).await?;
        exchanges(list)
    }

    pub(crate) async fn get_market_pair_list(&self) -> Result<Vec<MarketOrderPair>> {
        let list: MarketPairListJson = self.get("getmarketpairlist").await?;
        Ok(list
            .order_pair
            .into_iter()
            .map(|pair| MarketOrderPair {
                sell_token_id: pair.sell_token_id,
                buy_token_id: pair.buy_token_id,
            })
            .collect())
    }

    pub(crate) async fn get_market_price_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketPrice>> {
        let list: MarketPriceListJson = self
            .post(
                "getmarketpricebypair",
                json!({
                    "sell_token_id": hex::encode(sell_token_id.as_bytes()),
                    "buy_token_id": hex::encode(buy_token_id.as_bytes()),
                    "visible": false,
                }),
            )
            .await?;
        Ok(list
            .prices
            .into_iter()
            .map(|price| MarketPrice {
                sell_token_quantity: price.sell_token_quantity,
                buy_token_quantity: price.buy_token_quantity,
            })
            .collect())
    }

    pub(crate) async fn get_available_unfreeze_count(&self, address: Address) -> Result<i64> {
        let response: CountJson = self
            .post(
                "getavailableunfreezecount",
                json!({"owner_address": address.to_hex(), "visible": false}),
            )
            .await?;
        Ok(response.count)
    }

    pub(crate) async fn get_can_delegated_max_size(
        &self,
        address: Address,
        resource: ResourceCode,
    ) -> Result<Trx> {
        if resource == ResourceCode::TronPower {
            return Err(Error::invalid("TRON Power cannot be delegated"));
        }
        let response: MaxSizeJson = self
            .post(
                "getcandelegatedmaxsize",
                json!({
                    "owner_address": address.to_hex(),
                    "type": resource.as_i32(),
                    "visible": false,
                }),
            )
            .await?;
        Trx::from_sun(response.max_size).map_err(Error::malformed)
    }

    pub(crate) async fn get_can_withdraw_unfreeze_amount(
        &self,
        address: Address,
        timestamp_ms: i64,
    ) -> Result<Trx> {
        let response: AmountJson = self
            .post(
                "getcanwithdrawunfreezeamount",
                json!({
                    "owner_address": address.to_hex(),
                    "timestamp": timestamp_ms,
                    "visible": false,
                }),
            )
            .await?;
        Trx::from_sun(response.amount).map_err(Error::malformed)
    }
}

fn page(offset: i64, limit: i64) -> Result<Value> {
    if offset < 0 || limit < 0 {
        return Err(Error::invalid("expected a nonnegative offset and limit"));
    }
    Ok(json!({"offset": offset, "limit": limit}))
}

fn assets(list: AssetListJson) -> Result<Vec<AssetInfo>> {
    list.asset_issue.into_iter().filter_map(|asset| asset.into_asset().transpose()).collect()
}

fn exchanges(list: ExchangeListJson) -> Result<Vec<ExchangeInfo>> {
    list.exchanges
        .into_iter()
        .map(|exchange| {
            exchange
                .into_exchange()?
                .ok_or_else(|| Error::malformed("empty exchange in list response"))
        })
        .collect()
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

fn hex_text<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<String, D::Error> {
    Ok(String::from_utf8_lossy(&hex_bytes(deserializer)?).into_owned())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AssetJson {
    id: String,
    #[serde(deserialize_with = "hex_text")]
    name: String,
    #[serde(deserialize_with = "hex_text")]
    abbr: String,
    #[serde(deserialize_with = "flex_i64")]
    precision: i64,
    #[serde(deserialize_with = "hex_bytes")]
    owner_address: Vec<u8>,
    #[serde(deserialize_with = "flex_i64")]
    total_supply: i64,
    #[serde(deserialize_with = "hex_text")]
    url: String,
}

impl AssetJson {
    fn into_asset(self) -> Result<Option<AssetInfo>> {
        if self.id.is_empty() {
            return Ok(None);
        }
        let decimals = i32::try_from(self.precision)
            .map_err(|_| Error::malformed("asset precision does not fit in i32"))?;
        let owner = Address::from_slice(&self.owner_address).map_err(Error::malformed)?;
        Ok(Some(AssetInfo::new(
            self.id,
            self.name,
            self.abbr,
            decimals,
            owner,
            self.total_supply,
            self.url,
        )))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AssetListJson {
    #[serde(rename = "assetIssue")]
    asset_issue: Vec<AssetJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ExchangeJson {
    #[serde(deserialize_with = "flex_i64")]
    exchange_id: i64,
    #[serde(deserialize_with = "hex_bytes")]
    creator_address: Vec<u8>,
    #[serde(deserialize_with = "flex_i64")]
    create_time: i64,
    #[serde(deserialize_with = "hex_text")]
    first_token_id: String,
    #[serde(deserialize_with = "flex_i64")]
    first_token_balance: i64,
    #[serde(deserialize_with = "hex_text")]
    second_token_id: String,
    #[serde(deserialize_with = "flex_i64")]
    second_token_balance: i64,
}

impl ExchangeJson {
    fn into_exchange(self) -> Result<Option<ExchangeInfo>> {
        if self.exchange_id == 0 && self.creator_address.is_empty() {
            return Ok(None);
        }
        let creator = Address::from_slice(&self.creator_address).map_err(Error::malformed)?;
        Ok(Some(ExchangeInfo::new(
            self.exchange_id,
            creator,
            self.create_time,
            self.first_token_id,
            self.first_token_balance,
            self.second_token_id,
            self.second_token_balance,
        )))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ExchangeListJson {
    exchanges: Vec<ExchangeJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketPairListJson {
    #[serde(rename = "orderPair")]
    order_pair: Vec<MarketPairJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketPairJson {
    #[serde(deserialize_with = "hex_text")]
    sell_token_id: String,
    #[serde(deserialize_with = "hex_text")]
    buy_token_id: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketPriceListJson {
    prices: Vec<MarketPriceJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketPriceJson {
    #[serde(deserialize_with = "flex_i64")]
    sell_token_quantity: i64,
    #[serde(deserialize_with = "flex_i64")]
    buy_token_quantity: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CountJson {
    #[serde(deserialize_with = "flex_i64")]
    count: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MaxSizeJson {
    #[serde(deserialize_with = "flex_i64")]
    max_size: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AmountJson {
    #[serde(deserialize_with = "flex_i64")]
    amount: i64,
}
