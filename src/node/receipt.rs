use serde::Deserialize;
use tron_primitives::{Address, B256, Bytes, Log, Trx, TxId};
use tron_rpc_types::{
    CallValue, ContractResult, InternalTransaction, ResourceReceipt, TransactionInfo, TxStatus,
};

use super::wire::{hex_bytes, hex_list};
use crate::{Error, Result, proto};

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct ReceiptJson {
    id: String,
    fee: i64,
    #[serde(rename = "blockNumber")]
    block_number: i64,
    #[serde(rename = "blockTimeStamp")]
    block_timestamp: i64,
    #[serde(deserialize_with = "hex_bytes")]
    contract_address: Vec<u8>,
    #[serde(rename = "contractResult", deserialize_with = "hex_list")]
    return_data: Vec<Vec<u8>>,
    receipt: ReceiptResources,
    result: Option<String>,
    #[serde(rename = "resMessage", deserialize_with = "hex_bytes")]
    message: Vec<u8>,
    log: Vec<ReceiptLog>,
    internal_transactions: Vec<InternalTransactionJson>,
}

impl ReceiptJson {
    pub(super) fn into_block_receipt(self, block_number: i64) -> Result<TransactionInfo> {
        if self.block_number != block_number {
            return Err(Error::malformed("node returned a receipt for a different block"));
        }
        self.into_receipt(None)
    }

    pub(super) fn into_receipt(self, requested: Option<TxId>) -> Result<TransactionInfo> {
        let id: TxId = self.id.parse().map_err(Error::malformed)?;
        if requested.is_some_and(|requested| requested != id) {
            return Err(Error::malformed("node returned a different receipt id"));
        }
        // Proto defaults permit omitted success and zero fees, but genesis
        // has no transaction receipts. An ID alone cannot prove inclusion.
        if self.block_number <= 0 || self.block_timestamp < 0 {
            return Err(Error::malformed("invalid receipt block height or timestamp"));
        }
        let status = match self.result.as_deref() {
            None | Some("SUCESS" | "SUCCESS") => TxStatus::Success,
            Some("FAILED") => TxStatus::Failed,
            Some(status) => {
                return Err(Error::malformed(format!("unknown transaction result: {status}")));
            }
        };
        let contract_result = self.receipt.result.as_deref().map_or(0, |name| {
            proto::transaction::result::ContractResult::from_str_name(name)
                .map_or(-1, |result| result as i32)
        });
        let mut info = TransactionInfo::new_with_fee(
            id,
            self.block_number,
            self.block_timestamp,
            status,
            ContractResult::from_code(contract_result),
            Trx::from_sun(self.fee).map_err(Error::malformed)?,
            self.receipt.try_into()?,
        );
        info.return_data = self.return_data.into_iter().map(Bytes::from).collect();
        info.contract_address = optional_address(&self.contract_address)?;
        info.revert_reason =
            (!self.message.is_empty()).then(|| String::from_utf8_lossy(&self.message).into_owned());
        info.logs = self.log.into_iter().map(ReceiptLog::into_log).collect::<Result<_>>()?;
        info.internal_transactions = self
            .internal_transactions
            .into_iter()
            .map(InternalTransactionJson::into_transaction)
            .collect::<Result<_>>()?;
        Ok(info)
    }
}

fn optional_address(bytes: &[u8]) -> Result<Option<Address>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    Address::from_slice(bytes).map(Some).map_err(Error::malformed)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ReceiptResources {
    energy_usage: i64,
    energy_fee: i64,
    origin_energy_usage: i64,
    energy_usage_total: i64,
    net_usage: i64,
    net_fee: i64,
    energy_penalty_total: i64,
    result: Option<String>,
}

impl TryFrom<ReceiptResources> for ResourceReceipt {
    type Error = Error;

    fn try_from(json: ReceiptResources) -> Result<Self> {
        if json.energy_usage < 0
            || json.origin_energy_usage < 0
            || json.energy_usage_total < 0
            || json.net_usage < 0
            || json.energy_penalty_total < 0
        {
            return Err(Error::malformed("negative receipt resource usage"));
        }
        let mut receipt = Self::default();
        receipt.energy_usage = json.energy_usage;
        receipt.energy_fee = Trx::from_sun(json.energy_fee).map_err(Error::malformed)?;
        receipt.origin_energy_usage = json.origin_energy_usage;
        receipt.energy_usage_total = json.energy_usage_total;
        receipt.net_usage = json.net_usage;
        receipt.net_fee = Trx::from_sun(json.net_fee).map_err(Error::malformed)?;
        receipt.energy_penalty_total = json.energy_penalty_total;
        Ok(receipt)
    }
}

#[derive(Deserialize)]
struct ReceiptLog {
    #[serde(deserialize_with = "hex_bytes")]
    address: Vec<u8>,
    #[serde(default, deserialize_with = "hex_list")]
    topics: Vec<Vec<u8>>,
    #[serde(default, deserialize_with = "hex_bytes")]
    data: Vec<u8>,
}

impl ReceiptLog {
    fn into_log(self) -> Result<Log> {
        let address = match self.address.as_slice().try_into() {
            Ok(evm) => Address::from_evm_bytes(evm),
            Err(_) => Address::from_slice(&self.address).map_err(Error::malformed)?,
        };
        let topics = self
            .topics
            .into_iter()
            .map(|topic| {
                <[u8; 32]>::try_from(topic)
                    .map(B256::from)
                    .map_err(|_| Error::malformed("expected 32-byte log topic"))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Log::new_unchecked(address, topics, self.data))
    }
}

#[derive(Deserialize)]
struct InternalTransactionJson {
    #[serde(deserialize_with = "hex_bytes")]
    hash: Vec<u8>,
    #[serde(default, deserialize_with = "hex_bytes")]
    caller_address: Vec<u8>,
    #[serde(rename = "transferTo_address", default, deserialize_with = "hex_bytes")]
    transfer_to_address: Vec<u8>,
    #[serde(rename = "callValueInfo", default)]
    call_value_info: Vec<InternalCallValue>,
    #[serde(default, deserialize_with = "hex_bytes")]
    note: Vec<u8>,
    #[serde(default)]
    rejected: bool,
    #[serde(default)]
    extra: String,
}

impl InternalTransactionJson {
    fn into_transaction(self) -> Result<InternalTransaction> {
        let hash: [u8; 32] = self
            .hash
            .try_into()
            .map_err(|_| Error::malformed("bad internal transaction hash length"))?;
        let mut transaction = InternalTransaction::new(TxId::from(hash));
        transaction.caller_address = optional_address(&self.caller_address)?;
        transaction.transfer_to_address = optional_address(&self.transfer_to_address)?;
        transaction.call_values = self
            .call_value_info
            .into_iter()
            .map(|value| CallValue::new(value.call_value, value.token_id))
            .collect();
        transaction.note = String::from_utf8_lossy(&self.note).into_owned();
        transaction.rejected = self.rejected;
        transaction.extra = self.extra;
        Ok(transaction)
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct InternalCallValue {
    call_value: i64,
    token_id: String,
}

#[cfg(test)]
mod receipt_tests {
    use super::*;

    #[test]
    fn http_and_protobuf_receipts_agree_on_status_return_data_and_fees() {
        let id = TxId::from([7; 32]);
        for (top_level, vm_status) in [(None, 0), (None, 2), (Some("FAILED"), 1)] {
            let mut wire = serde_json::json!({
                "id": hex::encode(id),
                "blockNumber": 55,
                "fee": 1500,
                "contractResult": ["08c3", ""],
                "receipt": {"energy_fee": 10, "net_fee": 17}
            });
            if let Some(status) = top_level {
                wire["result"] = status.into();
            }
            if vm_status != 0 {
                wire["receipt"]["result"] =
                    proto::transaction::result::ContractResult::try_from(vm_status)
                        .unwrap()
                        .as_str_name()
                        .into();
            }
            let http = serde_json::from_value::<ReceiptJson>(wire)
                .unwrap()
                .into_receipt(Some(id))
                .unwrap();
            let protobuf =
                tron_rpc_types::codec::transaction_info_from_proto(proto::TransactionInfo {
                    id: id.to_vec(),
                    block_number: 55,
                    fee: 1500,
                    result: i32::from(top_level.is_some()),
                    contract_result: vec![vec![0x08, 0xc3], Vec::new()],
                    receipt: Some(proto::ResourceReceipt {
                        result: vm_status,
                        energy_fee: 10,
                        net_fee: 17,
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .unwrap()
                .unwrap();

            assert_eq!(http, protobuf);
            assert_eq!(http.return_data, [Bytes::from_static(&[0x08, 0xc3]), Bytes::new()]);
            assert_eq!(http.fee.as_sun(), 1500);
            assert_eq!(http.is_success(), top_level.is_none() && vm_status == 0);
        }
    }
}
