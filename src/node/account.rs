use serde::{Deserialize, Deserializer};
use tron_primitives::{Address, ResourceCode, Trx};
use tron_rpc_types::{
    AccountInfo, FreezeV2, OperationSet, Permission, PermissionKey, UnfreezeV2, Vote,
};

use super::wire::{AssetMap, hex_bytes};
use crate::{Error, Result, proto};

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct AccountJson {
    #[serde(deserialize_with = "hex_bytes")]
    address: Vec<u8>,
    balance: i64,
    #[serde(deserialize_with = "hex_bytes")]
    account_name: Vec<u8>,
    #[serde(rename = "frozenV2")]
    frozen_v2: Vec<FrozenResource>,
    #[serde(rename = "unfrozenV2")]
    unfrozen_v2: Vec<UnfrozenResource>,
    votes: Vec<AccountVote>,
    owner_permission: Option<AccountPermission>,
    witness_permission: Option<AccountPermission>,
    active_permission: Vec<AccountPermission>,
    #[serde(rename = "assetV2")]
    asset_v2: AssetMap,
}

impl super::NodeReader {
    pub(crate) async fn get_account_by_id(&self, account_id: &str) -> Result<Option<AccountInfo>> {
        let value = self
            .json(
                "getaccountbyid",
                serde_json::json!({
                    "account_id": hex::encode(account_id.as_bytes()),
                    "visible": false,
                }),
            )
            .await?;
        if value.as_object().is_some_and(serde_json::Map::is_empty) {
            return Ok(None);
        }
        let account: AccountJson = serde_json::from_value(value).map_err(Error::malformed)?;
        if account.address.is_empty() {
            return Ok(None);
        }
        let address = Address::from_slice(&account.address).map_err(Error::malformed)?;
        account.into_account(address).map(Some)
    }
}

impl AccountJson {
    pub(super) fn into_account(self, queried: Address) -> Result<AccountInfo> {
        if self.address.is_empty() {
            return Err(Error::malformed("missing account address"));
        }
        if self.address != queried.as_bytes() {
            return Err(Error::malformed("node returned a different account address"));
        }

        let balance = Trx::from_sun(self.balance).map_err(Error::malformed)?;
        let mut account = AccountInfo::new(queried, balance);
        account.name = String::from_utf8_lossy(&self.account_name).into_owned();
        account.frozen_v2 = self
            .frozen_v2
            .into_iter()
            .filter_map(|entry| {
                let resource = ResourceCode::from_i32(entry.kind)?;
                Some(FreezeV2::new(resource, Trx::from_sun_unchecked(entry.amount)))
            })
            .collect();
        account.unfrozen_v2 = self
            .unfrozen_v2
            .into_iter()
            .filter_map(|entry| {
                let resource = ResourceCode::from_i32(entry.kind)?;
                Some(UnfreezeV2::new(
                    resource,
                    Trx::from_sun_unchecked(entry.unfreeze_amount),
                    entry.unfreeze_expire_time,
                ))
            })
            .collect();
        account.votes = self
            .votes
            .into_iter()
            .filter_map(|vote| {
                Address::from_slice(&vote.vote_address)
                    .inspect_err(|error| {
                        tracing::warn!("skipping vote entry with bad address: {error}")
                    })
                    .ok()
                    .map(|address| Vote::new(address, vote.vote_count))
            })
            .collect();
        account.permissions.owner =
            self.owner_permission.and_then(AccountPermission::into_permission);
        account.permissions.witness =
            self.witness_permission.and_then(AccountPermission::into_permission);
        account.permissions.actives = self
            .active_permission
            .into_iter()
            .filter_map(AccountPermission::into_permission)
            .collect();
        account.trc10_balances = self.asset_v2.into_map();
        Ok(account)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FrozenResource {
    #[serde(rename = "type", deserialize_with = "resource_kind")]
    kind: i32,
    amount: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct UnfrozenResource {
    #[serde(rename = "type", deserialize_with = "resource_kind")]
    kind: i32,
    unfreeze_amount: i64,
    unfreeze_expire_time: i64,
}

fn resource_kind<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<i32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ResourceKind {
        Number(i32),
        Name(String),
    }
    Ok(match ResourceKind::deserialize(deserializer)? {
        ResourceKind::Number(value) => value,
        ResourceKind::Name(value) => {
            proto::ResourceCode::from_str_name(&value).map_or(-1, |kind| kind as i32)
        }
    })
}

#[derive(Deserialize)]
struct AccountVote {
    #[serde(deserialize_with = "hex_bytes")]
    vote_address: Vec<u8>,
    vote_count: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AccountPermission {
    id: i32,
    permission_name: String,
    threshold: i64,
    #[serde(deserialize_with = "hex_bytes")]
    operations: Vec<u8>,
    keys: Vec<AccountKey>,
}

impl AccountPermission {
    fn into_permission(self) -> Option<Permission> {
        let operations = OperationSet::from_bytes(&self.operations)
            .inspect_err(|error| tracing::warn!("skipping malformed permission: {error}"))
            .ok()?;
        let keys = self
            .keys
            .into_iter()
            .filter_map(|key| {
                Address::from_slice(&key.address)
                    .inspect_err(|error| {
                        tracing::warn!("skipping permission key with bad address: {error}")
                    })
                    .ok()
                    .map(|address| PermissionKey { address, weight: key.weight })
            })
            .collect();
        Some(Permission {
            id: self.id,
            permission_name: self.permission_name,
            threshold: self.threshold,
            keys,
            operations,
        })
    }
}

#[derive(Deserialize)]
struct AccountKey {
    #[serde(deserialize_with = "hex_bytes")]
    address: Vec<u8>,
    weight: i64,
}
