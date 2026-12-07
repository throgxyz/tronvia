use serde::Deserialize;
use tron_primitives::TxId;
use tron_rpc_types::{RawTransaction, Transaction};

use super::wire::{AssetMap, decode_hex, hex_bytes};
use crate::{Error, Result, proto};

#[derive(Deserialize)]
pub(crate) struct TransactionJson {
    #[serde(rename = "txID")]
    tx_id: String,
    raw_data_hex: String,
    #[serde(default)]
    signature: Vec<String>,
    #[serde(default)]
    ret: Vec<TransactionResultJson>,
}

impl TransactionJson {
    pub(crate) fn unsigned(self) -> Result<RawTransaction> {
        if !self.signature.is_empty() {
            return Err(Error::malformed("node-built transaction already has signatures"));
        }
        if !self.ret.is_empty() {
            return Err(Error::malformed(
                "node-built unsigned transaction already has execution results",
            ));
        }
        let id = self.tx_id.parse().map_err(Error::malformed)?;
        Ok(RawTransaction::from_raw_data_hex(&self.raw_data_hex, id)?)
    }

    pub(crate) fn queried(self, requested: TxId) -> Result<Transaction> {
        let id = self.tx_id.parse().map_err(Error::malformed)?;
        check_id(id, requested)?;
        let raw_bytes = decode_hex(&self.raw_data_hex)?;
        let signature = self
            .signature
            .iter()
            .map(|value| decode_hex(value).map(Into::into))
            .collect::<Result<_>>()?;
        let ret =
            self.ret.into_iter().map(TransactionResultJson::into_proto).collect::<Result<_>>()?;
        Ok(tron_rpc_types::codec::transaction_lookup_from_raw_data(
            &raw_bytes, signature, ret, requested,
        )?)
    }
}

fn check_id(actual: TxId, expected: TxId) -> Result<()> {
    if actual != expected {
        return Err(Error::malformed("node returned a different transaction id"));
    }
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct TransactionResultJson {
    fee: i64,
    ret: Option<String>,
    #[serde(rename = "contractRet")]
    contract_ret: Option<String>,
    #[serde(rename = "assetIssueID")]
    asset_issue_id: String,
    withdraw_amount: i64,
    unfreeze_amount: i64,
    exchange_received_amount: i64,
    exchange_inject_another_amount: i64,
    exchange_withdraw_another_amount: i64,
    exchange_id: i64,
    shielded_transaction_fee: i64,
    #[serde(rename = "orderId", deserialize_with = "hex_bytes")]
    order_id: Vec<u8>,
    #[serde(rename = "orderDetails")]
    order_details: Vec<MarketOrderDetailJson>,
    withdraw_expire_amount: i64,
    #[serde(rename = "cancel_unfreezeV2_amount")]
    cancel_unfreeze_v2_amount: AssetMap,
}

impl TransactionResultJson {
    fn into_proto(self) -> Result<proto::transaction::Result> {
        use proto::transaction::result::{Code, ContractResult};

        let ret = match self.ret.as_deref() {
            None | Some("SUCCESS") => Code::Sucess,
            Some(name) => Code::from_str_name(name)
                .ok_or_else(|| Error::malformed(format!("unknown transaction result: {name}")))?,
        };
        let contract_ret = match self.contract_ret.as_deref() {
            None => ContractResult::Default,
            Some(name) => ContractResult::from_str_name(name)
                .ok_or_else(|| Error::malformed(format!("unknown contract result: {name}")))?,
        };
        Ok(proto::transaction::Result {
            fee: self.fee,
            ret: ret as i32,
            contract_ret: contract_ret as i32,
            asset_issue_id: self.asset_issue_id,
            withdraw_amount: self.withdraw_amount,
            unfreeze_amount: self.unfreeze_amount,
            exchange_received_amount: self.exchange_received_amount,
            exchange_inject_another_amount: self.exchange_inject_another_amount,
            exchange_withdraw_another_amount: self.exchange_withdraw_another_amount,
            exchange_id: self.exchange_id,
            shielded_transaction_fee: self.shielded_transaction_fee,
            order_id: self.order_id,
            order_details: self.order_details.into_iter().map(Into::into).collect(),
            withdraw_expire_amount: self.withdraw_expire_amount,
            cancel_unfreeze_v2_amount: self.cancel_unfreeze_v2_amount.into_map(),
        })
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct MarketOrderDetailJson {
    #[serde(deserialize_with = "hex_bytes")]
    maker_order_id: Vec<u8>,
    #[serde(deserialize_with = "hex_bytes")]
    taker_order_id: Vec<u8>,
    fill_sell_quantity: i64,
    fill_buy_quantity: i64,
}

impl From<MarketOrderDetailJson> for proto::MarketOrderDetail {
    fn from(json: MarketOrderDetailJson) -> Self {
        Self {
            maker_order_id: json.maker_order_id,
            taker_order_id: json.taker_order_id,
            fill_sell_quantity: json.fill_sell_quantity,
            fill_buy_quantity: json.fill_buy_quantity,
        }
    }
}
