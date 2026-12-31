//! Submit signed envelopes once and preserve the ID on uncertain outcomes.

use reqwest::StatusCode;
use serde_json::{Value, json};
use tron_primitives::TxId;
use tron_rpc_types::SignedTransaction;

use super::{Wallet, envelope::broadcast_json, wire::BroadcastResponse};
use crate::{Error, PendingTransaction, Result};

impl Wallet {
    /// Submit an already-signed transaction once, returning its local ID.
    ///
    /// If the outcome is uncertain, the error retains that same ID for lookup.
    pub async fn broadcast(&self, tx: &SignedTransaction) -> Result<TxId> {
        tx.validate_for_broadcast().map_err(Error::invalid)?;
        let request = broadcast_json(tx)?;
        self.submit_broadcast("broadcasttransaction", request, tx.tx_id()).await
    }

    /// Broadcast once and return a handle for polling the receipt.
    pub async fn broadcast_pending(&self, tx: &SignedTransaction) -> Result<PendingTransaction> {
        let tx_id = self.broadcast(tx).await?;
        Ok(PendingTransaction::new(self.clone(), tx_id))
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
