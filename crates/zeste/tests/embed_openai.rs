//! The OpenAI-compatible embedder against a server of the test's own: the
//! request it sends (its model, its texts, its key), the vectors read back
//! in their order, a server's error and a vector of the wrong size.
#![cfg(feature = "embed-openai")]

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeste::embed::{EmbedError, Embeddings, openai::OpenAi};

/// A server answering `body` with `status` to one request, which it
/// sends back through the channel.
async fn server(status: &str, body: &str) -> (String, tokio::sync::oneshot::Receiver<String>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let (tx, rx) = tokio::sync::oneshot::channel();
    let answer = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        // The headers, then as many bytes as content-length says.
        loop {
            let n = socket.read(&mut buf).await.unwrap();
            request.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&request).to_string();
            if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                let length = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")
                            .map(str::to_owned)
                    })
                    .and_then(|n| n.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if rest.len() >= length {
                    break;
                }
            }
        }
        socket.write_all(answer.as_bytes()).await.unwrap();
        let _ = tx.send(String::from_utf8_lossy(&request).to_string());
    });
    (base, rx)
}

#[tokio::test]
async fn vectors_in_the_order_of_the_texts() {
    let body = r#"{"data": [{"index": 1, "embedding": [0, 1]}, {"index": 0, "embedding": [1, 0]}], "model": "m"}"#;
    let (base, request) = server("200 OK", body).await;
    let embeddings = Embeddings::new(OpenAi::new(&base, "bge-m3", 2, Some("k3y".into())));
    let vectors = embeddings.embed(&["a".into(), "b".into()]).await.unwrap();
    assert_eq!(
        vectors.iter().map(|v| v.0.clone()).collect::<Vec<_>>(),
        [vec![1.0, 0.0], vec![0.0, 1.0]]
    );
    let request = request.await.unwrap();
    assert!(request.starts_with("POST /v1/embeddings"), "{request}");
    assert!(
        request.to_lowercase().contains("authorization: bearer k3y"),
        "{request}"
    );
    assert!(
        request.contains(r#""input":["a","b"]"#) && request.contains(r#""model":"bge-m3""#),
        "{request}"
    );
}

#[tokio::test]
async fn a_servers_error_and_a_wrong_size() {
    let (base, _) = server("503 Service Unavailable", r#"{"error": "loading"}"#).await;
    let embeddings = Embeddings::new(OpenAi::new(&base, "m", 2, None));
    let error = embeddings.embed_one("a").await.unwrap_err();
    assert!(
        matches!(&error, EmbedError::Unavailable(e) if e.contains("503")),
        "{error}"
    );
    let (base, _) = server(
        "200 OK",
        r#"{"data": [{"index": 0, "embedding": [1, 0, 0]}]}"#,
    )
    .await;
    let embeddings = Embeddings::new(OpenAi::new(&base, "m", 2, None));
    let error = embeddings.embed_one("a").await.unwrap_err();
    assert!(
        error.to_string().contains("3 dimensions, 2 expected"),
        "{error}"
    );
}
