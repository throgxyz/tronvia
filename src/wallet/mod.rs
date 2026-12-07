//! FullNode wallet HTTP API and transaction construction.

mod blocks;
mod contracts;
mod create;
pub(crate) mod preflight;
mod queries;
mod reads;
mod shielded;
mod transaction;
mod wire;

use std::collections::HashMap;

pub use queries::AddressValidity;
pub use shielded::{ExpandedSpendingKey, ShieldedAddress, ShieldedPaymentAddress};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tron_primitives::Address;
use tron_rpc_types::{
    AccountInfo, AccountResource, ConstantCallResult, RawTransaction, TriggerSmartContract,
};

use self::{
    preflight::ResourcePreflight,
    wire::{AccountResourceJson, ChainParameters},
};
use crate::{
    Error, PriceSchedule, Result,
    http::JsonClient,
    node::{NodeReader, check_response},
};

/// A handle for a FullNode's wallet API.
#[derive(Clone)]
pub struct Wallet {
    client: JsonClient,
    pub(crate) node: NodeReader,
}

struct ContractEnergyPolicy {
    pub origin: Address,
    pub caller_percent: i64,
    pub origin_limit: i64,
}

impl Wallet {
    pub(crate) fn from_http(client: JsonClient) -> Self {
        Self { node: NodeReader::full_node(client.clone()), client }
    }

    async fn json(&self, endpoint: &str, body: Value) -> Result<Value> {
        check_response(self.client.post(&format!("wallet/{endpoint}"), body).await?)
    }

    async fn post<T: DeserializeOwned>(&self, endpoint: &str, body: Value) -> Result<T> {
        serde_json::from_value(self.json(endpoint, body).await?).map_err(Error::malformed)
    }

    async fn get<T: DeserializeOwned>(&self, endpoint: &str) -> Result<T> {
        let value = self.client.get(&format!("wallet/{endpoint}"), &json!({})).await?;
        serde_json::from_value(check_response(value)?).map_err(Error::malformed)
    }

    /// Look up account state. An absent account is returned as unactivated.
    pub async fn get_account(&self, address: Address) -> Result<AccountInfo> {
        self.node.get_account(address).await
    }

    /// Read account Energy and Bandwidth quotas.
    pub async fn get_account_resource(&self, address: Address) -> Result<AccountResource> {
        let resource: AccountResourceJson = self
            .post("getaccountresource", json!({"address": address.to_hex(), "visible": false}))
            .await?;
        resource.into_resource()
    }

    /// Run a constant contract call against the node's current state.
    pub async fn trigger_constant_contract(
        &self,
        params: TriggerSmartContract,
    ) -> Result<ConstantCallResult> {
        self.node.trigger_constant_contract(params).await
    }

    /// Simulate a contract call and return its Energy use.
    pub async fn estimate_energy_via_constant_call(
        &self,
        params: TriggerSmartContract,
    ) -> Result<i64> {
        let call = self.trigger_constant_contract(params).await?;
        if let Some(reason) = call.revert_reason {
            return Err(Error::NodeError(reason));
        }
        if call.energy_used < 0 {
            return Err(Error::malformed("negative energy_used in constant call"));
        }
        Ok(call.energy_used)
    }

    /// Use the node's dedicated Energy estimator, when enabled.
    pub async fn estimate_energy(&self, params: TriggerSmartContract) -> Result<i64> {
        self.node.estimate_energy(params).await
    }

    /// Read the node's historical Energy price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one unit of Energy.
    pub async fn get_energy_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getenergyprices").await?)
    }

    /// Read the node's historical Bandwidth price schedule.
    ///
    /// Each point's `price_sun` is the sun charged for one byte of Bandwidth.
    pub async fn get_bandwidth_prices(&self) -> Result<PriceSchedule> {
        PriceSchedule::parse(&self.node.price_schedule("getbandwidthprices").await?)
    }

    /// Read current chain parameters.
    pub async fn get_chain_parameters(&self) -> Result<HashMap<String, i64>> {
        let parameters: ChainParameters = self.get("getchainparameters").await?;
        Ok(parameters
            .entries
            .into_iter()
            .map(|parameter| (parameter.key, parameter.value))
            .collect())
    }

    /// Estimate Energy, Bandwidth, and account activation costs before broadcast.
    pub async fn preflight(
        &self,
        tx: &RawTransaction,
        signatures: u64,
    ) -> Result<ResourcePreflight> {
        preflight::preflight(self, tx, signatures).await
    }
}
