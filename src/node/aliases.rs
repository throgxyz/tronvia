//! Explicit names shared by all three HTTP node namespaces.

use tron_primitives::Address;
use tron_rpc_types::{DelegatedResource, DelegatedResourceIndex};

use crate::{Result, pbft::Pbft, solidity::Solidity, wallet::Wallet};

macro_rules! node_queries {
    ($node:ty) => {
        impl $node {
            /// Read Stake 1.0 delegations. Equivalent to [`Self::get_delegated_resource`].
            pub async fn get_delegated_resource_v1(
                &self,
                from: Address,
                to: Address,
            ) -> Result<Vec<DelegatedResource>> {
                self.get_delegated_resource(from, to).await
            }

            /// Read the Stake 1.0 delegation index for the account.
            pub async fn get_delegated_resource_index_v1(
                &self,
                address: Address,
            ) -> Result<Option<DelegatedResourceIndex>> {
                self.get_delegated_resource_index(address).await
            }

            /// Read the last scheduled price in sun per unit of Energy.
            pub async fn get_energy_price(&self) -> Result<i64> {
                self.get_energy_prices().await?.latest_sun()
            }
        }
    };
}

node_queries!(Wallet);
node_queries!(Solidity);
node_queries!(Pbft);
