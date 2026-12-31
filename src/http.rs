use std::{
    net::IpAddr,
    time::{Duration, SystemTime},
};

use reqwest::{
    Client, RequestBuilder, Url,
    header::{HeaderMap, HeaderValue, RETRY_AFTER},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{Error, Result};

#[derive(Clone)]
pub(crate) struct JsonClient {
    base_url: Url,
    client: Client,
    read_retries: u8,
}

impl JsonClient {
    pub(crate) fn new(
        base_url: &str,
        api_key: Option<&str>,
        connect_timeout: Duration,
        request_timeout: Duration,
        read_retries: u8,
    ) -> Result<Self> {
        let mut base_url = Url::parse(base_url).map_err(Error::invalid)?;
        if !matches!(base_url.scheme(), "http" | "https")
            || base_url.host().is_none()
            || !base_url.username().is_empty()
            || base_url.password().is_some()
            || base_url.query().is_some()
            || base_url.fragment().is_some()
        {
            return Err(Error::invalid(
                "expected an HTTP(S) base URL without credentials, query or fragment",
            ));
        }

        if !base_url.path().ends_with('/') {
            base_url.path_segments_mut().expect("HTTP URL has path segments").push("");
        }

        let mut headers = HeaderMap::new();
        if let Some(api_key) = api_key {
            if api_key.is_empty() || !api_key.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(Error::invalid("invalid TronGrid API key"));
            }
            let mut value = HeaderValue::from_str(api_key).map_err(Error::invalid)?;
            value.set_sensitive(true);
            headers.insert("tron-pro-api-key", value);
        }

        let mut client = Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(connect_timeout)
            .timeout(request_timeout);
        // Local nodes and HTTP fixtures must be reached on this machine.
        if base_url.host_str().is_some_and(|host| {
            host == "localhost"
                || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        }) {
            client = client.no_proxy();
        }
        Ok(Self { base_url, client: client.build().map_err(request_error)?, read_retries })
    }

    pub(crate) fn reqwest(&self) -> Client {
        self.client.clone()
    }

    /// Base URL without a trailing slash, so a generated client can append absolute paths.
    pub(crate) fn progenitor_base(&self) -> String {
        self.base_url.as_str().trim_end_matches('/').to_string()
    }

    fn url(&self, path: &str) -> Result<Url> {
        self.base_url.join(path).map_err(Error::invalid)
    }

    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &impl Serialize,
    ) -> Result<T> {
        let url = self.url(path)?;
        let value =
            self.retry_get(|| Self::send(self.client.get(url.clone()).query(query))).await?;
        serde_json::from_value(value).map_err(Error::malformed)
    }

    pub(crate) async fn retry_get<T, F: Future<Output = Result<T>>>(
        &self,
        mut make: impl FnMut() -> F,
    ) -> Result<T> {
        for attempt in 0..=self.read_retries {
            match make().await {
                Ok(value) => return Ok(value),
                Err(error) if attempt < self.read_retries && error.is_retryable() => {
                    let backoff = Duration::from_millis(100 * (1_u64 << attempt.min(6)));
                    let delay = match error {
                        Error::Http { retry_after: Some(delay), .. } => delay.max(backoff),
                        _ => backoff,
                    };
                    if delay > Duration::from_secs(10) {
                        return Err(error);
                    }
                    tokio::time::sleep(delay).await;
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!("the last read attempt returns a result")
    }

    pub(crate) async fn post(&self, path: &str, body: Value) -> Result<Value> {
        Self::send(self.client.post(self.url(path)?).json(&body)).await
    }

    async fn send(request: RequestBuilder) -> Result<Value> {
        let response = request.send().await.map_err(request_error)?;
        let status = response.status();
        if !status.is_success() {
            let retry_after = retry_delay(response.headers());
            return Err(Error::Http { status, retry_after });
        }

        response.json().await.map_err(request_error)
    }
}

pub(crate) fn request_error(err: reqwest::Error) -> Error {
    let err = err.without_url();
    if err.is_decode() {
        Error::malformed(err)
    } else if err.is_builder() {
        Error::invalid(err)
    } else {
        Error::Request(err)
    }
}

pub(crate) fn retry_delay(headers: &HeaderMap) -> Option<Duration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?;
    parse_retry_delay(value, SystemTime::now())
}

fn parse_retry_delay(value: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let deadline = httpdate::parse_http_date(value).ok()?;
    Some(deadline.duration_since(now).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_accepts_seconds_and_absolute_dates() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
        for value in ["20", "Thu, 01 Jan 1970 00:00:30 GMT"] {
            assert_eq!(parse_retry_delay(value, now), Some(Duration::from_secs(20)));
        }
        assert_eq!(parse_retry_delay("Thu, 01 Jan 1970 00:00:01 GMT", now), Some(Duration::ZERO));
        assert_eq!(parse_retry_delay("invalid", now), None);
    }
}
