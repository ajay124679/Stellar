//! The DevTools HTTP discovery endpoints.
//!
//! Only two GETs are needed (`/json/version` and `/json/list`) and only ever
//! against a loopback port, so this is a tiny HTTP/1.1 client over a plain
//! `TcpStream` rather than a full HTTP stack. It sends `Connection: close`,
//! supports `Content-Length`, chunked and read-to-EOF bodies, and caps the
//! response size so a misbehaving local service cannot exhaust memory.

use std::net::SocketAddr;
use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::error::HttpError;
use crate::types::{TargetInfo, VersionInfo};

/// Upper bound on a discovery response. `/json/list` for a busy Steam client
/// is a few KiB; anything near this is not a DevTools endpoint.
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

/// `GET /json/version`.
pub async fn version(addr: SocketAddr, timeout: Duration) -> Result<VersionInfo, HttpError> {
    get_json(addr, "/json/version", timeout).await
}

/// `GET /json/list` — every target, including ones we will not attach to.
pub async fn list(addr: SocketAddr, timeout: Duration) -> Result<Vec<TargetInfo>, HttpError> {
    get_json(addr, "/json/list", timeout).await
}

/// GET `path` and decode the JSON body.
pub async fn get_json<T: DeserializeOwned>(
    addr: SocketAddr,
    path: &str,
    timeout: Duration,
) -> Result<T, HttpError> {
    let body = get(addr, path, timeout).await?;
    serde_json::from_slice(&body).map_err(|source| HttpError::Json {
        addr: addr.to_string(),
        source,
    })
}

/// GET `path`, returning the body of a 2xx response.
pub async fn get(addr: SocketAddr, path: &str, timeout: Duration) -> Result<Vec<u8>, HttpError> {
    let addr_s = addr.to_string();
    match tokio::time::timeout(timeout, get_inner(addr, &addr_s, path)).await {
        Ok(r) => r,
        Err(_) => Err(HttpError::Timeout {
            addr: addr_s,
            after: timeout,
        }),
    }
}

async fn get_inner(addr: SocketAddr, addr_s: &str, path: &str) -> Result<Vec<u8>, HttpError> {
    let mut stream = TcpStream::connect(addr)
        .await
        .map_err(|source| HttpError::Connect {
            addr: addr_s.to_owned(),
            source,
        })?;
    let io = |source| HttpError::Io {
        addr: addr_s.to_owned(),
        source,
    };

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr_s}\r\nAccept: application/json\r\nConnection: close\r\nUser-Agent: stellar\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.map_err(io)?;

    let mut raw = Vec::with_capacity(8 * 1024);
    let mut chunk = [0u8; 8 * 1024];
    let mut parsed: Option<Head> = None;
    loop {
        let n = stream.read(&mut chunk).await.map_err(io)?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw.len() > MAX_RESPONSE {
            return Err(malformed(addr_s, "response exceeds size limit"));
        }
        if parsed.is_none() {
            parsed = parse_head(&raw).map_err(|r| malformed(addr_s, r))?;
        }
        // Stop as soon as a Content-Length body is complete; some servers
        // ignore `Connection: close` and would otherwise keep us waiting.
        if let Some(Head {
            body_start,
            framing: Framing::Length(len),
            ..
        }) = parsed
            && raw.len() >= body_start + len
        {
            break;
        }
    }

    let head = match parsed {
        Some(h) => h,
        None => parse_head(&raw)
            .map_err(|r| malformed(addr_s, r))?
            .ok_or_else(|| malformed(addr_s, "connection closed before headers"))?,
    };
    if !(200..300).contains(&head.status) {
        return Err(HttpError::Status {
            addr: addr_s.to_owned(),
            path: path.to_owned(),
            status: head.status,
        });
    }
    let body = &raw[head.body_start..];
    match head.framing {
        Framing::Length(len) => {
            if body.len() < len {
                return Err(malformed(addr_s, "body shorter than Content-Length"));
            }
            Ok(body[..len].to_vec())
        }
        Framing::Chunked => decode_chunked(body).map_err(|r| malformed(addr_s, r)),
        Framing::UntilClose => Ok(body.to_vec()),
    }
}

fn malformed(addr: &str, reason: &str) -> HttpError {
    HttpError::Malformed {
        addr: addr.to_owned(),
        reason: reason.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    Length(usize),
    Chunked,
    UntilClose,
}

#[derive(Debug, Clone, Copy)]
struct Head {
    status: u16,
    body_start: usize,
    framing: Framing,
}

/// `Ok(None)` means "need more bytes".
fn parse_head(raw: &[u8]) -> Result<Option<Head>, &'static str> {
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if raw.len() > 64 * 1024 {
            Err("headers too large")
        } else {
            Ok(None)
        };
    };
    let text = std::str::from_utf8(&raw[..end]).map_err(|_| "headers are not UTF-8")?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().ok_or("empty response")?;
    let mut parts = status_line.splitn(3, ' ');
    let proto = parts.next().unwrap_or_default();
    if !proto.starts_with("HTTP/1.") {
        return Err("not an HTTP/1.x response");
    }
    let status = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or("bad status code")?;

    let mut framing = Framing::UntilClose;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            framing = Framing::Length(value.parse().map_err(|_| "bad Content-Length")?);
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            framing = Framing::Chunked;
            break;
        }
    }
    Ok(Some(Head {
        status,
        body_start: end + 4,
        framing,
    }))
}

fn decode_chunked(mut body: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or("truncated chunk size")?;
        let size_str = std::str::from_utf8(&body[..line_end]).map_err(|_| "bad chunk size")?;
        let size_str = size_str.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_str, 16).map_err(|_| "bad chunk size")?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err("truncated chunk");
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    async fn serve_once(response: &'static [u8]) -> SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            s.write_all(response).await.unwrap();
            // keep the socket open briefly to prove Content-Length framing works
            tokio::time::sleep(Duration::from_millis(300)).await;
        });
        addr
    }

    const T: Duration = Duration::from_secs(2);

    #[tokio::test]
    async fn content_length_without_close() {
        let addr = serve_once(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 19\r\n\r\n{\"Browser\":\"Chr/1\"}").await;
        let start = std::time::Instant::now();
        let v = version(addr, T).await.unwrap();
        assert_eq!(v.browser, "Chr/1");
        assert!(
            start.elapsed() < Duration::from_millis(250),
            "did not wait for close"
        );
    }

    #[tokio::test]
    async fn chunked_body() {
        let addr = serve_once(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n[{\"i\r\n1f\r\nd\":\"x\",\"type\":\"page\",\"url\":\"\"}]\r\n0\r\n\r\n").await;
        let l = list(addr, T).await.unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].target_id.as_str(), "x");
    }

    #[tokio::test]
    async fn non_2xx_is_status_error() {
        let addr = serve_once(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
        assert!(matches!(
            version(addr, T).await,
            Err(HttpError::Status { status: 404, .. })
        ));
    }

    #[tokio::test]
    async fn garbage_is_malformed() {
        let addr = serve_once(b"SSH-2.0-OpenSSH_9.6\r\n\r\n").await;
        assert!(matches!(
            version(addr, T).await,
            Err(HttpError::Malformed { .. })
        ));
    }

    #[tokio::test]
    async fn refused_is_connect_error() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        // Windows retries a refused SYN for about two seconds before reporting
        // it, so give it room: this test is about classifying the error, not
        // about how quickly the OS gives up.
        assert!(matches!(
            version(addr, Duration::from_secs(10)).await,
            Err(HttpError::Connect { .. })
        ));
    }

    #[tokio::test]
    async fn silent_server_times_out() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (_s, _) = l.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let r = version(addr, Duration::from_millis(200)).await;
        assert!(matches!(r, Err(HttpError::Timeout { .. })));
    }
}
