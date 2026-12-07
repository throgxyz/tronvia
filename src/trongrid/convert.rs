use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use super::{generated::types::Page, types::TransactionPage};
use crate::{Error, Result};

pub(super) fn page<T: DeserializeOwned>(body: Page) -> Result<TransactionPage<T>> {
    let response: PageResponse =
        serde_json::from_value(Value::Object(body.0)).map_err(Error::malformed)?;
    if !response.success {
        return Err(Error::NodeError(
            response.message.unwrap_or_else(|| "TronGrid indexer query failed".into()),
        ));
    }
    let data = response.data.ok_or_else(|| Error::malformed("missing indexer response data"))?;
    let records = serde_json::from_value(data).map_err(Error::malformed)?;
    let next_fingerprint =
        response.meta.and_then(|meta| meta.fingerprint).filter(|value| !value.is_empty());
    Ok(TransactionPage { records, next_fingerprint })
}

#[derive(Deserialize)]
struct PageResponse {
    success: bool,
    data: Option<Value>,
    meta: Option<PageMetadata>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct PageMetadata {
    fingerprint: Option<String>,
}
