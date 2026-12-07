use serde::{Deserialize, Deserializer};

use crate::{Error, Result};

pub(super) fn decode_hex(value: &str) -> Result<Vec<u8>> {
    hex::decode(value.strip_prefix("0x").unwrap_or(value)).map_err(Error::malformed)
}

pub(crate) fn hex_bytes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<u8>, D::Error> {
    let hex = String::deserialize(deserializer)?;
    decode_hex(&hex).map_err(serde::de::Error::custom)
}

pub(crate) fn hex_list<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<Vec<u8>>, D::Error> {
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|hex| decode_hex(hex).map_err(serde::de::Error::custom))
        .collect()
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum AssetMap {
    Entries(Vec<AssetEntry>),
    Map(std::collections::HashMap<String, i64>),
}

impl Default for AssetMap {
    fn default() -> Self {
        Self::Map(std::collections::HashMap::new())
    }
}

impl AssetMap {
    pub(super) fn into_map(self) -> std::collections::HashMap<String, i64> {
        match self {
            Self::Entries(entries) => {
                entries.into_iter().map(|entry| (entry.key, entry.value)).collect()
            }
            Self::Map(map) => map,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct AssetEntry {
    key: String,
    #[serde(default)]
    value: i64,
}
