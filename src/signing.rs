//! Build, sign, and confirm transactions through one support check.

use std::{sync::Arc, time::Duration};

use tron_primitives::{Address, Trx, TxId};
use tron_rpc_types::{
    ContractType, RawTransaction, SignedTransaction, TransactionInfo, TransactionRequest,
    TriggerSmartContract,
};
use tron_signer::TronSigner;

use crate::{Error, Result, node::NodeReader, solidity::Solidity, wallet::Wallet};

fn estimator_unavailable(error: &Error) -> bool {
    match error {
        Error::Http { status, .. } => matches!(status.as_u16(), 404 | 405 | 501),
        Error::Unsupported(_) => true,
        Error::NodeError(message) => {
            let text = message.to_ascii_lowercase();
            text.contains("this node does not support estimate energy")
                || text.contains("this node does not support estimateenergy")
        }
        _ => false,
    }
}

impl Wallet {
    /// Attach a signer that can build, sign, and broadcast transactions this wallet can construct.
    pub fn with_signer(&self, signer: impl TronSigner + Send + Sync + 'static) -> SigningWallet {
        SigningWallet { wallet: self.clone(), signer: Arc::new(signer) }
    }
}

/// A FullNode wallet attached to an implementation of the shared signer trait.
#[derive(Clone)]
pub struct SigningWallet {
    wallet: Wallet,
    signer: Arc<dyn TronSigner + Send + Sync>,
}

impl SigningWallet {
    /// Access the underlying FullNode wallet.
    pub const fn wallet(&self) -> &Wallet {
        &self.wallet
    }

    /// Address of the attached signer.
    pub fn signer_address(&self) -> Address {
        self.signer.address()
    }

    /// Prepare a transaction. A contract call without `fee_limit` estimates Energy and adds 20%.
    ///
    /// Whether the contract type can be built is decided by [`Wallet::build_transaction`].
    pub async fn build_transaction(
        &self,
        mut request: TransactionRequest,
    ) -> Result<RawTransaction> {
        if request.fee_limit.is_none()
            && let Some(ContractType::TriggerSmartContract(params)) = &request.contract
        {
            request.fee_limit = Some(self.estimated_fee_limit(params).await?);
        }
        self.wallet.build_transaction(&request).await
    }

    /// Build, sign, and broadcast one transaction whose owner is this signer.
    pub async fn send_transaction(
        &self,
        request: TransactionRequest,
    ) -> Result<PendingTransaction> {
        let owner = request
            .contract
            .as_ref()
            .ok_or_else(|| Error::invalid("missing transaction contract"))?
            .owner_address();
        if owner != self.signer.address() {
            return Err(Error::invalid("transaction owner does not match the attached signer"));
        }

        let raw = self.build_transaction(request).await?;
        let signature = self.signer.sign_hash(&raw.tx_id()).await?;
        let signed = SignedTransaction::new(raw, vec![signature])?;
        self.wallet.broadcast_pending(&signed).await
    }

    async fn estimated_fee_limit(&self, params: &TriggerSmartContract) -> Result<Trx> {
        let energy = match self.wallet.estimate_energy(params.clone()).await {
            Ok(energy) => energy,
            Err(estimator) if estimator_unavailable(&estimator) => {
                self.wallet.estimate_energy_via_constant_call(params.clone()).await.map_err(
                    |source| Error::EnergyEstimation {
                        estimator: Box::new(estimator),
                        source: Box::new(source),
                    },
                )?
            }
            Err(error) => return Err(error),
        };
        let parameters = self.wallet.get_chain_parameters().await?;
        fee_with_margin(energy, crate::wallet::preflight::energy_price(&parameters)?)
    }
}

fn fee_with_margin(energy: i64, price: u64) -> Result<Trx> {
    // Leave a 20% margin for state changes between estimation and execution.
    let fee = i128::from(energy)
        .checked_mul(i128::from(price))
        .and_then(|sun| sun.checked_mul(120))
        .and_then(|sun| i64::try_from(sun / 100 + i128::from(sun % 100 != 0)).ok())
        .ok_or_else(|| Error::malformed("estimated fee exceeds the supported range"))?;
    Trx::from_sun(fee).map_err(Error::invalid)
}

/// A successfully broadcast transaction that can be tracked by its ID.
pub struct PendingTransaction {
    node: NodeReader,
    tx_id: TxId,
    interval: Duration,
    timeout: Duration,
    require_success: bool,
}

impl PendingTransaction {
    /// Track a previously broadcast transaction.
    pub fn new(wallet: Wallet, tx_id: TxId) -> Self {
        Self {
            node: wallet.node,
            tx_id,
            interval: Duration::from_secs(3),
            timeout: Duration::from_secs(60),
            require_success: false,
        }
    }

    /// The broadcast transaction ID.
    pub const fn tx_id(&self) -> TxId {
        self.tx_id
    }

    /// Set the minimum polling interval. A longer HTTP Retry-After delay
    /// is honored within the total confirmation timeout.
    pub fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.interval = interval.max(Duration::from_millis(1));
        self
    }

    /// Set the total time allowed for confirmation polling.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Return [`Error::Reverted`] with the full receipt if execution fails.
    /// Applies to both FullNode and SolidityNode polling.
    pub const fn require_success(mut self) -> Self {
        self.require_success = true;
        self
    }

    /// Minimum delay between polling attempts.
    pub const fn poll_interval(&self) -> Duration {
        self.interval
    }

    /// Total time allowed for confirmation polling.
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Whether a failed execution is returned as an error.
    pub const fn requires_success(&self) -> bool {
        self.require_success
    }

    /// Wait for a FullNode receipt. By default, failed executions also return a receipt.
    pub async fn get_receipt(self) -> Result<TransactionInfo> {
        self.wait(&self.node).await
    }

    /// Wait for a solidified receipt using the supplied SolidityNode client.
    pub async fn get_solidified_receipt(self, solidity: &Solidity) -> Result<TransactionInfo> {
        self.wait(&solidity.node).await
    }

    async fn wait(&self, node: &NodeReader) -> Result<TransactionInfo> {
        let mut last_error = None;
        let polling = async {
            loop {
                let mut delay = self.interval;
                match node.get_transaction_info(self.tx_id).await {
                    Ok(Some(receipt)) if self.require_success && !receipt.is_success() => {
                        return Err(Error::Reverted(Box::new(receipt)));
                    }
                    Ok(Some(receipt)) => return Ok(receipt),
                    Ok(None) => {}
                    Err(error) if error.is_retryable() => {
                        if let Error::Http { retry_after: Some(retry_after), .. } = &error {
                            delay = delay.max(*retry_after);
                        }
                        last_error = Some(Box::new(error));
                    }
                    Err(error) => return Err(error),
                }
                tokio::time::sleep(delay.min(self.timeout)).await;
            }
        };
        match tokio::time::timeout(self.timeout, polling).await {
            Ok(result) => result,
            Err(_) => Err(Error::ConfirmationTimeout { tx_id: self.tx_id, last_error }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fee_margin_rounds_up_and_rejects_overflow() {
        assert_eq!(fee_with_margin(1, 1).unwrap().as_sun(), 2);
        assert_eq!(fee_with_margin(100, 10).unwrap().as_sun(), 1200);
        assert_eq!(fee_with_margin(0, 100).unwrap().as_sun(), 0);
        assert!(fee_with_margin(i64::MAX, i64::MAX as u64).is_err());
    }

    #[test]
    fn fallback_requires_an_unavailable_estimator() {
        assert!(estimator_unavailable(&Error::NodeError(
            "this node does not support estimate energy".into()
        )));
        assert!(!estimator_unavailable(&Error::NodeError("execution reverted".into())));
    }
}
