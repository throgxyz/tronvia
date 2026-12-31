//! Verify unsigned node responses and encode signed transaction envelopes.

use prost::Message as _;
use serde_json::{Value, json};
use tron_rpc_types::{RawTransaction, SignedTransaction};

use super::parameters::preserved;
use crate::{
    Error, Result,
    node::{contract::trigger_json, transaction::TransactionJson},
    proto::{self, transaction::contract::ContractType as WireContractType},
};

pub(super) fn decode_unsigned<M: prost::Message + Default + PartialEq>(
    transaction: TransactionJson,
    requested: &M,
    kind: WireContractType,
    fee_limit: i64,
) -> Result<RawTransaction> {
    let tx = transaction.unsigned()?;
    let raw = proto::transaction::Raw::decode(tx.raw_data_bytes()?)?;
    let [contract] = raw.contract.as_slice() else {
        return Err(Error::malformed("node returned more or fewer than one contract"));
    };
    let parameter =
        contract.parameter.as_ref().ok_or_else(|| Error::malformed("contract has no parameter"))?;
    if contract.r#type != kind as i32 || M::decode(parameter.value.as_slice())? != *requested {
        return Err(Error::malformed("node built a different contract than requested"));
    }
    if raw.fee_limit != fee_limit {
        return Err(Error::malformed(
            "node returned a fee_limit different from the requested value",
        ));
    }
    if !raw.data.is_empty()
        || !raw.scripts.is_empty()
        || raw.contract[0].permission_id != 0
        || !raw.contract[0].provider.is_empty()
        || !raw.contract[0].contract_name.is_empty()
    {
        return Err(Error::malformed("node added transaction fields that were not requested"));
    }
    raw_data_json(&raw)?;
    Ok(tx)
}

pub(super) fn transfer_json(contract: &proto::TransferContract) -> Value {
    json!({
        "owner_address": hex::encode(&contract.owner_address),
        "to_address": hex::encode(&contract.to_address),
        "amount": contract.amount,
    })
}

pub(super) fn broadcast_json(signed: &SignedTransaction) -> Result<Value> {
    let tx = proto::Transaction::decode(signed.encode()?)?;
    let raw = tx.raw_data.as_ref().ok_or_else(|| Error::malformed("missing raw_data"))?;
    Ok(json!({
        "visible": false,
        "txID": hex::encode(signed.tx_id()),
        "raw_data_hex": hex::encode(signed.raw().raw_data_bytes()?),
        "raw_data": raw_data_json(raw)?,
        "signature": tx.signature.iter().map(hex::encode).collect::<Vec<_>>(),
    }))
}

fn raw_data_json(raw: &proto::transaction::Raw) -> Result<Value> {
    if !raw.auths.is_empty() {
        return Err(Error::Unsupported("HTTP broadcast with raw_data.auths".into()));
    }
    let contracts = raw.contract.iter().map(contract_json).collect::<Result<Vec<_>>>()?;
    Ok(json!({
        "ref_block_bytes": hex::encode(&raw.ref_block_bytes),
        "ref_block_num": raw.ref_block_num,
        "ref_block_hash": hex::encode(&raw.ref_block_hash),
        "expiration": raw.expiration,
        "data": hex::encode(&raw.data),
        "contract": contracts,
        "scripts": hex::encode(&raw.scripts),
        "timestamp": raw.timestamp,
        "fee_limit": raw.fee_limit,
    }))
}

fn contract_json(contract: &proto::transaction::Contract) -> Result<Value> {
    let parameter =
        contract.parameter.as_ref().ok_or_else(|| Error::malformed("contract has no parameter"))?;
    let bytes = parameter.value.as_slice();
    let (kind, value) = match WireContractType::try_from(contract.r#type) {
        Ok(WireContractType::TransferContract) => {
            let decoded = proto::TransferContract::decode(bytes)?;
            if decoded.encode_to_vec() != bytes {
                return Err(Error::malformed("cannot preserve transfer parameter"));
            }
            (WireContractType::TransferContract, transfer_json(&decoded))
        }
        Ok(WireContractType::TriggerSmartContract) => {
            let decoded = proto::TriggerSmartContract::decode(bytes)?;
            if decoded.encode_to_vec() != bytes {
                return Err(Error::malformed("cannot preserve trigger parameter"));
            }
            (WireContractType::TriggerSmartContract, trigger_json(&decoded))
        }
        Ok(kind) => {
            let value = preserved(kind, bytes)?;
            (kind, value)
        }
        _ => {
            return Err(Error::Unsupported(format!(
                "HTTP broadcast for contract type {}",
                contract.r#type,
            )));
        }
    };
    let kind = kind.as_str_name();
    if parameter.type_url != format!("type.googleapis.com/protocol.{kind}") {
        return Err(Error::malformed("contract parameter type URL disagrees with its type"));
    }
    Ok(json!({
        "type": kind,
        "parameter": {"type_url": parameter.type_url, "value": value},
        "Permission_id": contract.permission_id,
        "provider": hex::encode(&contract.provider),
        "ContractName": hex::encode(&contract.contract_name),
    }))
}
