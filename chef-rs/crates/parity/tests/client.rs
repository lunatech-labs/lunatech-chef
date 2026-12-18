//! U-00b1b: the raw client against an in-process server that answers every response form.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::time::Duration;

use parity::client::{ClientConfig, ClientError, HttpRequest, send};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// What the server does after it has read the request head.
enum Then {
    Close,
    Hang,
}

/// Accepts one connection, reads the request (head and a `Content-Length` body), writes `reply`,
/// then closes or hangs. Returns the address and the request bytes it received.
async fn serve(reply: Vec<u8>, then: Then) -> (String, tokio::task::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let handle = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = s.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
            if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
                let want = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .map_or(0, |v| v.trim().parse::<usize>().unwrap());
                if got.len() >= end + 4 + want {
                    break;
                }
            }
        }
        s.write_all(&reply).await.unwrap();
        if let Then::Hang = then {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        got
    });
    (addr, handle)
}

fn get(target: &str) -> HttpRequest {
    HttpRequest {
        method: "GET".into(),
        target: target.into(),
        headers: vec![
            ("Host".into(), "x".into()),
            ("Connection".into(), "close".into()),
        ],
        body: None,
    }
}

fn quick() -> ClientConfig {
    ClientConfig {
        timeout: Duration::from_millis(300),
        ..ClientConfig::default()
    }
}

async fn answer(reply: &[u8]) -> Result<parity::client::HttpResponse, ClientError> {
    let (addr, _) = serve(reply.to_vec(), Then::Close).await;
    send(&addr, &get("/"), &quick()).await
}

#[tokio::test]
async fn the_request_goes_out_byte_for_byte() {
    let (addr, got) = serve(
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_vec(),
        Then::Close,
    )
    .await;
    let req = HttpRequest {
        method: "PUT".into(),
        // the target is not normalised: a bad escape, an empty segment, a trailing slash
        target: "//offices/%zz/?a=%zz&b=%2D".into(),
        headers: vec![
            ("Host".into(), "h:1".into()),
            ("Content-Length".into(), "3".into()),
        ],
        body: Some(b"\xf6\x00x".to_vec()),
    };
    send(&addr, &req, &quick()).await.unwrap();
    assert_eq!(
        got.await.unwrap(),
        b"PUT //offices/%zz/?a=%zz&b=%2D HTTP/1.1\r\nHost: h:1\r\nContent-Length: 3\r\n\r\n\xf6\x00x".to_vec()
    );
}

#[tokio::test]
async fn a_content_length_body_and_its_headers() {
    let r = answer(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nX-Pad:   spaced \t\r\n\r\nhello").await.unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(r.body, b"hello");
    assert_eq!(r.first("Content-Type"), Some("text/plain"));
    assert_eq!(r.first("x-pad"), Some("spaced"), "the value is trimmed");
}

#[tokio::test]
async fn repeated_headers_are_kept_and_an_empty_value_is_not_absent() {
    let r =
        answer(b"HTTP/1.1 200 OK\r\nVary: a\r\nvary: b\r\nX-Empty:\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
    assert_eq!(r.first("vary"), Some("a"), "headers.get: the first");
    assert_eq!(
        r.joined("Vary").as_deref(),
        Some("a, b"),
        "getheader: joined"
    );
    assert_eq!(r.joined("x-empty").as_deref(), Some(""));
    assert_eq!(r.joined("allow"), None);
    assert_eq!(r.headers.iter().filter(|(n, _)| n == "vary").count(), 2);
}

#[tokio::test]
async fn a_chunked_body_with_extensions_trailers_and_upper_case_hex() {
    let r = answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5;ext=1\r\nhello\r\nA\r\n, world!!!\r\n0\r\nTrailer: x\r\n\r\n").await.unwrap();
    assert_eq!(r.body, b"hello, world!!!");
}

#[tokio::test]
async fn transfer_encoding_wins_over_content_length() {
    let r = answer(b"HTTP/1.1 200 OK\r\nContent-Length: 99\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n").await.unwrap();
    assert_eq!(r.body, b"ok");
}

#[tokio::test]
async fn a_body_until_close_and_bytes_that_are_not_utf8() {
    let r = answer(b"HTTP/1.1 200 OK\r\n\r\n\xff\xfe\x00tail")
        .await
        .unwrap();
    assert_eq!(r.body, b"\xff\xfe\x00tail");
}

#[tokio::test]
async fn head_204_and_304_have_no_body() {
    // a HEAD answer announces a length it does not send
    let (addr, _) = serve(
        b"HTTP/1.1 200 OK\r\nContent-Length: 1234\r\n\r\n".to_vec(),
        Then::Close,
    )
    .await;
    let mut head = get("/");
    head.method = "HEAD".into();
    let r = send(&addr, &head, &quick()).await.unwrap();
    assert!((r.status, r.body.len(), r.first("content-length")) == (200, 0, Some("1234")));
    for status in ["204 No Content", "304 Not Modified"] {
        let r = answer(format!("HTTP/1.1 {status}\r\nContent-Length: 7\r\n\r\n").as_bytes())
            .await
            .unwrap();
        assert!(r.body.is_empty(), "{status}");
    }
}

#[tokio::test]
async fn an_interim_100_is_skipped() {
    let r =
        answer(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\nok")
            .await
            .unwrap();
    assert_eq!((r.status, r.body), (201, b"ok".to_vec()));
}

#[tokio::test]
async fn malformed_answers_are_values_not_panics() {
    for (reply, what) in [
        (
            &b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab"[..],
            "conflicting lengths",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: x\r\n\r\n",
            "a bad length",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nab",
            "a body cut short",
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
            "a chunk size that is not hex",
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel",
            "a chunk cut short",
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nokXX0\r\n\r\n",
            "a chunk with no CRLF",
        ),
        (b"HTTP/1.1 200 OK\r\n X: folded\r\n\r\n", "a folded header"),
        (
            b"HTTP/1.1 200 OK\r\nNoColon\r\n\r\n",
            "a header with no colon",
        ),
        (
            b"HTTP/1.1 200 OK\r\nBad Name: x\r\n\r\n",
            "a header name with a space",
        ),
        (b"NOT HTTP\r\n\r\n", "no status line"),
        (b"HTTP/1.1 abc OK\r\n\r\n", "a status that is not a number"),
        (b"", "an immediate close"),
        (b"HTTP/1.1 200 OK\r\nContent-Le", "a cut header"),
    ] {
        let e = answer(reply).await.unwrap_err();
        assert!(
            matches!(e, ClientError::Malformed(_) | ClientError::Reset(_)),
            "{what}: {e:?}"
        );
    }
}

#[tokio::test]
async fn limits_are_enforced() {
    let mut many = b"HTTP/1.1 200 OK\r\n".to_vec();
    for i in 0..101 {
        many.extend_from_slice(format!("X-{i}: v\r\n").as_bytes());
    }
    many.extend_from_slice(b"Content-Length: 0\r\n\r\n");
    assert!(
        matches!(answer(&many).await, Err(ClientError::Malformed(_))),
        "too many headers"
    );

    let mut big = b"HTTP/1.1 200 OK\r\nX-Big: ".to_vec();
    big.extend(std::iter::repeat_n(b'a', 70 * 1024));
    big.extend_from_slice(b"\r\nContent-Length: 0\r\n\r\n");
    assert!(
        matches!(answer(&big).await, Err(ClientError::Malformed(_))),
        "a header block over the limit"
    );

    let (addr, _) = serve(
        b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".to_vec(),
        Then::Close,
    )
    .await;
    let cfg = ClientConfig {
        max_body: 10,
        ..quick()
    };
    assert!(
        matches!(
            send(&addr, &get("/"), &cfg).await,
            Err(ClientError::Malformed(_))
        ),
        "a body over the limit"
    );
}

#[tokio::test]
async fn a_server_that_does_not_answer_times_out_and_one_that_is_gone_is_refused() {
    let (addr, _) = serve(Vec::new(), Then::Hang).await;
    let cfg = ClientConfig {
        timeout: Duration::from_millis(150),
        ..ClientConfig::default()
    };
    let started = std::time::Instant::now();
    assert_eq!(
        send(&addr, &get("/"), &cfg).await,
        Err(ClientError::Timeout)
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the configured timeout, not another"
    );
    // a port nothing listens on
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let gone = listener.local_addr().unwrap().to_string();
    drop(listener);
    assert!(matches!(
        send(&gone, &get("/"), &quick()).await,
        Err(ClientError::Refused(_))
    ));
}

#[tokio::test]
async fn an_unsendable_request_is_refused_before_it_is_sent() {
    for target in ["/a b", "/a\r\nX: y", "/a\n", "", "/a\0"] {
        let e = send("127.0.0.1:1", &get(target), &quick())
            .await
            .unwrap_err();
        assert!(matches!(e, ClientError::BadRequest(_)), "{target:?}: {e:?}");
    }
    let mut bad = get("/");
    bad.headers
        .push(("X-Evil".into(), "a\r\nInjected: 1".into()));
    assert!(matches!(
        send("127.0.0.1:1", &bad, &quick()).await,
        Err(ClientError::BadRequest(_))
    ));
    let mut name = get("/");
    name.headers.push(("Bad Name".into(), "x".into()));
    assert!(matches!(
        send("127.0.0.1:1", &name, &quick()).await,
        Err(ClientError::BadRequest(_))
    ));
    let mut method = get("/");
    method.method = "GE T".into();
    assert!(matches!(
        send("127.0.0.1:1", &method, &quick()).await,
        Err(ClientError::BadRequest(_))
    ));
}

#[tokio::test]
async fn a_later_chunk_that_overflows_the_body_is_an_error_not_a_panic() {
    for size in ["ffffffffffffffff", "fffffffffffffffe", "8000000000000000"] {
        let reply =
            format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n{size}\r\nhi");
        let e = answer(reply.as_bytes()).await.unwrap_err();
        assert!(matches!(e, ClientError::Malformed(_)), "{size}: {e:?}");
    }
}

#[tokio::test]
async fn the_status_is_three_digits_and_may_be_separated_by_a_tab() {
    for status in ["20", "2000", "000", "099", "1000"] {
        let reply = format!("HTTP/1.1 {status} X\r\nContent-Length: 0\r\n\r\n");
        let e = answer(reply.as_bytes()).await.unwrap_err();
        assert!(matches!(e, ClientError::Malformed(_)), "{status}");
    }
    let r = answer(b"HTTP/1.1\t200\tOK\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(r.status, 200);
    let r = answer(b"HTTP/1.1 200\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(r.status, 200, "no reason phrase");
}

#[tokio::test]
async fn header_values_are_read_as_iso_8859_1_and_trailers_are_counted() {
    let r = answer(b"HTTP/1.1 200 OK\r\nX-Latin: \xff\xfe\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(
        r.first("x-latin"),
        Some("\u{ff}\u{fe}"),
        "one character per byte, as Python"
    );
    let mut trailers = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n".to_vec();
    for i in 0..200 {
        trailers.extend_from_slice(format!("T-{i}: v\r\n").as_bytes());
    }
    trailers.extend_from_slice(b"\r\n");
    assert!(
        matches!(answer(&trailers).await, Err(ClientError::Malformed(_))),
        "too many trailers"
    );
}

#[test]
fn a_transport_failure_is_a_failed_step() {
    use parity::outcome::Outcome;
    let o: Outcome = ClientError::Timeout.into();
    assert_eq!(o, Outcome::Failed("timeout".into()));
    assert!(!o.passes());
}
