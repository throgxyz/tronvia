//! Shared read operations for FullNode, SolidityNode, and PBFT APIs.

mod account;
mod aliases;
mod block;
mod catalog;
pub(crate) mod contract;
mod governance;
mod receipt;
pub(crate) mod transaction;
pub(crate) mod wire;

use std::collections::HashSet;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tron_primitives::{Address, TxId};
use tron_rpc_types::{
    AccountInfo, ConstantCallResult, ReceiptConfirmation, Transaction, TransactionInfo,
    TriggerSmartContract,
};

use self::{
    account::AccountJson,
    contract::{ConstantResponse, EstimateResponse, trigger_json, trigger_proto},
    receipt::ReceiptJson,
    transaction::TransactionJson,
};
use crate::{Error, Result, http::JsonClient};

#[derive(Clone, Copy)]
enum NodeKind {
    FullNode,
    SolidityNode,
    Pbft,
}

impl NodeKind {
    const fn receipt_confirmation(self) -> ReceiptConfirmation {
        match self {
            Self::FullNode | Self::Pbft => ReceiptConfirmation::Included,
            Self::SolidityNode => ReceiptConfirmation::Solidified,
        }
    }

    const fn namespace(self) -> &'static str {
        match self {
            Self::FullNode => "wallet",
            Self::SolidityNode => "walletsolidity",
            Self::Pbft => "walletpbft",
        }
    }
}

#[derive(Clone)]
pub(crate) struct NodeReader {
    client: JsonClient,
    kind: NodeKind,
}

impl NodeReader {
    pub(crate) fn full_node(client: JsonClient) -> Self {
        Self { client, kind: NodeKind::FullNode }
    }

    pub(crate) fn solidity_node(client: JsonClient) -> Self {
        Self { client, kind: NodeKind::SolidityNode }
    }

    pub(crate) fn pbft(client: JsonClient) -> Self {
        Self { client, kind: NodeKind::Pbft }
    }

    async fn json(&self, endpoint: &str, body: Value) -> Result<Value> {
        let path = format!("{}/{endpoint}", self.kind.namespace());
        check_response(self.client.post(&path, body).await?)
    }

    async fn post<T: DeserializeOwned>(&self, endpoint: &str, body: Value) -> Result<T> {
        serde_json::from_value(self.json(endpoint, body).await?).map_err(Error::malformed)
    }

    async fn get<T: DeserializeOwned>(&self, endpoint: &str) -> Result<T> {
        let path = format!("{}/{endpoint}", self.kind.namespace());
        let value = check_response(self.client.get(&path, &json!({})).await?)?;
        serde_json::from_value(value).map_err(Error::malformed)
    }

    async fn lookup<T: DeserializeOwned>(&self, endpoint: &str, tx_id: TxId) -> Result<Option<T>> {
        let value = self.json(endpoint, json!({"value": hex::encode(tx_id)})).await?;
        if value.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(None);
        }
        serde_json::from_value(value).map(Some).map_err(Error::malformed)
    }

    pub(crate) async fn get_account(&self, address: Address) -> Result<AccountInfo> {
        let value =
            self.json("getaccount", json!({"address": address.to_hex(), "visible": false})).await?;
        if value.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(AccountInfo::unactivated(address));
        }
        let account: AccountJson = serde_json::from_value(value).map_err(Error::malformed)?;
        account.into_account(address)
    }

    pub(crate) async fn get_transaction_by_id(&self, tx_id: TxId) -> Result<Option<Transaction>> {
        let response: Option<TransactionJson> = self.lookup("gettransactionbyid", tx_id).await?;
        response.map(|value| value.queried(tx_id)).transpose()
    }

    pub(crate) async fn get_transaction_info(
        &self,
        tx_id: TxId,
    ) -> Result<Option<TransactionInfo>> {
        let response: Option<ReceiptJson> = self.lookup("gettransactioninfobyid", tx_id).await?;
        response
            .map(|value| {
                value
                    .into_receipt(Some(tx_id))
                    .map(|info| info.with_confirmation(self.kind.receipt_confirmation()))
            })
            .transpose()
    }

    pub(crate) async fn get_transaction_infos_by_block(
        &self,
        number: i64,
    ) -> Result<Vec<TransactionInfo>> {
        if number < 0 {
            return Err(Error::invalid("negative block height"));
        }
        let response = self
            .json("gettransactioninfobyblocknum", json!({"num": number, "visible": false}))
            .await?;
        if number == 0 && response.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(Vec::new());
        }
        let receipts: Vec<ReceiptJson> =
            serde_json::from_value(response).map_err(Error::malformed)?;
        let mut seen = HashSet::with_capacity(receipts.len());
        receipts
            .into_iter()
            .map(|receipt| {
                let info = receipt.into_block_receipt(number)?;
                if !seen.insert(info.tx_id) {
                    return Err(Error::malformed("duplicate transaction ID in block receipts"));
                }
                Ok(info.with_confirmation(self.kind.receipt_confirmation()))
            })
            .collect()
    }

    pub(crate) async fn trigger_constant_contract(
        &self,
        params: TriggerSmartContract,
    ) -> Result<ConstantCallResult> {
        self.constant_response(params).await?.into_result()
    }

    pub(crate) async fn constant_energy(&self, params: TriggerSmartContract) -> Result<i64> {
        let response = self.constant_response(params).await?;
        let usage = response.energy_used;
        if let Some(reason) = response.into_result()?.revert_reason {
            return Err(Error::NodeError(reason));
        }
        let energy =
            usage.ok_or_else(|| Error::malformed("missing energy_used in constant call"))?;
        if energy < 0 {
            return Err(Error::malformed("negative energy_used in constant call"));
        }
        Ok(energy)
    }

    async fn constant_response(&self, params: TriggerSmartContract) -> Result<ConstantResponse> {
        self.post("triggerconstantcontract", trigger_json(&trigger_proto(params))).await
    }

    pub(crate) async fn estimate_energy(&self, params: TriggerSmartContract) -> Result<i64> {
        let response: EstimateResponse =
            self.post("estimateenergy", trigger_json(&trigger_proto(params))).await?;
        response.result.check()?;
        let energy =
            response.energy_required.ok_or_else(|| Error::malformed("missing energy_required"))?;
        if energy < 0 {
            return Err(Error::malformed("negative energy_required"));
        }
        Ok(energy)
    }
}

pub(crate) fn check_response(value: Value) -> Result<Value> {
    if let Some(error) = value.get("Error").filter(|error| !error.is_null()) {
        let message = error.as_str().map_or_else(|| error.to_string(), str::to_owned);
        return Err(Error::NodeError(message));
    }
    Ok(value)
}
