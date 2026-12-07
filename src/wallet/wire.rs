use serde::Deserialize;
use tron_primitives::{Trx, TxId};
use tron_rpc_types::AccountResource;

use crate::{
    Error, Result,
    node::{contract::NodeResult, transaction::TransactionJson},
};

#[derive(Deserialize)]
pub(super) struct TriggerResponse {
    pub result: NodeResult,
    pub transaction: Option<TransactionJson>,
}

#[derive(Deserialize)]
pub(super) struct BroadcastResponse {
    #[serde(flatten)]
    pub status: NodeResult,
    pub txid: Option<TxId>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct AccountResourceJson {
    free_net_used: i64,
    free_net_limit: i64,
    #[serde(rename = "NetUsed")]
    net_used: i64,
    #[serde(rename = "NetLimit")]
    net_limit: i64,
    #[serde(rename = "EnergyUsed")]
    energy_used: i64,
    #[serde(rename = "EnergyLimit")]
    energy_limit: i64,
    tron_power_used: i64,
    tron_power_limit: i64,
}

impl AccountResourceJson {
    pub(super) fn into_resource(self) -> Result<AccountResource> {
        let mut resource = AccountResource::default();
        resource.free_bandwidth_used = self.free_net_used;
        resource.free_bandwidth_limit = self.free_net_limit;
        resource.bandwidth_used = self.net_used;
        resource.bandwidth_limit = self.net_limit;
        resource.energy_used = self.energy_used;
        resource.energy_limit = self.energy_limit;
        let tron_power = |votes: i64| {
            votes
                .checked_mul(1_000_000)
                .ok_or_else(|| Error::malformed("TRON Power exceeds the supported range"))
                .map(Trx::from_sun_unchecked)
        };
        resource.tron_power_used = tron_power(self.tron_power_used)?;
        resource.tron_power_limit = tron_power(self.tron_power_limit)?;
        Ok(resource)
    }
}

#[derive(Deserialize)]
pub(super) struct ChainParameters {
    #[serde(rename = "chainParameter")]
    pub entries: Vec<ChainParameter>,
}

#[derive(Deserialize)]
pub(super) struct ChainParameter {
    pub key: String,
    #[serde(default)]
    pub value: i64,
}
