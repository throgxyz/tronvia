//! Create-transaction endpoints whose parameter JSON follows the node contract proto.

use prost::Message as _;
use serde_json::json;
use tron_primitives::Trx;
use tron_rpc_types::{RawTransaction, codec, proto};

use super::{
    Wallet,
    abi::abi_entries,
    parameters::{preserved, proposal_request},
};
use crate::{Error, Result};

type Wire = proto::transaction::contract::ContractType;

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
        self.build_contract("participateassetissue", requested, Wire::ParticipateAssetIssueContract)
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
        let body = proposal_request(&requested);
        self.submit_contract("proposalcreate", body, requested, Wire::ProposalCreateContract, 0)
            .await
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
