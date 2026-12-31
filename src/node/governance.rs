//! Proposals, market orders, delegation, peers, and the other node catalog reads.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tron_primitives::{Address, B256, Trx, TxId};
use tron_rpc_types::{
    DelegatedResource, DelegatedResourceIndex, MarketOrderInfo, MarketOrderState, NodeAddress,
    ProposalInfo, ProposalState, SignWeight, Transaction, WitnessInfo,
};

use super::{
    NodeReader,
    transaction::TransactionJson,
    wire::{hex_bytes, hex_list},
};
use crate::{Error, Result};

impl NodeReader {
    pub(crate) async fn list_witnesses(&self) -> Result<Vec<WitnessInfo>> {
        witnesses(self.get("listwitnesses").await?)
    }

    pub(crate) async fn get_paginated_now_witness_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<WitnessInfo>> {
        witnesses(self.post("getpaginatednowwitnesslist", page(offset, limit)?).await?)
    }

    pub(crate) async fn list_proposals(&self) -> Result<Vec<ProposalInfo>> {
        proposals(self.get("listproposals").await?)
    }

    pub(crate) async fn get_proposal_by_id(
        &self,
        proposal_id: i64,
    ) -> Result<Option<ProposalInfo>> {
        let proposal: ProposalJson =
            self.post("getproposalbyid", json!({"id": proposal_id})).await?;
        proposal.into_proposal()
    }

    pub(crate) async fn get_paginated_proposal_list(
        &self,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ProposalInfo>> {
        proposals(self.post("getpaginatedproposallist", page(offset, limit)?).await?)
    }

    pub(crate) async fn get_market_order_by_id(
        &self,
        order_id: B256,
    ) -> Result<Option<MarketOrderInfo>> {
        let order: MarketOrderJson = self
            .post("getmarketorderbyid", json!({"value": hex::encode(order_id), "visible": false}))
            .await?;
        order.into_order()
    }

    pub(crate) async fn get_market_order_by_account(
        &self,
        address: Address,
    ) -> Result<Vec<MarketOrderInfo>> {
        let list: MarketOrderListJson = self
            .post("getmarketorderbyaccount", json!({"value": address.to_hex(), "visible": false}))
            .await?;
        orders(list)
    }

    pub(crate) async fn get_market_order_list_by_pair(
        &self,
        sell_token_id: &str,
        buy_token_id: &str,
    ) -> Result<Vec<MarketOrderInfo>> {
        let list: MarketOrderListJson = self
            .post(
                "getmarketorderlistbypair",
                json!({
                    "sell_token_id": hex::encode(sell_token_id.as_bytes()),
                    "buy_token_id": hex::encode(buy_token_id.as_bytes()),
                    "visible": false,
                }),
            )
            .await?;
        orders(list)
    }

    pub(crate) async fn get_delegated_resource(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        delegation(self, "getdelegatedresource", from, to).await
    }

    pub(crate) async fn get_delegated_resource_v2(
        &self,
        from: Address,
        to: Address,
    ) -> Result<Vec<DelegatedResource>> {
        delegation(self, "getdelegatedresourcev2", from, to).await
    }

    pub(crate) async fn get_delegated_resource_index(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        delegation_index(self, "getdelegatedresourceaccountindex", address).await
    }

    pub(crate) async fn get_delegated_resource_index_v2(
        &self,
        address: Address,
    ) -> Result<Option<DelegatedResourceIndex>> {
        delegation_index(self, "getdelegatedresourceaccountindexv2", address).await
    }

    pub(crate) async fn list_nodes(&self) -> Result<Vec<NodeAddress>> {
        nodes_from(self.get("listnodes").await?)
    }

    /// `/net/listnodes` is the same peer list outside the wallet namespace.
    pub(crate) async fn list_network_nodes(&self) -> Result<Vec<NodeAddress>> {
        let value = super::check_response(self.client.get("net/listnodes", &json!({})).await?)?;
        nodes_from(serde_json::from_value(value).map_err(Error::malformed)?)
    }

    pub(crate) async fn metrics(&self) -> Result<Value> {
        super::check_response(self.client.get("monitor/getstatsinfo", &json!({})).await?)
    }

    pub(crate) async fn get_block_balance(&self, number: i64, hash: B256) -> Result<Value> {
        self.json(
            "getblockbalance",
            json!({"hash": hex::encode(hash), "number": number, "visible": false}),
        )
        .await
    }

    pub(crate) async fn get_sign_weight(&self, transaction: Value) -> Result<SignWeight> {
        let weight: SignWeightJson = self.post("getsignweight", transaction).await?;
        let approved_list = weight
            .approved_list
            .into_iter()
            .map(|bytes| Address::from_slice(&bytes).map_err(Error::malformed))
            .collect::<Result<Vec<_>>>()?;
        Ok(SignWeight {
            approved_list,
            current_weight: weight.current_weight,
            required_weight: weight.permission.threshold,
            result: weight.result.message,
        })
    }

    pub(crate) async fn get_approved_list(&self, transaction: Value) -> Result<Vec<Address>> {
        let list: ApprovedListJson = self.post("getapprovedlist", transaction).await?;
        list.approved_list
            .into_iter()
            .map(|bytes| Address::from_slice(&bytes).map_err(Error::malformed))
            .collect()
    }

    pub(crate) async fn get_transaction_from_pending(
        &self,
        tx_id: TxId,
    ) -> Result<Option<Transaction>> {
        let value =
            self.json("gettransactionfrompending", json!({"value": hex::encode(tx_id)})).await?;
        if value.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(None);
        }
        let tx: TransactionJson = serde_json::from_value(value).map_err(Error::malformed)?;
        tx.queried(tx_id).map(Some)
    }

    pub(crate) async fn get_pending_transaction_ids(&self) -> Result<Vec<TxId>> {
        let list: PendingIdListJson = self.get("gettransactionlistfrompending").await?;
        list.tx_id.into_iter().map(|id| id.parse().map_err(Error::malformed)).collect()
    }

    pub(crate) async fn get_account_balance(
        &self,
        address: Address,
        block_number: i64,
        block_hash: B256,
    ) -> Result<Trx> {
        let response: AccountBalanceJson = self
            .post(
                "getaccountbalance",
                json!({
                    "account_identifier": {"address": address.to_hex()},
                    "block_identifier": {
                        "hash": hex::encode(block_hash),
                        "number": block_number,
                    },
                    "visible": false,
                }),
            )
            .await?;
        Trx::from_sun(response.balance).map_err(Error::malformed)
    }

    pub(crate) async fn reward(&self, address: Address) -> Result<Trx> {
        let response: RewardJson =
            self.post("getReward", json!({"address": address.to_hex()})).await?;
        Trx::from_sun(response.reward).map_err(Error::malformed)
    }

    pub(crate) async fn brokerage(&self, address: Address) -> Result<i64> {
        let response: BrokerageJson =
            self.post("getBrokerage", json!({"address": address.to_hex()})).await?;
        if !(0..=100).contains(&response.brokerage) {
            return Err(Error::malformed("brokerage percentage outside 0..=100"));
        }
        Ok(response.brokerage)
    }

    pub(crate) async fn burn_trx(&self) -> Result<Trx> {
        let response: BurnJson = self.get("getburntrx").await?;
        Trx::from_sun(response.burn_trx_amount).map_err(Error::malformed)
    }

    pub(crate) async fn node_info_summary(&self) -> Result<tron_rpc_types::NodeInfo> {
        let response: NodeInfoJson = self.get("getnodeinfo").await?;
        let peers = i32::try_from(response.current_connect_count)
            .map_err(|_| Error::malformed("connected peer count does not fit in i32"))?;
        Ok(tron_rpc_types::NodeInfo::new(response.block, response.solidity_block, peers))
    }

    pub(crate) async fn price_schedule(&self, endpoint: &str) -> Result<String> {
        Ok(self.get::<PriceJson>(endpoint).await?.prices)
    }
}

async fn delegation(
    node: &NodeReader,
    endpoint: &str,
    from: Address,
    to: Address,
) -> Result<Vec<DelegatedResource>> {
    let list: DelegationListJson = node
        .post(
            endpoint,
            json!({
                "fromAddress": from.to_hex(),
                "toAddress": to.to_hex(),
                "visible": false,
            }),
        )
        .await?;
    list.delegated_resource
        .into_iter()
        .map(|item| {
            let from = Address::from_slice(&item.from).map_err(Error::malformed)?;
            let to = Address::from_slice(&item.to).map_err(Error::malformed)?;
            Ok(DelegatedResource::new(
                from,
                to,
                Trx::from_sun(item.frozen_balance_for_bandwidth).map_err(Error::malformed)?,
                Trx::from_sun(item.frozen_balance_for_energy).map_err(Error::malformed)?,
                item.expire_time_for_bandwidth,
                item.expire_time_for_energy,
            ))
        })
        .collect()
}

async fn delegation_index(
    node: &NodeReader,
    endpoint: &str,
    address: Address,
) -> Result<Option<DelegatedResourceIndex>> {
    let index: DelegationIndexJson =
        node.post(endpoint, json!({"value": address.to_hex(), "visible": false})).await?;
    if index.account.is_empty() {
        return Ok(None);
    }
    let account = Address::from_slice(&index.account).map_err(Error::malformed)?;
    if account != address {
        return Err(Error::malformed("node returned a different delegation index"));
    }
    let parse = |list: Vec<Vec<u8>>| -> Result<Vec<Address>> {
        list.into_iter()
            .map(|bytes| Address::from_slice(&bytes).map_err(Error::malformed))
            .collect()
    };
    Ok(Some(DelegatedResourceIndex::new(
        account,
        parse(index.from_accounts)?,
        parse(index.to_accounts)?,
    )))
}

fn nodes_from(list: NodeListJson) -> Result<Vec<NodeAddress>> {
    list.nodes
        .into_iter()
        .filter_map(|node| node.address)
        .map(|address| {
            if address.port < 0 {
                return Err(Error::malformed("negative peer port"));
            }
            Ok(NodeAddress::new(String::from_utf8_lossy(&address.host).into_owned(), address.port))
        })
        .collect()
}

fn witnesses(list: WitnessListJson) -> Result<Vec<WitnessInfo>> {
    list.witnesses
        .into_iter()
        .map(|witness| {
            let address = Address::from_slice(&witness.address).map_err(Error::malformed)?;
            Ok(WitnessInfo::new(
                address,
                witness.vote_count,
                witness.url,
                witness.total_produced,
                witness.total_missed,
                witness.is_jobs,
            ))
        })
        .collect()
}

fn proposals(list: ProposalListJson) -> Result<Vec<ProposalInfo>> {
    list.proposals
        .into_iter()
        .map(|proposal| {
            proposal.into_proposal()?.ok_or_else(|| Error::malformed("empty proposal in list"))
        })
        .collect()
}

fn orders(list: MarketOrderListJson) -> Result<Vec<MarketOrderInfo>> {
    list.orders
        .into_iter()
        .map(|order| {
            order.into_order()?.ok_or_else(|| Error::malformed("empty market order in list"))
        })
        .collect()
}

fn page(offset: i64, limit: i64) -> Result<Value> {
    if offset < 0 || limit < 0 {
        return Err(Error::invalid("expected a nonnegative offset and limit"));
    }
    Ok(json!({"offset": offset, "limit": limit}))
}

fn flex_i64<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<i64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Number(number) => {
            number.as_i64().ok_or_else(|| serde::de::Error::custom("integer is out of range"))
        }
        Value::String(text) => text.parse().map_err(serde::de::Error::custom),
        _ => Err(serde::de::Error::custom("expected an integer")),
    }
}

fn hex_text<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<String, D::Error> {
    Ok(String::from_utf8_lossy(&hex_bytes(deserializer)?).into_owned())
}

fn parameters<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<HashMap<i64, i64>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Array(entries) => entries
            .into_iter()
            .map(|entry| {
                let key = entry
                    .get("key")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| serde::de::Error::custom("proposal parameter key is missing"))?;
                let value = entry.get("value").and_then(Value::as_i64).ok_or_else(|| {
                    serde::de::Error::custom("proposal parameter value is missing")
                })?;
                Ok((key, value))
            })
            .collect(),
        Value::Object(map) => map
            .into_iter()
            .map(|(key, value)| {
                let key = key.parse().map_err(serde::de::Error::custom)?;
                let value = value.as_i64().ok_or_else(|| serde::de::Error::custom("parameter"))?;
                Ok((key, value))
            })
            .collect(),
        _ => Err(serde::de::Error::custom("expected proposal parameters")),
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WitnessListJson {
    witnesses: Vec<WitnessJson>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WitnessJson {
    #[serde(deserialize_with = "hex_bytes")]
    address: Vec<u8>,
    #[serde(deserialize_with = "flex_i64")]
    vote_count: i64,
    url: String,
    #[serde(deserialize_with = "flex_i64")]
    total_produced: i64,
    #[serde(deserialize_with = "flex_i64")]
    total_missed: i64,
    is_jobs: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ProposalListJson {
    proposals: Vec<ProposalJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ProposalJson {
    #[serde(deserialize_with = "flex_i64")]
    proposal_id: i64,
    #[serde(deserialize_with = "hex_bytes")]
    proposer_address: Vec<u8>,
    #[serde(deserialize_with = "parameters")]
    parameters: HashMap<i64, i64>,
    #[serde(deserialize_with = "flex_i64")]
    expiration_time: i64,
    #[serde(deserialize_with = "flex_i64")]
    create_time: i64,
    #[serde(deserialize_with = "hex_list")]
    approvals: Vec<Vec<u8>>,
    state: String,
}

impl ProposalJson {
    fn into_proposal(self) -> Result<Option<ProposalInfo>> {
        if self.proposal_id == 0 && self.proposer_address.is_empty() {
            return Ok(None);
        }
        let proposer = if self.proposer_address.is_empty() {
            None
        } else {
            Some(Address::from_slice(&self.proposer_address).map_err(Error::malformed)?)
        };
        let approvals = self
            .approvals
            .into_iter()
            .map(|bytes| Address::from_slice(&bytes).map_err(Error::malformed))
            .collect::<Result<_>>()?;
        let state = match self.state.as_str() {
            "" | "PENDING" => ProposalState::Pending,
            "DISAPPROVED" => ProposalState::Disapproved,
            "APPROVED" => ProposalState::Approved,
            "CANCELED" => ProposalState::Canceled,
            other => {
                return Err(Error::malformed(format!("unknown proposal state {other}")));
            }
        };
        Ok(Some(ProposalInfo::new(
            self.proposal_id,
            proposer,
            self.parameters,
            self.expiration_time,
            self.create_time,
            approvals,
            state,
        )))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketOrderListJson {
    orders: Vec<MarketOrderJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarketOrderJson {
    #[serde(deserialize_with = "hex_bytes")]
    order_id: Vec<u8>,
    #[serde(deserialize_with = "hex_bytes")]
    owner_address: Vec<u8>,
    #[serde(deserialize_with = "flex_i64")]
    create_time: i64,
    #[serde(deserialize_with = "hex_text")]
    sell_token_id: String,
    #[serde(deserialize_with = "flex_i64")]
    sell_token_quantity: i64,
    #[serde(deserialize_with = "hex_text")]
    buy_token_id: String,
    #[serde(deserialize_with = "flex_i64")]
    buy_token_quantity: i64,
    #[serde(deserialize_with = "flex_i64")]
    sell_token_quantity_remain: i64,
    #[serde(deserialize_with = "flex_i64")]
    sell_token_quantity_return: i64,
    state: String,
}

impl MarketOrderJson {
    fn into_order(self) -> Result<Option<MarketOrderInfo>> {
        if self.order_id.is_empty() {
            return Ok(None);
        }
        let order_id: [u8; 32] = self
            .order_id
            .try_into()
            .map_err(|_| Error::malformed("market order id must be 32 bytes"))?;
        let state = match self.state.as_str() {
            "" | "ACTIVE" => MarketOrderState::Active,
            "INACTIVE" => MarketOrderState::Inactive,
            "CANCELED" => MarketOrderState::Canceled,
            other => return Err(Error::malformed(format!("unknown market order state {other}"))),
        };
        Ok(Some(MarketOrderInfo::new(
            B256::from(order_id),
            Address::from_slice(&self.owner_address).map_err(Error::malformed)?,
            self.create_time,
            self.sell_token_id,
            self.sell_token_quantity,
            self.buy_token_id,
            self.buy_token_quantity,
            self.sell_token_quantity_remain,
            self.sell_token_quantity_return,
            state,
        )))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DelegationListJson {
    #[serde(rename = "delegatedResource")]
    delegated_resource: Vec<DelegationJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DelegationJson {
    #[serde(deserialize_with = "hex_bytes")]
    from: Vec<u8>,
    #[serde(deserialize_with = "hex_bytes")]
    to: Vec<u8>,
    #[serde(deserialize_with = "flex_i64")]
    frozen_balance_for_bandwidth: i64,
    #[serde(deserialize_with = "flex_i64")]
    frozen_balance_for_energy: i64,
    #[serde(deserialize_with = "flex_i64")]
    expire_time_for_bandwidth: i64,
    #[serde(deserialize_with = "flex_i64")]
    expire_time_for_energy: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DelegationIndexJson {
    #[serde(deserialize_with = "hex_bytes")]
    account: Vec<u8>,
    #[serde(rename = "fromAccounts", deserialize_with = "hex_list")]
    from_accounts: Vec<Vec<u8>>,
    #[serde(rename = "toAccounts", deserialize_with = "hex_list")]
    to_accounts: Vec<Vec<u8>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct NodeListJson {
    nodes: Vec<NodeJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct NodeJson {
    address: Option<PeerJson>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PeerJson {
    #[serde(deserialize_with = "hex_bytes")]
    host: Vec<u8>,
    port: i32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SignWeightJson {
    #[serde(deserialize_with = "hex_list")]
    approved_list: Vec<Vec<u8>>,
    #[serde(deserialize_with = "flex_i64")]
    current_weight: i64,
    permission: PermissionThreshold,
    result: SignResultJson,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PermissionThreshold {
    #[serde(deserialize_with = "flex_i64")]
    threshold: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SignResultJson {
    message: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ApprovedListJson {
    #[serde(deserialize_with = "hex_list")]
    approved_list: Vec<Vec<u8>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PendingIdListJson {
    #[serde(rename = "txId")]
    tx_id: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AccountBalanceJson {
    #[serde(deserialize_with = "flex_i64")]
    balance: i64,
}

#[derive(Deserialize)]
struct RewardJson {
    #[serde(deserialize_with = "flex_i64")]
    reward: i64,
}

#[derive(Deserialize)]
struct BrokerageJson {
    #[serde(deserialize_with = "flex_i64")]
    brokerage: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BurnJson {
    #[serde(deserialize_with = "flex_i64")]
    burn_trx_amount: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NodeInfoJson {
    block: String,
    solidity_block: String,
    #[serde(deserialize_with = "flex_i64")]
    current_connect_count: i64,
}

#[derive(Deserialize)]
struct PriceJson {
    prices: String,
}
