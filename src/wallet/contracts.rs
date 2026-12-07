use serde::Deserialize;
use serde_json::{Value, json};
use tron_primitives::Address;
use tron_rpc_types::{SmartContractInfo, codec};

use super::{ContractEnergyPolicy, Wallet};
use crate::{
    Error, Result,
    node::wire::hex_bytes,
    proto::{
        self,
        smart_contract::{
            Abi,
            abi::{
                Entry,
                entry::{EntryType, Param, StateMutabilityType},
            },
        },
    },
};

impl Wallet {
    /// Look up deployed contract metadata and its native TRON ABI.
    pub async fn get_contract(&self, address: Address) -> Result<Option<SmartContractInfo>> {
        let value = self.json("getcontract", contract_request(address)).await?;
        contract_response::<ContractJson>(value)?
            .map(|contract| contract.into_info(address))
            .transpose()
    }

    /// Look up contract metadata, including runtime bytecode when supplied.
    pub async fn get_contract_info(&self, address: Address) -> Result<Option<SmartContractInfo>> {
        let value = self.json("getcontractinfo", contract_request(address)).await?;
        contract_response::<ContractInfoJson>(value)?
            .map(|response| {
                let mut contract = response.smart_contract.into_info(address)?;
                contract.runtime_bytecode =
                    (!response.runtimecode.is_empty()).then(|| response.runtimecode.into());
                Ok(contract)
            })
            .transpose()
    }

    pub(super) async fn contract_energy_policy(
        &self,
        address: Address,
    ) -> Result<ContractEnergyPolicy> {
        let contract: ContractEnergyJson =
            self.post("getcontract", contract_request(address)).await?;
        contract.into_policy(address)
    }
}

fn contract_request(address: Address) -> Value {
    json!({"value": address.to_hex(), "visible": false})
}

fn contract_response<T: serde::de::DeserializeOwned>(value: Value) -> Result<Option<T>> {
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok(None);
    }
    serde_json::from_value(value).map(Some).map_err(Error::malformed)
}

#[derive(Deserialize)]
struct ContractJson {
    #[serde(deserialize_with = "hex_bytes")]
    contract_address: Vec<u8>,
    #[serde(default, deserialize_with = "hex_bytes")]
    origin_address: Vec<u8>,
    #[serde(default, deserialize_with = "hex_bytes")]
    bytecode: Vec<u8>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    abi: Option<AbiJson>,
    #[serde(default)]
    consume_user_resource_percent: i64,
    #[serde(default)]
    origin_energy_limit: i64,
}

impl ContractJson {
    fn into_info(self, requested: Address) -> Result<SmartContractInfo> {
        if self.contract_address != requested.as_bytes() {
            return Err(Error::malformed("node returned a different contract address"));
        }
        if !self.origin_address.is_empty() {
            Address::from_slice(&self.origin_address).map_err(Error::malformed)?;
        }
        let abi = self.abi.map(AbiJson::into_proto).transpose()?;
        Ok(codec::smart_contract_from_proto(proto::SmartContract {
            contract_address: self.contract_address,
            origin_address: self.origin_address,
            bytecode: self.bytecode.into(),
            name: self.name,
            abi,
            consume_user_resource_percent: self.consume_user_resource_percent,
            origin_energy_limit: self.origin_energy_limit,
            ..Default::default()
        }))
    }
}

#[derive(Deserialize)]
struct ContractInfoJson {
    smart_contract: ContractJson,
    #[serde(default, deserialize_with = "hex_bytes")]
    runtimecode: Vec<u8>,
}

#[derive(Deserialize)]
struct AbiJson {
    #[serde(default)]
    entrys: Vec<AbiEntryJson>,
}

impl AbiJson {
    fn into_proto(self) -> Result<Abi> {
        let entrys =
            self.entrys.into_iter().map(AbiEntryJson::into_proto).collect::<Result<_>>()?;
        Ok(Abi { entrys })
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AbiEntryJson {
    anonymous: bool,
    constant: bool,
    name: String,
    inputs: Vec<AbiParamJson>,
    outputs: Vec<AbiParamJson>,
    #[serde(rename = "type")]
    kind: Option<AbiEnum>,
    payable: bool,
    #[serde(rename = "stateMutability", alias = "state_mutability")]
    state_mutability: Option<AbiEnum>,
}

impl AbiEntryJson {
    fn into_proto(self) -> Result<Entry> {
        Ok(Entry {
            anonymous: self.anonymous,
            constant: self.constant,
            name: self.name,
            inputs: self.inputs.into_iter().map(Param::from).collect(),
            outputs: self.outputs.into_iter().map(Param::from).collect(),
            r#type: abi_enum(self.kind, |name| {
                EntryType::from_str_name(name).map(|entry| entry as i32)
            })?,
            payable: self.payable,
            state_mutability: abi_enum(self.state_mutability, |name| {
                StateMutabilityType::from_str_name(name).map(|value| value as i32)
            })?,
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AbiEnum {
    Number(i32),
    Name(String),
}

fn abi_enum(value: Option<AbiEnum>, decode: impl FnOnce(&str) -> Option<i32>) -> Result<i32> {
    match value {
        None => Ok(0),
        Some(AbiEnum::Number(value)) => Ok(value),
        Some(AbiEnum::Name(value)) => decode(&value)
            .ok_or_else(|| Error::malformed(format!("unrecognized ABI enum name {value:?}"))),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AbiParamJson {
    indexed: bool,
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

impl From<AbiParamJson> for Param {
    fn from(value: AbiParamJson) -> Self {
        Self { indexed: value.indexed, name: value.name, r#type: value.kind }
    }
}

#[derive(Deserialize)]
struct ContractEnergyJson {
    #[serde(deserialize_with = "hex_bytes")]
    contract_address: Vec<u8>,
    #[serde(deserialize_with = "hex_bytes")]
    origin_address: Vec<u8>,
    #[serde(default)]
    consume_user_resource_percent: i64,
    #[serde(default)]
    origin_energy_limit: i64,
}

impl ContractEnergyJson {
    fn into_policy(self, requested: Address) -> Result<ContractEnergyPolicy> {
        if self.contract_address != requested.as_bytes() {
            return Err(Error::malformed("node returned a different contract address"));
        }
        let origin = Address::from_slice(&self.origin_address).map_err(Error::malformed)?;
        Ok(ContractEnergyPolicy {
            origin,
            caller_percent: self.consume_user_resource_percent,
            origin_limit: self.origin_energy_limit,
        })
    }
}
