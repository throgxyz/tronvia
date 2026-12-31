//! Contract metadata and ABI encoding for deployment and broadcast.

use serde_json::{Map, Value, json};
use tron_rpc_types::proto;

use crate::{Error, Result};

pub(super) fn smart_contract_json(contract: &proto::SmartContract) -> Result<Value> {
    let mut value = Map::new();
    if !contract.origin_address.is_empty() {
        value.insert("origin_address".into(), json!(hex::encode(&contract.origin_address)));
    }
    if !contract.contract_address.is_empty() {
        value.insert("contract_address".into(), json!(hex::encode(&contract.contract_address)));
    }
    if let Some(abi) = &contract.abi {
        value.insert("abi".into(), json!({"entrys": abi_entries(abi)?}));
    }
    if !contract.bytecode.is_empty() {
        value.insert("bytecode".into(), json!(hex::encode(&contract.bytecode)));
    }
    if contract.call_value != 0 {
        value.insert("call_value".into(), json!(contract.call_value));
    }
    if contract.consume_user_resource_percent != 0 {
        value.insert(
            "consume_user_resource_percent".into(),
            json!(contract.consume_user_resource_percent),
        );
    }
    if !contract.name.is_empty() {
        value.insert("name".into(), json!(contract.name));
    }
    if contract.origin_energy_limit != 0 {
        value.insert("origin_energy_limit".into(), json!(contract.origin_energy_limit));
    }
    if !contract.code_hash.is_empty() {
        value.insert("code_hash".into(), json!(hex::encode(&contract.code_hash)));
    }
    if !contract.trx_hash.is_empty() {
        value.insert("trx_hash".into(), json!(hex::encode(&contract.trx_hash)));
    }
    if contract.version != 0 {
        value.insert("version".into(), json!(contract.version));
    }
    Ok(Value::Object(value))
}

pub(super) fn abi_entries(abi: &proto::smart_contract::Abi) -> Result<Vec<Value>> {
    abi.entrys.iter().map(abi_entry_json).collect()
}

fn abi_entry_json(entry: &proto::smart_contract::abi::Entry) -> Result<Value> {
    let mut value = json!({
        "name": entry.name,
        "inputs": entry.inputs.iter().map(abi_param_json).collect::<Vec<_>>(),
        "outputs": entry.outputs.iter().map(abi_param_json).collect::<Vec<_>>(),
    });
    if entry.anonymous {
        value["anonymous"] = json!(true);
    }
    if entry.constant {
        value["constant"] = json!(true);
    }
    if entry.payable {
        value["payable"] = json!(true);
    }
    if entry.r#type != 0 {
        let name = proto::smart_contract::abi::entry::EntryType::try_from(entry.r#type)
            .map_err(|_| Error::malformed("unknown ABI entry type"))?
            .as_str_name();
        value["type"] = json!(name);
    }
    if entry.state_mutability != 0 {
        let name = proto::smart_contract::abi::entry::StateMutabilityType::try_from(
            entry.state_mutability,
        )
        .map_err(|_| Error::malformed("unknown ABI state mutability"))?
        .as_str_name();
        value["state_mutability"] = json!(name);
    }
    Ok(value)
}

fn abi_param_json(param: &proto::smart_contract::abi::entry::Param) -> Value {
    let mut value = json!({"name": param.name, "type": param.r#type});
    if param.indexed {
        value["indexed"] = json!(true);
    }
    value
}
