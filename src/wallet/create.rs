//! Create-transaction endpoints whose parameter JSON follows the node contract proto.

use prost::Message as _;
use serde_json::{Map, Value, json};
use tron_primitives::Trx;
use tron_rpc_types::{RawTransaction, codec, proto};

use super::Wallet;
use crate::{Error, Result};

type Wire = proto::transaction::contract::ContractType;

pub(super) fn preserved(kind: Wire, bytes: &[u8]) -> Result<Value> {
    let same = |encoded: Vec<u8>| {
        if encoded.as_slice() == bytes {
            Ok(())
        } else {
            Err(Error::malformed("cannot preserve contract parameter"))
        }
    };
    match kind {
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
                value["actives"] = json!(
                    decoded.actives.iter().map(permission_json).collect::<Result<Vec<_>>>()?
                );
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
            let decoded = proto::ProposalCreateContract::decode(bytes)?;
            // protobuf-java encodes map entries in JSON array order. Create and broadcast
            // both emit keys in ascending order so the node rebuilds the signed bytes.
            let encoded = decoded.encode_to_vec();
            let again = proto::ProposalCreateContract::decode(encoded.as_slice())?;
            if again != decoded {
                return Err(Error::malformed("cannot preserve contract parameter"));
            }
            let mut parameters: Vec<_> = decoded.parameters.iter().collect();
            parameters.sort_by_key(|(key, _)| *key);
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "parameters": parameters.into_iter().map(|(key, value)| json!({
                    "key": key,
                    "value": value,
                })).collect::<Vec<_>>(),
            }))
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

impl Wallet {
    /// Ask the node to prepare a Stake 1.0 freeze.
    pub async fn freeze_balance_v1(
        &self,
        params: tron_rpc_types::FreezeBalanceV1Contract,
    ) -> Result<RawTransaction> {
        let requested = proto::FreezeBalanceContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            frozen_balance: params.frozen_balance.as_sun(),
            frozen_duration: params.frozen_duration,
            resource: params.resource.as_i32(),
            receiver_address: params
                .receiver_address
                .map(|address| address.as_bytes().to_vec())
                .unwrap_or_default(),
        };
        self.build_contract("freezebalance", requested, Wire::FreezeBalanceContract).await
    }

    /// Ask the node to prepare a Stake 1.0 unfreeze.
    pub async fn unfreeze_balance_v1(
        &self,
        params: tron_rpc_types::UnfreezeBalanceV1Contract,
    ) -> Result<RawTransaction> {
        let requested = proto::UnfreezeBalanceContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            resource: params.resource.as_i32(),
            receiver_address: params
                .receiver_address
                .map(|address| address.as_bytes().to_vec())
                .unwrap_or_default(),
        };
        self.build_contract("unfreezebalance", requested, Wire::UnfreezeBalanceContract).await
    }

    /// Ask the node to prepare an account-permission update.
    pub async fn update_account_permission(
        &self,
        params: tron_rpc_types::AccountPermissionUpdateContract,
    ) -> Result<RawTransaction> {
        let requested = codec::account_permission_update_to_proto(params);
        self.build_contract(
            "accountpermissionupdate",
            requested,
            Wire::AccountPermissionUpdateContract,
        )
        .await
    }

    /// Ask the node to prepare a contract deployment.
    ///
    /// `fee_limit` is copied onto the unsigned transaction. The ABI is sent as the text of an
    /// entry array, which is the shape `/wallet/deploycontract` parses.
    pub async fn deploy_contract(
        &self,
        params: tron_rpc_types::CreateSmartContract,
        fee_limit: Trx,
    ) -> Result<RawTransaction> {
        let requested = codec::create_smart_contract_to_proto(params);
        preserved(Wire::CreateSmartContract, &requested.encode_to_vec())?;
        let contract = requested
            .new_contract
            .as_ref()
            .ok_or_else(|| Error::malformed("deployment has no contract"))?;
        let abi = contract.abi.as_ref().map(abi_entries).transpose()?.unwrap_or_default();
        let body = json!({
            "owner_address": hex::encode(&requested.owner_address),
            "abi": serde_json::to_string(&abi).map_err(Error::malformed)?,
            "bytecode": hex::encode(&contract.bytecode),
            "call_value": contract.call_value,
            "consume_user_resource_percent": contract.consume_user_resource_percent,
            "origin_energy_limit": contract.origin_energy_limit,
            "name": contract.name,
            "fee_limit": fee_limit.as_sun(),
        });
        self.submit_contract(
            "deploycontract",
            body,
            requested,
            Wire::CreateSmartContract,
            fee_limit.as_sun(),
        )
        .await
    }

    /// Ask the node to prepare a TRC-10 issuance.
    pub async fn create_asset_issue(
        &self,
        params: tron_rpc_types::AssetIssueContract,
    ) -> Result<RawTransaction> {
        let requested = codec::asset_issue_to_proto(params);
        self.build_contract("createassetissue", requested, Wire::AssetIssueContract).await
    }

    /// Ask the node to prepare a TRC-10 ICO purchase.
    pub async fn participate_asset_issue(
        &self,
        params: tron_rpc_types::ParticipateAssetIssueContract,
    ) -> Result<RawTransaction> {
        let requested = codec::participate_asset_issue_to_proto(params);
        self.build_contract(
            "participateassetissue",
            requested,
            Wire::ParticipateAssetIssueContract,
        )
        .await
    }

    /// Ask the node to prepare release of frozen TRC-10 supply.
    pub async fn unfreeze_asset(
        &self,
        params: tron_rpc_types::UnfreezeAssetContract,
    ) -> Result<RawTransaction> {
        let requested = codec::unfreeze_asset_to_proto(params);
        self.build_contract("unfreezeasset", requested, Wire::UnfreezeAssetContract).await
    }

    /// Ask the node to prepare a TRC-10 metadata update.
    pub async fn update_asset(
        &self,
        params: tron_rpc_types::UpdateAssetContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_asset_to_proto(params);
        self.build_contract("updateasset", requested, Wire::UpdateAssetContract).await
    }

    /// Ask the node to prepare activation of an account.
    pub async fn create_account(
        &self,
        params: tron_rpc_types::CreateAccountContract,
    ) -> Result<RawTransaction> {
        let requested = codec::create_account_to_proto(params);
        self.build_contract("createaccount", requested, Wire::AccountCreateContract).await
    }

    /// Ask the node to prepare an account-name update.
    pub async fn update_account(
        &self,
        params: tron_rpc_types::UpdateAccountContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_account_to_proto(params);
        self.build_contract("updateaccount", requested, Wire::AccountUpdateContract).await
    }

    /// Ask the node to prepare a governance proposal.
    pub async fn proposal_create(
        &self,
        params: tron_rpc_types::ProposalCreateContract,
    ) -> Result<RawTransaction> {
        let requested = codec::proposal_create_to_proto(params);
        self.build_contract("proposalcreate", requested, Wire::ProposalCreateContract).await
    }

    /// Ask the node to prepare a governance vote.
    pub async fn proposal_approve(
        &self,
        params: tron_rpc_types::ProposalApproveContract,
    ) -> Result<RawTransaction> {
        let requested = codec::proposal_approve_to_proto(params);
        self.build_contract("proposalapprove", requested, Wire::ProposalApproveContract).await
    }

    /// Ask the node to prepare cancellation of a governance proposal.
    pub async fn proposal_delete(
        &self,
        params: tron_rpc_types::ProposalDeleteContract,
    ) -> Result<RawTransaction> {
        let requested = codec::proposal_delete_to_proto(params);
        self.build_contract("proposaldelete", requested, Wire::ProposalDeleteContract).await
    }

    /// Ask the node to prepare a super-representative application.
    pub async fn create_witness(
        &self,
        params: tron_rpc_types::CreateWitnessContract,
    ) -> Result<RawTransaction> {
        let requested = codec::create_witness_to_proto(params);
        self.build_contract("createwitness", requested, Wire::WitnessCreateContract).await
    }

    /// Ask the node to prepare a super-representative URL update.
    pub async fn update_witness(
        &self,
        params: tron_rpc_types::UpdateWitnessContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_witness_to_proto(params);
        self.build_contract("updatewitness", requested, Wire::WitnessUpdateContract).await
    }

    /// Ask the node to prepare a brokerage update.
    pub async fn update_brokerage(
        &self,
        params: tron_rpc_types::UpdateBrokerageContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_brokerage_to_proto(params);
        self.build_contract("updateBrokerage", requested, Wire::UpdateBrokerageContract).await
    }

    /// Ask the node to prepare an account-id assignment.
    pub async fn set_account_id(
        &self,
        params: tron_rpc_types::SetAccountIdContract,
    ) -> Result<RawTransaction> {
        let requested = codec::set_account_id_to_proto(params);
        self.build_contract("setaccountid", requested, Wire::SetAccountIdContract).await
    }

    /// Ask the node to prepare clearing a contract ABI.
    pub async fn clear_contract_abi(
        &self,
        params: tron_rpc_types::ClearContractAbiContract,
    ) -> Result<RawTransaction> {
        let requested = codec::clear_contract_abi_to_proto(params);
        self.build_contract("clearabi", requested, Wire::ClearAbiContract).await
    }

    /// Ask the node to prepare a contract user-energy percentage update.
    pub async fn update_setting(
        &self,
        params: tron_rpc_types::UpdateSettingContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_setting_to_proto(params);
        self.build_contract("updatesetting", requested, Wire::UpdateSettingContract).await
    }

    /// Ask the node to prepare a contract origin-energy limit update.
    pub async fn update_energy_limit(
        &self,
        params: tron_rpc_types::UpdateEnergyLimitContract,
    ) -> Result<RawTransaction> {
        let requested = codec::update_energy_limit_to_proto(params);
        self.build_contract("updateenergylimit", requested, Wire::UpdateEnergyLimitContract).await
    }

    /// Ask the node to prepare creation of a Bancor exchange pair.
    pub async fn exchange_create(
        &self,
        params: tron_rpc_types::ExchangeCreateContract,
    ) -> Result<RawTransaction> {
        let requested = codec::exchange_create_to_proto(params);
        self.build_contract("exchangecreate", requested, Wire::ExchangeCreateContract).await
    }

    /// Ask the node to prepare a Bancor liquidity deposit.
    pub async fn exchange_inject(
        &self,
        params: tron_rpc_types::ExchangeInjectContract,
    ) -> Result<RawTransaction> {
        let requested = codec::exchange_inject_to_proto(params);
        self.build_contract("exchangeinject", requested, Wire::ExchangeInjectContract).await
    }

    /// Ask the node to prepare a Bancor liquidity withdrawal.
    pub async fn exchange_withdraw(
        &self,
        params: tron_rpc_types::ExchangeWithdrawContract,
    ) -> Result<RawTransaction> {
        let requested = codec::exchange_withdraw_to_proto(params);
        self.build_contract("exchangewithdraw", requested, Wire::ExchangeWithdrawContract).await
    }

    /// Ask the node to prepare a Bancor trade.
    pub async fn exchange_transaction(
        &self,
        params: tron_rpc_types::ExchangeTransactionContract,
    ) -> Result<RawTransaction> {
        let requested = codec::exchange_transaction_to_proto(params);
        self.build_contract("exchangetransaction", requested, Wire::ExchangeTransactionContract)
            .await
    }

    /// Ask the node to prepare a market sell order.
    pub async fn market_sell_asset(
        &self,
        params: tron_rpc_types::MarketSellAssetContract,
    ) -> Result<RawTransaction> {
        let requested = codec::market_sell_asset_to_proto(params);
        self.build_contract("marketsellasset", requested, Wire::MarketSellAssetContract).await
    }

    /// Ask the node to prepare cancellation of a market order.
    pub async fn market_cancel_order(
        &self,
        params: tron_rpc_types::MarketCancelOrderContract,
    ) -> Result<RawTransaction> {
        let requested = codec::market_cancel_order_to_proto(params);
        self.build_contract("marketcancelorder", requested, Wire::MarketCancelOrderContract).await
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

fn smart_contract_json(contract: &proto::SmartContract) -> Result<Value> {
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

fn abi_entries(abi: &proto::smart_contract::Abi) -> Result<Vec<Value>> {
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

#[cfg(test)]
mod tests {
    use prost::Message as _;
    use tron_rpc_types::proto;

    use super::{Wire, preserved};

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
