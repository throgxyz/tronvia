use tron_primitives::B256;
use tron_rpc_types::BlockInfo;

use super::Wallet;
use crate::Result;

impl Wallet {
    /// Get the latest block header.
    pub async fn get_now_block(&self) -> Result<BlockInfo> {
        self.node.get_now_block().await
    }

    /// Look up a block header by height.
    pub async fn get_block_by_number(&self, number: i64) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_number(number).await
    }

    /// Look up a block header by ID.
    pub async fn get_block_by_id(&self, id: B256) -> Result<Option<BlockInfo>> {
        self.node.get_block_by_id(id).await
    }

    /// Read headers in the half-open range `start..end`, at most 100 heights.
    pub async fn get_blocks_by_range(&self, start: i64, end: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_range(start, end).await
    }

    /// Read the newest `count` block headers, from 1 through 99, oldest first.
    pub async fn get_blocks_by_latest_num(&self, count: i64) -> Result<Vec<BlockInfo>> {
        self.node.get_blocks_by_latest_num(count).await
    }

    /// Read the number of transactions in a block.
    pub async fn get_transaction_count_by_block_num(&self, number: i64) -> Result<u64> {
        self.node.get_transaction_count_by_block_num(number).await
    }
}
