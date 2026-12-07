use serde::Deserialize;
use serde_json::{Value, json};
use tron_rpc_types::{ConstantCallResult, TriggerSmartContract};

use super::wire::hex_list;
use crate::{Error, Result, proto};

#[derive(Deserialize)]
pub(crate) struct NodeResult {
    result: Option<bool>,
    #[serde(default)]
    pub(crate) code: String,
    #[serde(default)]
    message: String,
}

impl NodeResult {
    pub(crate) fn into_status(self) -> Result<(bool, String)> {
        if self.result.is_none() && self.code.is_empty() && self.message.is_empty() {
            return Err(Error::malformed("missing node result"));
        }

        let message = hex::decode(&self.message)
            .ok()
            .filter(|bytes| !bytes.is_empty())
            .or_else(|| (!self.message.is_empty()).then(|| self.message.into_bytes()))
            .unwrap_or_else(|| self.code.into_bytes());
        Ok((self.result.unwrap_or_default(), String::from_utf8_lossy(&message).into_owned()))
    }

    pub(crate) fn check(self) -> Result<()> {
        let (accepted, message) = self.into_status()?;
        if !accepted {
            return Err(Error::NodeError(message));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(super) struct ConstantResponse {
    pub result: NodeResult,
    #[serde(default, deserialize_with = "hex_list")]
    pub constant_result: Vec<Vec<u8>>,
    #[serde(default)]
    pub energy_used: i64,
}

impl ConstantResponse {
    pub(super) fn into_result(self) -> Result<ConstantCallResult> {
        let (accepted, message) = self.result.into_status()?;
        let output = self.constant_result.into_iter().next().unwrap_or_default();
        if !accepted && output.is_empty() {
            return Err(Error::NodeError(message));
        }
        Ok(ConstantCallResult {
            output: output.into(),
            energy_used: self.energy_used,
            revert_reason: (!accepted).then_some(message),
        })
    }
}

#[derive(Deserialize)]
pub(super) struct EstimateResponse {
    pub result: NodeResult,
    pub energy_required: Option<i64>,
}

pub(crate) fn trigger_json(contract: &proto::TriggerSmartContract) -> Value {
    json!({
        "owner_address": hex::encode(&contract.owner_address),
        "contract_address": hex::encode(&contract.contract_address),
        "data": hex::encode(&contract.data),
        "call_value": contract.call_value,
        "call_token_value": contract.call_token_value,
        "token_id": contract.token_id,
    })
}

pub(crate) fn trigger_proto(params: TriggerSmartContract) -> proto::TriggerSmartContract {
    proto::TriggerSmartContract {
        owner_address: params.owner_address.as_bytes().to_vec(),
        contract_address: params.contract_address.as_bytes().to_vec(),
        data: params.data.into(),
        call_value: params.call_value.as_sun(),
        call_token_value: params.call_token_value.as_raw(),
        token_id: params.token_id,
    }
}
