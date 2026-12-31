use async_trait::async_trait;
use tron_contract::{
    ContractError, ContractReadProvider, ContractWriteProvider, PendingContractTx,
    Result as ContractResult,
};
use tron_primitives::{Address, TxId};
use tron_rpc_types::{
    ConstantCallResult, RawTransaction, TransactionInfo, TransactionRequest, TriggerSmartContract,
};

use crate::{
    Error,
    signing::{PendingTransaction, SigningWallet},
    solidity::Solidity,
    wallet::Wallet,
};

fn to_contract_error(error: Error) -> ContractError {
    match error {
        Error::InvalidInput(message) => ContractError::local_usage_str(&message),
        Error::BroadcastUnconfirmed { tx_id, source } => {
            ContractError::BroadcastUnconfirmed { tx_id, source }
        }
        Error::ConfirmationTimeout { tx_id, last_error } => ContractError::ConfirmationTimeout {
            tx_id,
            last_error: last_error.map(|error| error.to_string()),
        },
        error => ContractError::from_transport(error),
    }
}

macro_rules! contract_reader {
    ($provider:ty) => {
        #[async_trait]
        impl ContractReadProvider for $provider {
            async fn call_contract(
                &self,
                params: TriggerSmartContract,
            ) -> ContractResult<ConstantCallResult> {
                self.trigger_constant_contract(params).await.map_err(to_contract_error)
            }

            async fn estimate_contract_energy(
                &self,
                params: TriggerSmartContract,
            ) -> ContractResult<i64> {
                self.estimate_energy(params).await.map_err(to_contract_error)
            }

            async fn transaction_info(&self, id: TxId) -> ContractResult<Option<TransactionInfo>> {
                self.get_transaction_info(id).await.map_err(to_contract_error)
            }

            async fn transaction_infos_by_block(
                &self,
                height: i64,
            ) -> ContractResult<Vec<TransactionInfo>> {
                self.get_transaction_infos_by_block(height).await.map_err(to_contract_error)
            }

            async fn latest_block_number(&self) -> ContractResult<i64> {
                self.get_now_block().await.map(|block| block.number).map_err(to_contract_error)
            }
        }
    };
}

contract_reader!(Wallet);
contract_reader!(Solidity);

#[async_trait]
impl ContractReadProvider for SigningWallet {
    fn default_caller(&self) -> Option<Address> {
        Some(self.signer_address())
    }

    async fn call_contract(
        &self,
        params: TriggerSmartContract,
    ) -> ContractResult<ConstantCallResult> {
        self.wallet().call_contract(params).await
    }

    async fn estimate_contract_energy(&self, params: TriggerSmartContract) -> ContractResult<i64> {
        self.wallet().estimate_contract_energy(params).await
    }

    async fn transaction_info(&self, id: TxId) -> ContractResult<Option<TransactionInfo>> {
        self.wallet().transaction_info(id).await
    }

    async fn transaction_infos_by_block(
        &self,
        height: i64,
    ) -> ContractResult<Vec<TransactionInfo>> {
        self.wallet().transaction_infos_by_block(height).await
    }

    async fn latest_block_number(&self) -> ContractResult<i64> {
        self.wallet().latest_block_number().await
    }
}

#[async_trait]
impl ContractWriteProvider for SigningWallet {
    type Pending = PendingTransaction;

    fn signer_address(&self) -> Option<Address> {
        Some(SigningWallet::signer_address(self))
    }

    async fn build_transaction(
        &self,
        request: TransactionRequest,
    ) -> ContractResult<RawTransaction> {
        SigningWallet::build_transaction(self, request).await.map_err(to_contract_error)
    }

    async fn send_transaction(&self, request: TransactionRequest) -> ContractResult<Self::Pending> {
        SigningWallet::send_transaction(self, request).await.map_err(to_contract_error)
    }
}

#[async_trait]
impl PendingContractTx for PendingTransaction {
    fn tx_id(&self) -> TxId {
        PendingTransaction::tx_id(self)
    }

    async fn get_receipt(self) -> ContractResult<TransactionInfo> {
        // The contract trait checks success separately in get_successful_receipt.
        match PendingTransaction::get_receipt(self).await {
            Err(Error::Reverted(info)) => Ok(*info),
            result => result.map_err(to_contract_error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_retains_transaction_id_and_polling_error() {
        let tx_id = TxId::from([7; 32]);
        for last_error in [None, Some(Box::new(Error::NodeError("poll failed".into())))] {
            let expected = last_error.as_ref().map(ToString::to_string);
            let error = to_contract_error(Error::ConfirmationTimeout { tx_id, last_error });
            assert_eq!(error.tx_id(), Some(tx_id));
            assert!(error.to_string().contains(&tx_id.to_string()));
            let ContractError::ConfirmationTimeout { last_error, .. } = error else {
                panic!("expected a confirmation timeout");
            };
            assert_eq!(last_error, expected);
        }
    }
}
