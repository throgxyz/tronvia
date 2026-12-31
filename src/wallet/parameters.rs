//! Convert contract parameters to node JSON without changing their protobuf encoding.

use std::collections::HashSet;

use prost::Message as _;
use serde_json::{Map, Value, json};
use tron_rpc_types::proto;

use super::abi::smart_contract_json;
use crate::{Error, Result};

type Wire = proto::transaction::contract::ContractType;

// A protobuf map is a sequence of entry messages. Keep the sequence intact
// because java-tron reconstructs signed parameters in the JSON array order.
#[derive(Clone, PartialEq, prost::Message)]
struct OrderedProposal {
    #[prost(bytes = "vec", tag = "1")]
    owner_address: Vec<u8>,
    #[prost(message, repeated, tag = "2")]
    parameters: Vec<ProposalEntry>,
}

#[derive(Clone, PartialEq, prost::Message, serde::Serialize)]
struct ProposalEntry {
    // Java map entries encode both fields even when their value is zero.
    #[prost(int64, required, tag = "1")]
    key: i64,
    #[prost(int64, required, tag = "2")]
    value: i64,
}

fn proposal_json(owner: &[u8], parameters: &[ProposalEntry]) -> Value {
    json!({"owner_address": hex::encode(owner), "parameters": parameters})
}

pub(super) fn proposal_request(requested: &proto::ProposalCreateContract) -> Value {
    let mut parameters: Vec<_> =
        requested.parameters.iter().map(|(&key, &value)| ProposalEntry { key, value }).collect();
    parameters.sort_unstable_by_key(|entry| entry.key);
    proposal_json(&requested.owner_address, &parameters)
}

pub(super) fn preserved(kind: Wire, bytes: &[u8]) -> Result<Value> {
    let same = |encoded: Vec<u8>| {
        if encoded.as_slice() == bytes {
            Ok(())
        } else {
            Err(Error::malformed("cannot preserve contract parameter"))
        }
    };
    match kind {
        Wire::FreezeBalanceV2Contract => {
            let decoded = proto::FreezeBalanceV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "frozen_balance": decoded.frozen_balance,
                "resource": resource_name(decoded.resource)?,
            }))
        }
        Wire::UnfreezeBalanceV2Contract => {
            let decoded = proto::UnfreezeBalanceV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "unfreeze_balance": decoded.unfreeze_balance,
                "resource": resource_name(decoded.resource)?,
            }))
        }
        Wire::DelegateResourceContract => {
            let decoded = proto::DelegateResourceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "resource": resource_name(decoded.resource)?,
                "balance": decoded.balance,
                "receiver_address": hex::encode(&decoded.receiver_address),
                "lock": decoded.lock,
                "lock_period": decoded.lock_period,
            }))
        }
        Wire::UnDelegateResourceContract => {
            let decoded = proto::UnDelegateResourceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "resource": resource_name(decoded.resource)?,
                "balance": decoded.balance,
                "receiver_address": hex::encode(&decoded.receiver_address),
            }))
        }
        Wire::VoteWitnessContract => {
            let decoded = proto::VoteWitnessContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            let votes = decoded
                .votes
                .iter()
                .map(|vote| {
                    json!({
                        "vote_address": hex::encode(&vote.vote_address),
                        "vote_count": vote.vote_count,
                    })
                })
                .collect::<Vec<_>>();
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "votes": votes,
                "support": decoded.support,
            }))
        }
        Wire::TransferAssetContract => {
            let decoded = proto::TransferAssetContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "to_address": hex::encode(&decoded.to_address),
                "asset_name": hex::encode(&decoded.asset_name),
                "amount": decoded.amount,
            }))
        }
        Wire::WithdrawExpireUnfreezeContract => {
            let decoded = proto::WithdrawExpireUnfreezeContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        Wire::CancelAllUnfreezeV2Contract => {
            let decoded = proto::CancelAllUnfreezeV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        Wire::WithdrawBalanceContract => {
            let decoded = proto::WithdrawBalanceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        Wire::FreezeBalanceContract => {
            let decoded = proto::FreezeBalanceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            let mut value = json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "frozen_balance": decoded.frozen_balance,
                "frozen_duration": decoded.frozen_duration,
                "resource": resource_name(decoded.resource)?,
            });
            if !decoded.receiver_address.is_empty() {
                value["receiver_address"] = json!(hex::encode(&decoded.receiver_address));
            }
            Ok(value)
        }
        Wire::UnfreezeBalanceContract => {
            let decoded = proto::UnfreezeBalanceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            let mut value = json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "resource": resource_name(decoded.resource)?,
            });
            if !decoded.receiver_address.is_empty() {
                value["receiver_address"] = json!(hex::encode(&decoded.receiver_address));
            }
            Ok(value)
        }
        Wire::AccountPermissionUpdateContract => {
            let decoded = proto::AccountPermissionUpdateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            let mut value = json!({"owner_address": hex::encode(&decoded.owner_address)});
            if let Some(owner) = &decoded.owner {
                value["owner"] = permission_json(owner)?;
            }
            if let Some(witness) = &decoded.witness {
                value["witness"] = permission_json(witness)?;
            }
            if !decoded.actives.is_empty() {
                value["actives"] =
                    json!(decoded.actives.iter().map(permission_json).collect::<Result<Vec<_>>>()?);
            }
            Ok(value)
        }
        Wire::AssetIssueContract => {
            let decoded = proto::AssetIssueContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "name": hex::encode(&decoded.name),
                "abbr": hex::encode(&decoded.abbr),
                "total_supply": decoded.total_supply,
                "frozen_supply": decoded.frozen_supply.iter().map(|supply| json!({
                    "frozen_amount": supply.frozen_amount,
                    "frozen_days": supply.frozen_days,
                })).collect::<Vec<_>>(),
                "trx_num": decoded.trx_num,
                "precision": decoded.precision,
                "num": decoded.num,
                "start_time": decoded.start_time,
                "end_time": decoded.end_time,
                "description": hex::encode(&decoded.description),
                "url": hex::encode(&decoded.url),
                "free_asset_net_limit": decoded.free_asset_net_limit,
                "public_free_asset_net_limit": decoded.public_free_asset_net_limit,
            }))
        }
        Wire::ParticipateAssetIssueContract => {
            let decoded = proto::ParticipateAssetIssueContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "to_address": hex::encode(&decoded.to_address),
                "asset_name": hex::encode(&decoded.asset_name),
                "amount": decoded.amount,
            }))
        }
        Wire::UnfreezeAssetContract => {
            let decoded = proto::UnfreezeAssetContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        Wire::UpdateAssetContract => {
            let decoded = proto::UpdateAssetContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "description": hex::encode(&decoded.description),
                "url": hex::encode(&decoded.url),
                "new_limit": decoded.new_limit,
                "new_public_limit": decoded.new_public_limit,
            }))
        }
        Wire::AccountCreateContract => {
            let decoded = proto::AccountCreateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "account_address": hex::encode(&decoded.account_address),
            }))
        }
        Wire::AccountUpdateContract => {
            let decoded = proto::AccountUpdateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "account_name": hex::encode(&decoded.account_name),
                "owner_address": hex::encode(&decoded.owner_address),
            }))
        }
        Wire::ProposalCreateContract => {
            let proposal = OrderedProposal::decode(bytes)?;
            same(proposal.encode_to_vec())?;
            let mut keys = HashSet::new();
            if proposal.parameters.iter().any(|entry| !keys.insert(entry.key)) {
                return Err(Error::malformed("duplicate proposal parameter key"));
            }
            Ok(proposal_json(&proposal.owner_address, &proposal.parameters))
        }
        Wire::ProposalApproveContract => {
            let decoded = proto::ProposalApproveContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "proposal_id": decoded.proposal_id,
                "is_add_approval": decoded.is_add_approval,
            }))
        }
        Wire::ProposalDeleteContract => {
            let decoded = proto::ProposalDeleteContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "proposal_id": decoded.proposal_id,
            }))
        }
        Wire::WitnessCreateContract => {
            let decoded = proto::WitnessCreateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "url": hex::encode(&decoded.url),
            }))
        }
        Wire::WitnessUpdateContract => {
            let decoded = proto::WitnessUpdateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "update_url": hex::encode(&decoded.update_url),
            }))
        }
        Wire::UpdateBrokerageContract => {
            let decoded = proto::UpdateBrokerageContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "brokerage": decoded.brokerage,
            }))
        }
        Wire::SetAccountIdContract => {
            let decoded = proto::SetAccountIdContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "account_id": hex::encode(&decoded.account_id),
                "owner_address": hex::encode(&decoded.owner_address),
            }))
        }
        Wire::ClearAbiContract => {
            let decoded = proto::ClearAbiContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "contract_address": hex::encode(&decoded.contract_address),
            }))
        }
        Wire::UpdateSettingContract => {
            let decoded = proto::UpdateSettingContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "contract_address": hex::encode(&decoded.contract_address),
                "consume_user_resource_percent": decoded.consume_user_resource_percent,
            }))
        }
        Wire::UpdateEnergyLimitContract => {
            let decoded = proto::UpdateEnergyLimitContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "contract_address": hex::encode(&decoded.contract_address),
                "origin_energy_limit": decoded.origin_energy_limit,
            }))
        }
        Wire::ExchangeCreateContract => {
            let decoded = proto::ExchangeCreateContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "first_token_id": hex::encode(&decoded.first_token_id),
                "first_token_balance": decoded.first_token_balance,
                "second_token_id": hex::encode(&decoded.second_token_id),
                "second_token_balance": decoded.second_token_balance,
            }))
        }
        Wire::ExchangeInjectContract => {
            let decoded = proto::ExchangeInjectContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "exchange_id": decoded.exchange_id,
                "token_id": hex::encode(&decoded.token_id),
                "quant": decoded.quant,
            }))
        }
        Wire::ExchangeWithdrawContract => {
            let decoded = proto::ExchangeWithdrawContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "exchange_id": decoded.exchange_id,
                "token_id": hex::encode(&decoded.token_id),
                "quant": decoded.quant,
            }))
        }
        Wire::ExchangeTransactionContract => {
            let decoded = proto::ExchangeTransactionContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "exchange_id": decoded.exchange_id,
                "token_id": hex::encode(&decoded.token_id),
                "quant": decoded.quant,
                "expected": decoded.expected,
            }))
        }
        Wire::MarketSellAssetContract => {
            let decoded = proto::MarketSellAssetContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "sell_token_id": hex::encode(&decoded.sell_token_id),
                "sell_token_quantity": decoded.sell_token_quantity,
                "buy_token_id": hex::encode(&decoded.buy_token_id),
                "buy_token_quantity": decoded.buy_token_quantity,
            }))
        }
        Wire::MarketCancelOrderContract => {
            let decoded = proto::MarketCancelOrderContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "order_id": hex::encode(&decoded.order_id),
            }))
        }
        Wire::CreateSmartContract => {
            let decoded = proto::CreateSmartContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            let contract = decoded
                .new_contract
                .as_ref()
                .ok_or_else(|| Error::malformed("deployment has no contract"))?;
            let mut value = Map::new();
            value.insert("owner_address".into(), json!(hex::encode(&decoded.owner_address)));
            value.insert("new_contract".into(), smart_contract_json(contract)?);
            if decoded.call_token_value != 0 {
                value.insert("call_token_value".into(), json!(decoded.call_token_value));
            }
            if decoded.token_id != 0 {
                value.insert("token_id".into(), json!(decoded.token_id));
            }
            Ok(Value::Object(value))
        }
        kind => Err(Error::Unsupported(format!("HTTP contract JSON for {}", kind.as_str_name()))),
    }
}

fn resource_name(code: i32) -> Result<&'static str> {
    match code {
        0 => Ok("BANDWIDTH"),
        1 => Ok("ENERGY"),
        2 => Ok("TRON_POWER"),
        _ => Err(Error::malformed("unknown resource code")),
    }
}

fn permission_json(permission: &proto::Permission) -> Result<Value> {
    let kind = proto::permission::PermissionType::try_from(permission.r#type)
        .map_err(|_| Error::malformed("unknown permission type"))?
        .as_str_name();
    let mut value = json!({
        "type": kind,
        "id": permission.id,
        "permission_name": permission.permission_name,
        "threshold": permission.threshold,
        "keys": permission.keys.iter().map(|key| json!({
            "address": hex::encode(&key.address),
            "weight": key.weight,
        })).collect::<Vec<_>>(),
    });
    if permission.parent_id != 0 {
        value["parent_id"] = json!(permission.parent_id);
    }
    if !permission.operations.is_empty() {
        value["operations"] = json!(hex::encode(&permission.operations));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use prost::Message as _;
    use tron_rpc_types::proto;

    use super::{Wire, preserved};

    #[test]
    fn proposal_rejects_lossy_encoding_and_preserves_zero_fields() {
        let mut proposal = super::OrderedProposal {
            owner_address: vec![0x41; 21],
            parameters: vec![super::ProposalEntry { key: 0, value: 0 }],
        };
        let kind = Wire::ProposalCreateContract;
        let mut bytes = proposal.encode_to_vec();
        let value = preserved(kind, &bytes).unwrap();
        assert_eq!(value["parameters"], serde_json::json!([{"key":0, "value":0}]));
        bytes.extend_from_slice(&[0x18, 0x01]);
        assert!(preserved(kind, &bytes).is_err());
        proposal.parameters.push(super::ProposalEntry { key: 0, value: 1 });
        assert!(preserved(kind, &proposal.encode_to_vec()).is_err());
    }

    #[test]
    fn deployment_broadcast_json_names_abi_entries() {
        let contract = proto::CreateSmartContract {
            owner_address: vec![0x41],
            new_contract: Some(proto::SmartContract {
                origin_address: vec![0x41],
                bytecode: vec![0x60].into(),
                name: "Counter".into(),
                abi: Some(proto::smart_contract::Abi {
                    entrys: vec![proto::smart_contract::abi::Entry {
                        name: "get".into(),
                        r#type: 2,
                        state_mutability: 2,
                        inputs: vec![proto::smart_contract::abi::entry::Param {
                            name: "who".into(),
                            r#type: "address".into(),
                            indexed: true,
                        }],
                        ..Default::default()
                    }],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let value = preserved(Wire::CreateSmartContract, &contract.encode_to_vec()).unwrap();
        let entry = &value["new_contract"]["abi"]["entrys"][0];
        assert_eq!(entry["type"], "Function");
        assert_eq!(entry["state_mutability"], "View");
        assert_eq!(entry["name"], "get");
        assert_eq!(entry["inputs"][0]["indexed"], true);
        assert_eq!(entry["inputs"][0]["type"], "address");
    }
}
