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
    pub energy_used: Option<i64>,
    #[serde(default)]
    transaction: ConstantTransaction,
}

#[derive(Default, Deserialize)]
struct ConstantTransaction {
    #[serde(default)]
    ret: Vec<ExecutionStatus>,
}

#[derive(Deserialize)]
struct ExecutionStatus {
    ret: Option<String>,
    #[serde(rename = "contractRet")]
    contract_ret: Option<String>,
}

impl ExecutionStatus {
    fn failure(&self) -> Result<Option<&str>> {
        use proto::transaction::result::ContractResult;
        let failed = match self.ret.as_deref() {
            None | Some("SUCESS" | "SUCCESS") => false,
            Some("FAILED") => true,
            Some(name) => {
                return Err(Error::malformed(format!("unknown transaction result: {name}")));
            }
        };
        if let Some(name) = self.contract_ret.as_deref() {
            match ContractResult::from_str_name(name) {
                Some(ContractResult::Default | ContractResult::Success) => {}
                Some(_) => return Ok(Some(name)),
                None => return Err(Error::malformed(format!("unknown contract result: {name}"))),
            }
        }
        Ok(failed.then_some("FAILED"))
    }
}

impl ConstantResponse {
    pub(super) fn into_result(self) -> Result<ConstantCallResult> {
        // The servlet can accept the request even when the VM failed.
        let has_message = !self.result.message.is_empty();
        let (accepted, message) = self.result.into_status()?;
        let mut failure = (!accepted).then_some(message.as_str());
        for status in &self.transaction.ret {
            if let Some(reason) = status.failure()? {
                failure = Some(if has_message { &message } else { reason });
                break;
            }
        }
        if failure.is_none() && message.eq_ignore_ascii_case("REVERT opcode executed") {
            failure = Some(&message);
        }
        let output = self.constant_result.into_iter().next().unwrap_or_default();
        if let Some(reason) = failure
            && output.is_empty()
        {
            return Err(Error::NodeError(reason.to_owned()));
        }
        Ok(ConstantCallResult {
            output: output.into(),
            energy_used: self.energy_used.unwrap_or_default(),
            revert_reason: failure.map(str::to_owned),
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
