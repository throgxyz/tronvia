use serde::Serialize;
use tron_primitives::{Address, Bytes, Trx};

use super::JsonRpc;
use crate::{Error, Result};

/// Read-only call arguments for java-tron JSON-RPC.
///
/// The endpoint defaults an omitted caller to the zero address. Omitted fields
/// are absent on the wire. Set `data` to empty bytes to send an explicit `0x`.
///
/// ```no_run
/// # async fn example(rpc: &tronvia::jsonrpc::JsonRpc, contract: tronvia::primitives::Address)
/// # -> tronvia::Result<()> {
/// use tronvia::jsonrpc::RpcCall;
/// let mut call = RpcCall::new(contract);
/// call.data = Some(vec![0x31, 0x3c, 0xe5, 0x67].into());
/// let output = rpc.eth_call(&call).await?;
/// let energy = rpc.estimate_gas(&call).await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct RpcCall {
    /// Optional simulated caller.
    pub from: Option<Address>,
    /// Recipient. Omit only to estimate deployment with nonempty bytecode.
    pub to: Option<Address>,
    /// ABI call bytes or deployment bytecode.
    pub data: Option<Bytes>,
    /// Native TRX value, encoded as a hex quantity in sun.
    pub value: Option<Trx>,
}

impl RpcCall {
    /// Create a call to a destination, leaving all optional fields unset.
    pub fn new(to: Address) -> Self {
        Self { to: Some(to), ..Self::default() }
    }

    fn wire(&self) -> Result<CallWire> {
        let address = |a: Address| format!("0x{}", hex::encode(a.as_evm_bytes()));
        let value = self
            .value
            .map(|amount| u64::try_from(amount.as_sun()))
            .transpose()
            .map_err(|_| Error::invalid("negative call value"))?;
        Ok(CallWire {
            from: self.from.map(address),
            to: self.to.map(address),
            data: self.data.as_ref().map(|data| format!("0x{}", hex::encode(data))),
            value: value.map(|n| format!("{n:#x}")),
        })
    }
}

#[derive(Serialize)]
struct CallWire {
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

impl JsonRpc {
    /// Simulate `eth_call` at the endpoint's latest state (jsonrpc feature).
    /// Returns raw output bytes, including empty output for `0x`. Null or invalid
    /// hex is malformed. Requires a destination. See [`Error::rpc_revert_data`].
    pub async fn eth_call(&self, call: &RpcCall) -> Result<Bytes> {
        if call.to.is_none() {
            return Err(Error::invalid("eth_call requires a destination"));
        }
        let output: String = self.call("eth_call", (call.wire()?, "latest")).await?;
        super::transactions::data(&output)
    }

    /// Simulate `eth_estimateGas` at current node state (jsonrpc feature).
    /// Returns Energy units. A transfer may consume zero Energy and still incur
    /// bandwidth fees. Null or invalid quantities are malformed. A deployment
    /// requires bytecode. See [`Error::rpc_revert_data`] for VM reverts.
    pub async fn estimate_gas(&self, call: &RpcCall) -> Result<u64> {
        if call.to.is_none() && call.data.as_ref().is_none_or(|data| data.is_empty()) {
            return Err(Error::invalid("deployment estimate requires bytecode"));
        }
        let result: String = self.call("eth_estimateGas", [call.wire()?]).await?;
        super::parse_quantity(&result)
    }
}
