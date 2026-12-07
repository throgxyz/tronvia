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
    mut respond: impl FnMut(Request) -> (u16, Value) + Send + 'static,
) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/rpc", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        for _ in 0..count {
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
            let body =
                if data.is_empty() { Value::Null } else { serde_json::from_slice(&data).unwrap() };

            let (status, body) = respond(Request { method, target, headers, body });
            let response = body.to_string();
            let reply = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response.len(),
                response,
            );
            stream.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    (base_url, task)
}
