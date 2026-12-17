use prost::Message as _;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tron_primitives::{Trx, TxId};
use tron_rpc_types::{
    ContractType, RawTransaction, SignedTransaction, Transaction, TransactionInfo,
    TransactionRequest, TransferContract, TriggerSmartContract, codec,
};

use super::{
    Wallet,
    wire::{BroadcastResponse, TriggerResponse},
};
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

fn preserved_parameter(
    kind: proto::transaction::contract::ContractType,
    bytes: &[u8],
) -> Result<Value> {
    let resource = |code: i32| match code {
        0 => Ok("BANDWIDTH"),
        1 => Ok("ENERGY"),
        2 => Ok("TRON_POWER"),
        _ => Err(Error::malformed("unknown resource code")),
    };
    let same = |encoded: Vec<u8>| {
        if encoded.as_slice() == bytes {
            Ok(())
        } else {
            Err(Error::malformed("cannot preserve contract parameter"))
        }
    };
    match kind {
        proto::transaction::contract::ContractType::FreezeBalanceV2Contract => {
            let decoded = proto::FreezeBalanceV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "frozen_balance": decoded.frozen_balance,
                "resource": resource(decoded.resource)?,
            }))
        }
        proto::transaction::contract::ContractType::UnfreezeBalanceV2Contract => {
            let decoded = proto::UnfreezeBalanceV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "unfreeze_balance": decoded.unfreeze_balance,
                "resource": resource(decoded.resource)?,
            }))
        }
        proto::transaction::contract::ContractType::DelegateResourceContract => {
            let decoded = proto::DelegateResourceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "resource": resource(decoded.resource)?,
                "balance": decoded.balance,
                "receiver_address": hex::encode(&decoded.receiver_address),
                "lock": decoded.lock,
                "lock_period": decoded.lock_period,
            }))
        }
        proto::transaction::contract::ContractType::UnDelegateResourceContract => {
            let decoded = proto::UnDelegateResourceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "resource": resource(decoded.resource)?,
                "balance": decoded.balance,
                "receiver_address": hex::encode(&decoded.receiver_address),
            }))
        }
        proto::transaction::contract::ContractType::VoteWitnessContract => {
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
        proto::transaction::contract::ContractType::TransferAssetContract => {
            let decoded = proto::TransferAssetContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({
                "owner_address": hex::encode(&decoded.owner_address),
                "to_address": hex::encode(&decoded.to_address),
                "asset_name": hex::encode(&decoded.asset_name),
                "amount": decoded.amount,
            }))
        }
        proto::transaction::contract::ContractType::WithdrawExpireUnfreezeContract => {
            let decoded = proto::WithdrawExpireUnfreezeContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        proto::transaction::contract::ContractType::CancelAllUnfreezeV2Contract => {
            let decoded = proto::CancelAllUnfreezeV2Contract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        proto::transaction::contract::ContractType::WithdrawBalanceContract => {
            let decoded = proto::WithdrawBalanceContract::decode(bytes)?;
            same(decoded.encode_to_vec())?;
            Ok(json!({"owner_address": hex::encode(&decoded.owner_address)}))
        }
        kind => super::create::preserved(kind, bytes),
    }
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
            let value = preserved_parameter(kind, bytes)?;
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

impl Wallet {
    /// Ask the node to prepare an unsigned TRX transfer.
    pub async fn transfer_trx(&self, params: TransferContract) -> Result<RawTransaction> {
        let requested = codec::transfer_to_proto(params);
        let tx: TransactionJson = self.post("createtransaction", transfer_json(&requested)).await?;
        decode_unsigned(
            tx,
            &requested,
            proto::transaction::contract::ContractType::TransferContract,
            0,
        )
    }

    /// Ask the node to prepare an unsigned state-changing call with a fee cap in TRX.
    pub async fn trigger_smart_contract(
        &self,
        params: TriggerSmartContract,
        fee_limit: Trx,
    ) -> Result<RawTransaction> {
        let requested = codec::trigger_smart_contract_to_proto(params);
        let mut body = trigger_json(&requested);
        body["fee_limit"] = fee_limit.as_sun().into();
        let response: TriggerResponse = self.post("triggersmartcontract", body).await?;
        response.result.check()?;
        let tx =
            response.transaction.ok_or_else(|| Error::malformed("missing trigger transaction"))?;
        decode_unsigned(
            tx,
            &requested,
            proto::transaction::contract::ContractType::TriggerSmartContract,
            fee_limit.as_sun(),
        )
    }

    /// Build an unsigned transaction for a contract type this wallet can submit.
    ///
    /// Contract calls require `fee_limit`. The other supported types use the node's create
    /// endpoint.
    pub async fn build_transaction(&self, request: &TransactionRequest) -> Result<RawTransaction> {
        let mut tx = match &request.contract {
            Some(ContractType::Transfer(transfer)) => self.transfer_trx(transfer.clone()).await?,
            Some(ContractType::TriggerSmartContract(trigger)) => {
                let limit = request
                    .fee_limit
                    .ok_or_else(|| Error::invalid("contract call requires fee_limit"))?;
                self.trigger_smart_contract(trigger.clone(), limit).await?
            }
            Some(ContractType::FreezeBalanceV2(params)) => {
                self.freeze_balance_v2(params.clone()).await?
            }
            Some(ContractType::UnfreezeBalanceV2(params)) => {
                self.unfreeze_balance_v2(params.clone()).await?
            }
            Some(ContractType::DelegateResource(params)) => {
                self.delegate_resource(params.clone()).await?
            }
            Some(ContractType::UnDelegateResource(params)) => {
                self.undelegate_resource(params.clone()).await?
            }
            Some(ContractType::WithdrawExpireUnfreeze(params)) => {
                self.withdraw_expire_unfreeze(params.clone()).await?
            }
            Some(ContractType::CancelAllUnfreezeV2(params)) => {
                self.cancel_all_unfreeze_v2(params.clone()).await?
            }
            Some(ContractType::WithdrawBalance(params)) => {
                self.withdraw_balance(params.clone()).await?
            }
            Some(ContractType::VoteWitness(params)) => self.vote_witness(params.clone()).await?,
            Some(ContractType::TransferAsset(params)) => {
                self.transfer_asset(params.clone()).await?
            }
            Some(ContractType::FreezeBalanceV1(params)) => {
                self.freeze_balance_v1(params.clone()).await?
            }
            Some(ContractType::UnfreezeBalanceV1(params)) => {
                self.unfreeze_balance_v1(params.clone()).await?
            }
            Some(ContractType::AccountPermissionUpdate(params)) => {
                self.update_account_permission(params.clone()).await?
            }
            Some(ContractType::CreateSmartContract(params)) => {
                let limit = request
                    .fee_limit
                    .ok_or_else(|| Error::invalid("contract deployment requires fee_limit"))?;
                self.deploy_contract(params.clone(), limit).await?
            }
            Some(ContractType::AssetIssue(params)) => {
                self.create_asset_issue(params.clone()).await?
            }
            Some(ContractType::ParticipateAssetIssue(params)) => {
                self.participate_asset_issue(params.clone()).await?
            }
            Some(ContractType::UnfreezeAsset(params)) => {
                self.unfreeze_asset(params.clone()).await?
            }
            Some(ContractType::UpdateAsset(params)) => self.update_asset(params.clone()).await?,
            Some(ContractType::CreateAccount(params)) => {
                self.create_account(params.clone()).await?
            }
            Some(ContractType::UpdateAccount(params)) => {
                self.update_account(params.clone()).await?
            }
            Some(ContractType::ProposalCreate(params)) => {
                self.proposal_create(params.clone()).await?
            }
            Some(ContractType::ProposalApprove(params)) => {
                self.proposal_approve(params.clone()).await?
            }
            Some(ContractType::ProposalDelete(params)) => {
                self.proposal_delete(params.clone()).await?
            }
            Some(ContractType::CreateWitness(params)) => {
                self.create_witness(params.clone()).await?
            }
            Some(ContractType::UpdateWitness(params)) => {
                self.update_witness(params.clone()).await?
            }
            Some(ContractType::UpdateBrokerage(params)) => {
                self.update_brokerage(params.clone()).await?
            }
            Some(ContractType::SetAccountId(params)) => self.set_account_id(params.clone()).await?,
            Some(ContractType::ClearContractAbi(params)) => {
                self.clear_contract_abi(params.clone()).await?
            }
            Some(ContractType::UpdateSetting(params)) => {
                self.update_setting(params.clone()).await?
            }
            Some(ContractType::UpdateEnergyLimit(params)) => {
                self.update_energy_limit(params.clone()).await?
            }
            Some(ContractType::ExchangeCreate(params)) => {
                self.exchange_create(params.clone()).await?
            }
            Some(ContractType::ExchangeInject(params)) => {
                self.exchange_inject(params.clone()).await?
            }
            Some(ContractType::ExchangeWithdraw(params)) => {
                self.exchange_withdraw(params.clone()).await?
            }
            Some(ContractType::ExchangeTransaction(params)) => {
                self.exchange_transaction(params.clone()).await?
            }
            Some(ContractType::MarketSellAsset(params)) => {
                self.market_sell_asset(params.clone()).await?
            }
            Some(ContractType::MarketCancelOrder(params)) => {
                self.market_cancel_order(params.clone()).await?
            }
            None => return Err(Error::invalid("missing transaction contract")),
        };
        tx.apply_request_fields(request)?;
        Ok(tx)
    }

    /// Submit an already-signed transaction once, returning its local ID.
    ///
    /// If the outcome is uncertain, the error retains that same ID for lookup.
    pub async fn broadcast(&self, tx: &SignedTransaction) -> Result<TxId> {
        tx.validate_for_broadcast().map_err(Error::invalid)?;
        let request = broadcast_json(tx)?;
        self.submit_broadcast("broadcasttransaction", request, tx.tx_id()).await
    }

    /// Submit the signed Protobuf envelope through `/wallet/broadcasthex`.
    ///
    /// The endpoint must be supported by the configured FullNode or gateway.
    /// An unconfirmed response carries the locally computed transaction ID.
    pub async fn broadcast_hex(&self, tx: &SignedTransaction) -> Result<TxId> {
        tx.validate_for_broadcast().map_err(Error::invalid)?;
        let request = json!({"transaction": hex::encode(tx.encode()?)});
        self.submit_broadcast("broadcasthex", request, tx.tx_id()).await
    }

    async fn submit_broadcast(&self, endpoint: &str, request: Value, tx_id: TxId) -> Result<TxId> {
        let response = self.post(endpoint, request).await;
        let result = match response {
            Ok(reply) => validate_broadcast(reply, tx_id),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => Ok(tx_id),
            Err(source @ (Error::NodeError(_) | Error::InvalidInput(_))) => Err(source),
            Err(source)
                if matches!(
                    source.status_code(),
                    Some(
                        StatusCode::BAD_REQUEST
                            | StatusCode::UNAUTHORIZED
                            | StatusCode::FORBIDDEN
                            | StatusCode::UNPROCESSABLE_ENTITY
                    )
                ) =>
            {
                Err(source)
            }
            Err(source) => Err(Error::BroadcastUnconfirmed { tx_id, source: Box::new(source) }),
        }
    }

    /// Look up the transaction bytes and signatures. The returned ID is checked.
    pub async fn get_transaction_by_id(&self, tx_id: TxId) -> Result<Option<Transaction>> {
        self.node.get_transaction_by_id(tx_id).await
    }

    /// Look up an execution receipt by transaction ID.
    pub async fn get_transaction_info(&self, tx_id: TxId) -> Result<Option<TransactionInfo>> {
        self.node.get_transaction_info(tx_id).await
    }

    /// Ask the node to prepare a Stake 2.0 freeze.
    pub async fn freeze_balance_v2(
        &self,
        params: tron_rpc_types::FreezeBalanceV2Contract,
    ) -> Result<RawTransaction> {
        let requested = proto::FreezeBalanceV2Contract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            frozen_balance: params.frozen_balance.as_sun(),
            resource: params.resource.as_i32(),
        };
        self.build_contract(
            "freezebalancev2",
            requested,
            proto::transaction::contract::ContractType::FreezeBalanceV2Contract,
        )
        .await
    }

    /// Ask the node to prepare a Stake 2.0 unfreeze.
    pub async fn unfreeze_balance_v2(
        &self,
        params: tron_rpc_types::UnfreezeBalanceV2Contract,
    ) -> Result<RawTransaction> {
        let requested = proto::UnfreezeBalanceV2Contract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            unfreeze_balance: params.unfreeze_balance.as_sun(),
            resource: params.resource.as_i32(),
        };
        self.build_contract(
            "unfreezebalancev2",
            requested,
            proto::transaction::contract::ContractType::UnfreezeBalanceV2Contract,
        )
        .await
    }

    /// Ask the node to prepare a resource delegation.
    pub async fn delegate_resource(
        &self,
        params: tron_rpc_types::DelegateResourceContract,
    ) -> Result<RawTransaction> {
        let requested = proto::DelegateResourceContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            resource: params.resource.as_i32(),
            balance: params.balance.as_sun(),
            receiver_address: params.receiver_address.as_bytes().to_vec(),
            lock: params.lock_period.is_some(),
            lock_period: params.lock_period.unwrap_or(0),
        };
        self.build_contract(
            "delegateresource",
            requested,
            proto::transaction::contract::ContractType::DelegateResourceContract,
        )
        .await
    }

    /// Ask the node to prepare reclaiming a delegation.
    pub async fn undelegate_resource(
        &self,
        params: tron_rpc_types::UnDelegateResourceContract,
    ) -> Result<RawTransaction> {
        let requested = proto::UnDelegateResourceContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
            resource: params.resource.as_i32(),
            balance: params.balance.as_sun(),
            receiver_address: params.receiver_address.as_bytes().to_vec(),
        };
        self.build_contract(
            "undelegateresource",
            requested,
            proto::transaction::contract::ContractType::UnDelegateResourceContract,
        )
        .await
    }

    /// Ask the node to prepare withdrawal of expired unfrozen TRX.
    pub async fn withdraw_expire_unfreeze(
        &self,
        params: tron_rpc_types::WithdrawExpireUnfreezeContract,
    ) -> Result<RawTransaction> {
        let requested = proto::WithdrawExpireUnfreezeContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
        };
        self.build_contract(
            "withdrawexpireunfreeze",
            requested,
            proto::transaction::contract::ContractType::WithdrawExpireUnfreezeContract,
        )
        .await
    }

    /// Ask the node to prepare cancelling every in-progress unfreeze.
    pub async fn cancel_all_unfreeze_v2(
        &self,
        params: tron_rpc_types::CancelAllUnfreezeV2Contract,
    ) -> Result<RawTransaction> {
        let requested = proto::CancelAllUnfreezeV2Contract {
            owner_address: params.owner_address.as_bytes().to_vec(),
        };
        self.build_contract(
            "cancelallunfreezev2",
            requested,
            proto::transaction::contract::ContractType::CancelAllUnfreezeV2Contract,
        )
        .await
    }

    /// Ask the node to prepare a reward withdrawal.
    pub async fn withdraw_balance(
        &self,
        params: tron_rpc_types::WithdrawBalanceContract,
    ) -> Result<RawTransaction> {
        let requested = proto::WithdrawBalanceContract {
            owner_address: params.owner_address.as_bytes().to_vec(),
        };
        self.build_contract(
            "withdrawbalance",
            requested,
            proto::transaction::contract::ContractType::WithdrawBalanceContract,
        )
        .await
    }

    /// Ask the node to prepare a vote update.
    pub async fn vote_witness(
        &self,
        params: tron_rpc_types::VoteWitnessContract,
    ) -> Result<RawTransaction> {
        let requested = codec::vote_witness_to_proto(params);
        self.build_contract(
            "votewitnessaccount",
            requested,
            proto::transaction::contract::ContractType::VoteWitnessContract,
        )
        .await
    }

    /// Ask the node to prepare a TRC-10 transfer.
    pub async fn transfer_asset(
        &self,
        params: tron_rpc_types::TransferAssetContract,
    ) -> Result<RawTransaction> {
        let requested = codec::transfer_asset_to_proto(params);
        self.build_contract(
            "transferasset",
            requested,
            proto::transaction::contract::ContractType::TransferAssetContract,
        )
        .await
    }

    pub(super) async fn build_contract<M: prost::Message + Default + PartialEq>(
        &self,
        endpoint: &str,
        requested: M,
        kind: proto::transaction::contract::ContractType,
    ) -> Result<RawTransaction> {
        let body = preserved_parameter(kind, &requested.encode_to_vec())?;
        self.submit_contract(endpoint, body, requested, kind, 0).await
    }

    pub(super) async fn submit_contract<M: prost::Message + Default + PartialEq>(
        &self,
        endpoint: &str,
        body: Value,
        requested: M,
        kind: proto::transaction::contract::ContractType,
        fee_limit: i64,
    ) -> Result<RawTransaction> {
        let tx: TransactionJson = self.post(endpoint, body).await?;
        decode_unsigned(tx, &requested, kind, fee_limit)
    }

    /// Look up execution receipts in a block.
    pub async fn get_transaction_infos_by_block(
        &self,
        number: i64,
    ) -> Result<Vec<TransactionInfo>> {
        self.node.get_transaction_infos_by_block(number).await
    }
}

fn validate_broadcast(reply: BroadcastResponse, tx_id: TxId) -> Result<()> {
    if reply.status.code == "DUP_TRANSACTION_ERROR" {
        return Err(Error::malformed("node reports a duplicate transaction"));
    }
    reply.status.check()?;
    if reply.txid.is_some_and(|id| id != tx_id) {
        return Err(Error::malformed("broadcast returned a different transaction id"));
    }
    Ok(())
}
