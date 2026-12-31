use std::time::Duration;

use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinHandle,
};

// Each integration test checks the fields relevant to its endpoint.
#[allow(dead_code)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: String,
    pub(crate) body: Value,
}

pub(crate) async fn serve(
    count: usize,
    mut respond: impl FnMut(Request) -> Value + Send + 'static,
) -> (String, JoinHandle<()>) {
    serve_responses(count, move |request| (200, respond(request))).await
}

pub(crate) async fn serve_responses(
    count: usize,
    respond: impl FnMut(Request) -> (u16, Value) + Send + 'static,
) -> (String, JoinHandle<()>) {
    serve_responses_with_retry_after(count, None, respond).await
}

pub(crate) async fn serve_responses_with_retry_after(
    count: usize,
    retry_after_seconds: Option<u64>,
    mut respond: impl FnMut(Request) -> (u16, Value) + Send + 'static,
) -> (String, JoinHandle<()>) {
    let retry_after = retry_after_seconds
        .map(|seconds| format!("Retry-After: {seconds}\r\n"))
        .unwrap_or_default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/rpc", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        for index in 1..=count {
            let request = handle_request(&listener, &retry_after, &mut respond);
            tokio::time::timeout(Duration::from_secs(10), request).await.unwrap_or_else(|_| {
                panic!("HTTP fixture timed out after 10s handling request {index} of {count}")
            });
        }
    });
    (base_url, task)
}

async fn handle_request(
    listener: &TcpListener,
    retry_after: &str,
    respond: &mut impl FnMut(Request) -> (u16, Value),
) {
    let (stream, _) = listener.accept().await.unwrap();
    let mut stream = BufReader::new(stream);
    let mut first_line = String::new();
    stream.read_line(&mut first_line).await.unwrap();
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap().to_owned();
    let target = parts.next().unwrap().to_owned();

    let mut headers = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        headers.push_str(&line.to_ascii_lowercase());
    }
    let length = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .map_or(0, |value| value.trim().parse().unwrap());
    let mut data = vec![0; length];
    stream.read_exact(&mut data).await.unwrap();
    let body = if data.is_empty() { Value::Null } else { serde_json::from_slice(&data).unwrap() };

    let (status, body) = respond(Request { method, target, headers, body });
    let response = body.to_string();
    let reply = format!(
        "HTTP/1.1 {status} Fixture\r\n{retry_after}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response.len(),
        response,
    );
    stream.write_all(reply.as_bytes()).await.unwrap();
}
