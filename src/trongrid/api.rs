#[allow(unused_imports)]
pub use progenitor_client::{ByteStream, ClientInfo, Error, ResponseValue};
#[allow(unused_imports)]
use progenitor_client::{encode_path, ClientHooks, OperationInfo, RequestBuilderExt};
/// Types used as operation parameters and responses.
#[allow(clippy::all)]
pub mod types {
    /// Error types.
    pub mod error {
        /// Error from a `TryFrom` or `FromStr` implementation.
        pub struct ConversionError(::std::borrow::Cow<'static, str>);
        impl ::std::error::Error for ConversionError {}
        impl ::std::fmt::Display for ConversionError {
            fn fmt(
                &self,
                f: &mut ::std::fmt::Formatter<'_>,
            ) -> Result<(), ::std::fmt::Error> {
                ::std::fmt::Display::fmt(&self.0, f)
            }
        }
        impl ::std::fmt::Debug for ConversionError {
            fn fmt(
                &self,
                f: &mut ::std::fmt::Formatter<'_>,
            ) -> Result<(), ::std::fmt::Error> {
                ::std::fmt::Debug::fmt(&self.0, f)
            }
        }
        impl From<&'static str> for ConversionError {
            fn from(value: &'static str) -> Self {
                Self(value.into())
            }
        }
        impl From<String> for ConversionError {
            fn from(value: String) -> Self {
                Self(value.into())
            }
        }
    }
    ///TronGrid list envelope. Record objects are parsed by tronvia, not by this schema.
    ///
    /// <details><summary>JSON schema</summary>
    ///
    /// ```json
    ///{
    ///  "description": "TronGrid list envelope. Record objects are parsed by tronvia, not by this schema.",
    ///  "type": "object",
    ///  "additionalProperties": true
    ///}
    /// ```
    /// </details>
    #[derive(::serde::Deserialize, ::serde::Serialize, Clone, Debug)]
    #[serde(transparent)]
    pub struct Page(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
    impl ::std::ops::Deref for Page {
        type Target = ::serde_json::Map<::std::string::String, ::serde_json::Value>;
        fn deref(
            &self,
        ) -> &::serde_json::Map<::std::string::String, ::serde_json::Value> {
            &self.0
        }
    }
    impl ::std::convert::From<Page>
    for ::serde_json::Map<::std::string::String, ::serde_json::Value> {
        fn from(value: Page) -> Self {
            value.0
        }
    }
    impl ::std::convert::From<&Page> for Page {
        fn from(value: &Page) -> Self {
            value.clone()
        }
    }
    impl ::std::convert::From<
        ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    > for Page {
        fn from(
            value: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
        ) -> Self {
            Self(value)
        }
    }
}
#[derive(Clone, Debug)]
/**Client for TronGrid v1

Private HTTP contract for tronvia. Response bodies stay on the wire; public methods convert them.

Version: 1.0.0*/
pub struct Client {
    pub(crate) baseurl: String,
    pub(crate) client: reqwest::Client,
}
impl Client {
    /// Create a new client.
    ///
    /// `baseurl` is the base URL provided to the internal
    /// `reqwest::Client`, and should include a scheme and hostname,
    /// as well as port and a path stem if applicable.
    pub fn new(baseurl: &str) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let client = {
            let dur = ::std::time::Duration::from_secs(15u64);
            reqwest::ClientBuilder::new().connect_timeout(dur).timeout(dur)
        };
        #[cfg(target_arch = "wasm32")]
        let client = reqwest::ClientBuilder::new();
        Self::new_with_client(baseurl, client.build().unwrap())
    }
    /// Construct a new client with an existing `reqwest::Client`,
    /// allowing more control over its configuration.
    ///
    /// `baseurl` is the base URL provided to the internal
    /// `reqwest::Client`, and should include a scheme and hostname,
    /// as well as port and a path stem if applicable.
    pub fn new_with_client(baseurl: &str, client: reqwest::Client) -> Self {
        Self {
            baseurl: baseurl.to_string(),
            client,
        }
    }
}
impl ClientInfo<()> for Client {
    fn api_version() -> &'static str {
        "1.0.0"
    }
    fn baseurl(&self) -> &str {
        self.baseurl.as_str()
    }
    fn client(&self) -> &reqwest::Client {
        &self.client
    }
    fn inner(&self) -> &() {
        &()
    }
}
impl ClientHooks<()> for &Client {}
#[allow(clippy::all)]
impl Client {
    /**Sends a `GET` request to `/v1/accounts/{address}`

*/
    pub async fn indexed_account<'a>(
        &'a self,
        address: &'a str,
        only_confirmed: Option<bool>,
        only_unconfirmed: Option<bool>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/accounts/{}", self.baseurl, encode_path(& address.to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "indexed_account",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/accounts/{address}/transactions`

*/
    pub async fn account_transactions<'a>(
        &'a self,
        address: &'a str,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        max_timestamp: Option<i64>,
        min_timestamp: Option<i64>,
        only_confirmed: Option<bool>,
        only_from: Option<bool>,
        only_to: Option<bool>,
        only_unconfirmed: Option<bool>,
        order_by: Option<&'a str>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/accounts/{}/transactions", self.baseurl, encode_path(& address
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(&progenitor_client::QueryParam::new("max_timestamp", &max_timestamp))
            .query(&progenitor_client::QueryParam::new("min_timestamp", &min_timestamp))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(&progenitor_client::QueryParam::new("only_from", &only_from))
            .query(&progenitor_client::QueryParam::new("only_to", &only_to))
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .query(&progenitor_client::QueryParam::new("order_by", &order_by))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "account_transactions",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/accounts/{address}/transactions/trc20`

*/
    pub async fn trc20_transactions<'a>(
        &'a self,
        address: &'a str,
        contract_address: Option<&'a str>,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        max_timestamp: Option<i64>,
        min_timestamp: Option<i64>,
        only_confirmed: Option<bool>,
        only_from: Option<bool>,
        only_to: Option<bool>,
        only_unconfirmed: Option<bool>,
        order_by: Option<&'a str>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/accounts/{}/transactions/trc20", self.baseurl, encode_path(& address
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "contract_address",
                    &contract_address,
                ),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(&progenitor_client::QueryParam::new("max_timestamp", &max_timestamp))
            .query(&progenitor_client::QueryParam::new("min_timestamp", &min_timestamp))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(&progenitor_client::QueryParam::new("only_from", &only_from))
            .query(&progenitor_client::QueryParam::new("only_to", &only_to))
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .query(&progenitor_client::QueryParam::new("order_by", &order_by))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "trc20_transactions",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/accounts/{address}/trc20/balance`

*/
    pub async fn trc20_balances<'a>(
        &'a self,
        address: &'a str,
        contract_address: Option<&'a str>,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/accounts/{}/trc20/balance", self.baseurl, encode_path(& address
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "contract_address",
                    &contract_address,
                ),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "trc20_balances",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/accounts/{address}/internal-transactions`

*/
    pub async fn internal_transactions<'a>(
        &'a self,
        address: &'a str,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        max_timestamp: Option<i64>,
        min_timestamp: Option<i64>,
        only_confirmed: Option<bool>,
        only_from: Option<bool>,
        only_to: Option<bool>,
        only_unconfirmed: Option<bool>,
        order_by: Option<&'a str>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/accounts/{}/internal-transactions", self.baseurl, encode_path(&
            address.to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(&progenitor_client::QueryParam::new("max_timestamp", &max_timestamp))
            .query(&progenitor_client::QueryParam::new("min_timestamp", &min_timestamp))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(&progenitor_client::QueryParam::new("only_from", &only_from))
            .query(&progenitor_client::QueryParam::new("only_to", &only_to))
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .query(&progenitor_client::QueryParam::new("order_by", &order_by))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "internal_transactions",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/contracts/{address}/transactions`

*/
    pub async fn contract_transactions<'a>(
        &'a self,
        address: &'a str,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        max_timestamp: Option<i64>,
        min_timestamp: Option<i64>,
        only_confirmed: Option<bool>,
        only_unconfirmed: Option<bool>,
        order_by: Option<&'a str>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/contracts/{}/transactions", self.baseurl, encode_path(& address
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(&progenitor_client::QueryParam::new("max_timestamp", &max_timestamp))
            .query(&progenitor_client::QueryParam::new("min_timestamp", &min_timestamp))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .query(&progenitor_client::QueryParam::new("order_by", &order_by))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "contract_transactions",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/transactions/{transaction_id}/events`

*/
    pub async fn transaction_events<'a>(
        &'a self,
        transaction_id: &'a str,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        only_confirmed: Option<bool>,
        only_unconfirmed: Option<bool>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/transactions/{}/events", self.baseurl, encode_path(& transaction_id
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "transaction_events",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/blocks/{block_number}/events`

*/
    pub async fn block_events<'a>(
        &'a self,
        block_number: &'a str,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        only_confirmed: Option<bool>,
        only_unconfirmed: Option<bool>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/blocks/{}/events", self.baseurl, encode_path(& block_number
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "block_events",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
    /**Sends a `GET` request to `/v1/contracts/{address}/events`

*/
    pub async fn contract_events<'a>(
        &'a self,
        address: &'a str,
        block_number: Option<&'a str>,
        event_name: Option<&'a str>,
        fingerprint: Option<&'a str>,
        limit: Option<::std::num::NonZeroU64>,
        max_timestamp: Option<i64>,
        min_timestamp: Option<i64>,
        only_confirmed: Option<bool>,
        only_unconfirmed: Option<bool>,
        order_by: Option<&'a str>,
    ) -> Result<ResponseValue<types::Page>, Error<()>> {
        let url = format!(
            "{}/v1/contracts/{}/events", self.baseurl, encode_path(& address
            .to_string()),
        );
        let mut header_map = ::reqwest::header::HeaderMap::with_capacity(1usize);
        header_map
            .append(
                ::reqwest::header::HeaderName::from_static("api-version"),
                ::reqwest::header::HeaderValue::from_static(Self::api_version()),
            );
        #[allow(unused_mut)]
        let mut request = self
            .client
            .get(url)
            .header(
                ::reqwest::header::ACCEPT,
                ::reqwest::header::HeaderValue::from_static("application/json"),
            )
            .query(&progenitor_client::QueryParam::new("block_number", &block_number))
            .query(&progenitor_client::QueryParam::new("event_name", &event_name))
            .query(&progenitor_client::QueryParam::new("fingerprint", &fingerprint))
            .query(&progenitor_client::QueryParam::new("limit", &limit))
            .query(&progenitor_client::QueryParam::new("max_timestamp", &max_timestamp))
            .query(&progenitor_client::QueryParam::new("min_timestamp", &min_timestamp))
            .query(
                &progenitor_client::QueryParam::new("only_confirmed", &only_confirmed),
            )
            .query(
                &progenitor_client::QueryParam::new(
                    "only_unconfirmed",
                    &only_unconfirmed,
                ),
            )
            .query(&progenitor_client::QueryParam::new("order_by", &order_by))
            .headers(header_map)
            .build()?;
        let info = OperationInfo {
            operation_id: "contract_events",
        };
        self.pre(&mut request, &info).await?;
        let result = self.exec(request, &info).await;
        self.post(&result, &info).await?;
        let response = result?;
        match response.status().as_u16() {
            200u16 => ResponseValue::from_response(response).await,
            _ => Err(Error::UnexpectedResponse(response)),
        }
    }
}
/// Items consumers will typically use such as the Client.
pub mod prelude {
    #[allow(unused_imports)]
    pub use super::Client;
}
