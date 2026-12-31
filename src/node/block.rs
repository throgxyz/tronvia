use std::collections::HashSet;

use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;
use tron_primitives::{Address, B256};
use tron_rpc_types::BlockInfo;

use super::{NodeKind, NodeReader, wire::hex_bytes};
use crate::{Error, Result};

#[derive(Deserialize)]
pub(super) struct BlockJson {
    #[serde(rename = "blockID", default, deserialize_with = "hex_bytes")]
    id: Vec<u8>,
    block_header: Option<BlockHeaderJson>,
}

#[derive(Deserialize)]
struct BlockHeaderJson {
    raw_data: BlockHeaderRawJson,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct BlockHeaderRawJson {
    number: i64,
    timestamp: i64,
    version: i32,
    #[serde(rename = "parentHash", deserialize_with = "hex_bytes")]
    parent_hash: Vec<u8>,
    #[serde(rename = "txTrieRoot", deserialize_with = "hex_bytes")]
    tx_trie_root: Vec<u8>,
    #[serde(deserialize_with = "hex_bytes")]
    witness_address: Vec<u8>,
}

impl BlockJson {
    pub(super) fn into_summary(self) -> Result<Option<BlockInfo>> {
        let Some(header) = self.block_header else {
            if self.id.is_empty() {
                return Ok(None);
            }
            return Err(Error::malformed("block has an id but no block_header"));
        };
        let raw = header.raw_data;
        let mut block = BlockInfo::new(
            raw.number,
            optional_hash(&self.id, "blockID")?
                .ok_or_else(|| Error::malformed("missing blockID"))?,
            raw.timestamp,
        );
        block.parent_hash = optional_hash(&raw.parent_hash, "parentHash")?;
        block.tx_trie_root = optional_hash(&raw.tx_trie_root, "txTrieRoot")?;
        if !raw.witness_address.is_empty() {
            block.witness = match Address::from_slice(&raw.witness_address) {
                Ok(witness) => Some(witness),
                // java-tron stores a text message in the genesis witness field.
                Err(_) if raw.number == 0 => None,
                Err(error) => return Err(Error::malformed(error)),
            };
        }
        block.version = Some(raw.version);
        Ok(Some(block))
    }
}

fn optional_hash(bytes: &[u8], field: &str) -> Result<Option<B256>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let bytes: [u8; 32] =
        bytes.try_into().map_err(|_| Error::malformed(format!("{field} must be 32 bytes")))?;
    Ok(Some(B256::from(bytes)))
}

impl NodeReader {
    async fn legacy_block(&self, number: Option<i64>) -> Result<BlockJson> {
        match number {
            Some(number) => self.post("getblockbynum", json!({"num": number})).await,
            None => self.post("getnowblock", json!({})).await,
        }
    }

    async fn block_summary(&self, number: Option<i64>) -> Result<Option<BlockInfo>> {
        let block: BlockJson = if matches!(self.kind, NodeKind::SolidityNode) {
            self.legacy_block(number).await?
        } else {
            let body = match number {
                Some(number) => json!({"id_or_num": number.to_string(), "detail": false}),
                None => json!({"detail": false}),
            };
            match self.post("getblock", body).await {
                Err(error) if missing_get_block(&error) => self.legacy_block(number).await?,
                result => result?,
            }
        };
        let block = block.into_summary()?;
        if let (Some(number), Some(block)) = (number, &block)
            && block.number != number
        {
            return Err(Error::malformed("node returned a different block height"));
        }
        Ok(block)
    }

    pub(crate) async fn get_now_block(&self) -> Result<BlockInfo> {
        self.block_summary(None)
            .await?
            .ok_or_else(|| Error::malformed("node returned no latest block"))
    }

    pub(crate) async fn get_block_by_number(&self, number: i64) -> Result<Option<BlockInfo>> {
        if number < 0 {
            return Err(Error::invalid("negative block height"));
        }
        self.block_summary(Some(number)).await
    }

    pub(crate) async fn get_block_by_id(&self, id: B256) -> Result<Option<BlockInfo>> {
        let id_hex = hex::encode(id);
        let block: BlockJson =
            match self.post("getblock", json!({"id_or_num": id_hex, "detail": false})).await {
                Err(error) if missing_get_block(&error) => {
                    self.post("getblockbyid", json!({"value": id_hex, "visible": false})).await?
                }
                result => result?,
            };
        let block = block.into_summary()?;
        if block.as_ref().is_some_and(|block| block.hash != id) {
            return Err(Error::malformed("node returned a different block ID"));
        }
        Ok(block)
    }

    pub(crate) async fn get_blocks_by_range(&self, start: i64, end: i64) -> Result<Vec<BlockInfo>> {
        // java-tron accepts at most 100 heights per GetBlockByLimitNext call.
        if start < 0 || end < start || end - start > 100 {
            return Err(Error::invalid(
                "expected a nonnegative block range of at most 100 heights",
            ));
        }
        if start == end {
            return Ok(Vec::new());
        }

        let response: BlockListJson = self
            .post(
                "getblockbylimitnext",
                json!({"startNum": start, "endNum": end, "visible": false}),
            )
            .await?;
        response.into_blocks((end - start) as usize, start..end)
    }

    pub(crate) async fn get_blocks_by_latest_num(&self, count: i64) -> Result<Vec<BlockInfo>> {
        // java-tron accepts 1 through 99 for GetBlockByLatestNum.
        if !(1..100).contains(&count) {
            return Err(Error::invalid("expected a latest-block count from 1 to 99"));
        }
        let response: BlockListJson =
            self.post("getblockbylatestnum", json!({"num": count})).await?;
        response.into_blocks(count as usize, 0..)
    }

    pub(crate) async fn get_transaction_count_by_block_num(&self, number: i64) -> Result<u64> {
        if number < 0 {
            return Err(Error::invalid("negative block height"));
        }
        let response: TransactionCountJson =
            self.post("gettransactioncountbyblocknum", json!({"num": number})).await?;
        match response.count {
            TransactionCount::Number(count) => Ok(count),
            TransactionCount::String(count) => count.parse().map_err(Error::malformed),
        }
    }
}

fn missing_get_block(error: &Error) -> bool {
    matches!(error.status_code(), Some(StatusCode::NOT_FOUND | StatusCode::NOT_IMPLEMENTED))
}

#[derive(Deserialize)]
struct BlockListJson {
    #[serde(default)]
    block: Vec<BlockJson>,
}

impl BlockListJson {
    fn into_blocks(
        self,
        limit: usize,
        heights: impl std::ops::RangeBounds<i64>,
    ) -> Result<Vec<BlockInfo>> {
        if self.block.len() > limit {
            return Err(Error::malformed("node returned more blocks than requested"));
        }
        let mut seen = HashSet::with_capacity(self.block.len());
        let mut blocks = Vec::with_capacity(self.block.len());
        for block in self.block {
            let block =
                block.into_summary()?.ok_or_else(|| Error::malformed("empty block in list"))?;
            if !heights.contains(&block.number) {
                return Err(Error::malformed("block height outside requested range"));
            }
            if !seen.insert(block.hash)
                || blocks.last().is_some_and(|previous: &BlockInfo| previous.number >= block.number)
            {
                return Err(Error::malformed("blocks are duplicated or out of order"));
            }
            blocks.push(block);
        }
        Ok(blocks)
    }
}

#[derive(Deserialize)]
struct TransactionCountJson {
    count: TransactionCount,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TransactionCount {
    Number(u64),
    String(String),
}
