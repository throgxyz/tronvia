use std::time::Duration;

use crate::{
    MAINNET, Result, http::JsonClient, indexer::TronGridClient, pbft::Pbft, solidity::Solidity,
    wallet::Wallet,
};

/// HTTP client sharing one connection pool across the API namespaces.
#[derive(Clone)]
pub struct Client {
    http: JsonClient,
}

impl Client {
    /// Start a client for a FullNode, SolidityNode, hosted service, or fixture.
    pub fn builder(base_url: impl Into<String>) -> ClientBuilder {
        ClientBuilder {
            base_url: base_url.into(),
            api_key: None,
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(30),
            read_retries: 0,
        }
    }

    /// Start a client configured for TronGrid mainnet.
    pub fn mainnet() -> ClientBuilder {
        Self::builder(MAINNET)
    }

    /// FullNode HTTP operations.
    pub fn wallet(&self) -> Wallet {
        Wallet::from_http(self.http.clone())
    }

    /// Read-only solidified node state.
    pub fn solidity(&self) -> Solidity {
        Solidity::from_http(self.http.clone())
    }

    /// PBFT-confirmed reads under `/walletpbft`.
    pub fn pbft(&self) -> Pbft {
        Pbft::from_http(self.http.clone())
    }

    /// Indexed TronGrid v1 APIs, where supported by this endpoint.
    pub fn indexer(&self) -> TronGridClient {
        TronGridClient::from_http(self.http.clone())
    }

    /// JSON-RPC over the same HTTP endpoint.
    #[cfg(feature = "jsonrpc")]
    pub fn rpc(&self) -> crate::jsonrpc::JsonRpc {
        crate::jsonrpc::JsonRpc::from_http(self.http.clone())
    }
}

/// Connection, authentication, and request settings.
pub struct ClientBuilder {
    base_url: String,
    api_key: Option<String>,
    connect_timeout: Duration,
    request_timeout: Duration,
    read_retries: u8,
}

impl ClientBuilder {
    /// Send this value in the TRON-PRO-API-KEY header.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// Set the connection-establishment timeout.
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    /// Set the timeout of an individual HTTP request.
    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Retry GET calls after transient errors. The default is zero retries.
    pub fn read_retries(mut self, retries: u8) -> Self {
        self.read_retries = retries;
        self
    }

    /// Set the API key if present. Passing `None` retains any previously configured key.
    pub fn maybe_api_key(mut self, key: Option<impl Into<String>>) -> Self {
        if let Some(key) = key {
            self = self.api_key(key);
        }
        self
    }

    /// Construct the client. No network request is sent.
    pub fn build(self) -> Result<Client> {
        let http = JsonClient::new(
            &self.base_url,
            self.api_key.as_deref(),
            self.connect_timeout,
            self.request_timeout,
            self.read_retries,
        )?;
        Ok(Client { http })
    }
}
