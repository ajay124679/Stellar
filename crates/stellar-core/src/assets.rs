//! Files Stellar serves to Steam's windows itself, by answering requests the
//! page makes (CDP `Fetch`), never through a network server.
//!
//! Millennium serves a theme's files at `https://millennium.host/v1/themes/…`.
//! Answering the same address lets a Millennium theme link its stylesheets,
//! fonts and scripts by URL, as it does under Millennium: each file is loaded
//! once and cached by the browser, instead of being copied into every window.

use std::fmt;
use std::sync::Arc;

/// One answer to a request.
#[derive(Debug, Clone)]
pub struct Asset {
    pub status: u16,
    /// Content type; empty for bodiless answers (304, 404).
    pub mime: &'static str,
    pub body: Vec<u8>,
    /// Strong validator: `If-None-Match` with it gets a bodiless 304.
    pub etag: Option<String>,
    /// `Cache-Control`; empty means `no-cache` (always revalidate).
    pub cache: &'static str,
}

impl Asset {
    pub fn not_found() -> Self {
        Self {
            status: 404,
            mime: "text/plain",
            body: b"not found".to_vec(),
            etag: None,
            cache: "",
        }
    }
}

/// Where served files come from.
pub trait AssetSource: Send + Sync + 'static {
    /// URL patterns (`Fetch` wildcard syntax) this source answers. Requests
    /// to anything else are never paused.
    fn patterns(&self) -> Vec<String>;
    /// Answer `GET url`. `if_none_match` is the request's validator, if any.
    fn get(&self, url: &str, if_none_match: Option<&str>) -> Asset;
}

/// A shared [`AssetSource`] for [`SupervisorConfig`](crate::SupervisorConfig).
#[derive(Clone)]
pub struct Assets(pub Arc<dyn AssetSource>);

impl fmt::Debug for Assets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Assets").field(&self.0.patterns()).finish()
    }
}

/// Standard base64, for `Fetch.fulfillRequest` bodies and data URIs.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Answer one paused request on `session`. Never leaves it hanging: any
/// failure to build an answer becomes a 404.
pub(crate) async fn answer(
    session: stellar_cdp::Session,
    source: Assets,
    request_id: String,
    url: String,
    method: String,
    headers: Vec<(String, String)>,
) {
    use stellar_cdp::commands::fetch::{FulfillRequest, HeaderEntry};
    let inm = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("if-none-match"))
        .map(|(_, v)| v.clone());
    let asset = if method.eq_ignore_ascii_case("GET") || method.eq_ignore_ascii_case("HEAD") {
        let src = source.clone();
        tokio::task::spawn_blocking(move || src.0.get(&url, inm.as_deref()))
            .await
            .unwrap_or_else(|_| Asset::not_found())
    } else {
        Asset {
            status: 405,
            mime: "text/plain",
            body: Vec::new(),
            etag: None,
            cache: "",
        }
    };
    let mut response_headers = vec![
        // Fonts and module scripts load with CORS from Steam's own origin.
        HeaderEntry {
            name: "Access-Control-Allow-Origin".into(),
            value: "*".into(),
        },
        HeaderEntry {
            name: "Cache-Control".into(),
            value: if asset.cache.is_empty() {
                "no-cache"
            } else {
                asset.cache
            }
            .into(),
        },
    ];
    if !asset.mime.is_empty() {
        response_headers.push(HeaderEntry {
            name: "Content-Type".into(),
            value: asset.mime.into(),
        });
    }
    if let Some(etag) = &asset.etag {
        response_headers.push(HeaderEntry {
            name: "ETag".into(),
            value: etag.clone(),
        });
    }
    let body = (!asset.body.is_empty() && !method.eq_ignore_ascii_case("HEAD"))
        .then(|| base64(&asset.body));
    let status = asset.status;
    match session
        .call(&FulfillRequest {
            request_id,
            response_code: status,
            response_headers,
            body,
        })
        .await
    {
        Ok(_) => tracing::debug!(status, "answered a theme file request"),
        Err(e) => tracing::debug!(%e, "could not answer a theme file request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
