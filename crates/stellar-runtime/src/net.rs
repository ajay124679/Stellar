//! `stellar.net.get`: HTTPS GET requests made by the host for plugins with
//! the `network` permission.
//!
//! Plugins could already `fetch` from the page when they declare `network`,
//! but Steam's pages can block that (Content-Security-Policy on web pages,
//! CORS on most APIs). The host makes the request instead, under tighter
//! rules than the page has:
//!
//! * `https://` only, GET only, no redirects, port 443 only;
//! * public hosts only: names are resolved first, every address must be a
//!   public one, and the connection is pinned to it, so a plugin can't reach
//!   `localhost`, Steam's debug port or anything on your LAN;
//! * no cookies, ever: the host has none, and Steam's session never leaves
//!   Steam's pages;
//! * a few request headers (`Authorization`, `Accept`, `Accept-Language`);
//! * at most 1 MiB back, within 10 seconds.
//!
//! The transfer itself is done by the operating system's `curl` (shipped
//! with Windows 10 and later, macOS and Linux distributions), so Stellar
//! carries no TLS stack of its own. Its configuration, headers included, is
//! passed on stdin, so API keys never appear in the process list.

use std::io::{Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde_json::Value;

/// The largest response body handed back to a plugin.
pub(crate) const MAX_BODY: usize = 1024 * 1024;
const MAX_URL: usize = 2048;
const MAX_HEADERS: usize = 8;
const ALLOWED_HEADERS: [&str; 3] = ["authorization", "accept", "accept-language"];
/// Separates the body from the status code in curl's output.
const STATUS_MARK: &str = "\n__stellar_status__";

/// A checked request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GetRequest {
    pub url: String,
    pub host: String,
    pub headers: Vec<(String, String)>,
}

/// Replaces the real transfer, for tests and for embedders. Receives the
/// URL and headers and returns `(status, body)`.
pub type HttpFn = dyn Fn(&str, &[(String, String)]) -> Result<(u16, String), String> + Send + Sync;

/// A [`HttpFn`] for [`crate::HostConfig::http`].
#[derive(Clone)]
pub struct HttpOverride(pub Arc<HttpFn>);

impl std::fmt::Debug for HttpOverride {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpOverride(..)")
    }
}

/// Valve's domains (Steam's servers, store, community, CDNs, chat).
const VALVE: [&str; 13] = [
    "steampowered.com",
    "steamcommunity.com",
    "steamgames.com",
    "steamstatic.com",
    "steamcontent.com",
    "steamserver.net",
    "steamusercontent.com",
    "steam-chat.com",
    "steamchina.com",
    "valvesoftware.com",
    "steamcommunity-a.akamaihd.net",
    "steamstore-a.akamaihd.net",
    "steamcdn-a.akamaihd.net",
];

/// Check a plugin's `{ url, headers }`.
pub(crate) fn parse(args: &Value) -> Result<GetRequest, String> {
    let raw = args
        .get("url")
        .and_then(Value::as_str)
        .ok_or("net.get needs a url")?;
    if raw.len() > MAX_URL {
        return Err("url is too long".into());
    }
    let url = url::Url::parse(raw).map_err(|e| format!("not a valid url: {e}"))?;
    if url.scheme() != "https" {
        return Err("only https:// urls are allowed".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("urls with a user name or password are not allowed".into());
    }
    if url.port().is_some_and(|p| p != 443) {
        return Err("only the standard https port is allowed".into());
    }
    let host = match url.host() {
        Some(url::Host::Domain(d)) => d.to_ascii_lowercase(),
        Some(_) => return Err("use a host name, not an IP address".into()),
        None => return Err("the url has no host".into()),
    };
    if host == "localhost" || host.ends_with(".localhost") || !host.contains('.') {
        return Err("only public hosts are allowed".into());
    }
    // Nothing in Stellar talks to Valve's servers on a plugin's behalf.
    if VALVE
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
    {
        return Err("Steam's and Valve's own servers are off limits".into());
    }

    let mut headers = Vec::new();
    if let Some(h) = args.get("headers") {
        let map = match h {
            Value::Null => None,
            Value::Object(m) => Some(m),
            _ => return Err("headers must be an object".into()),
        };
        for (name, value) in map.into_iter().flatten() {
            let lower = name.to_ascii_lowercase();
            if !ALLOWED_HEADERS.contains(&lower.as_str()) {
                return Err(format!(
                    "header \"{name}\" is not allowed; use {}",
                    ALLOWED_HEADERS.join(", ")
                ));
            }
            let value = value.as_str().ok_or("header values must be strings")?;
            if value.len() > 4096 || value.chars().any(char::is_control) {
                return Err(format!("header \"{name}\" has an invalid value"));
            }
            headers.push((lower, value.to_owned()));
        }
    }
    if headers.len() > MAX_HEADERS {
        return Err("too many headers".into());
    }
    let mut url = url;
    url.set_fragment(None);
    Ok(GetRequest {
        url: url.to_string(),
        host,
        headers,
    })
}

/// Whether `ip` is reachable on the public internet (not loopback, private,
/// link-local, carrier-grade NAT, documentation, multicast or reserved).
pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [o0, o1, ..] = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_broadcast()
                || a.is_documentation()
                || a.is_unspecified()
                || a.is_multicast()
                || o0 == 0
                || o0 >= 240
                || (o0 == 100 && (o1 & 0xc0) == 64)
                || (o0 == 198 && (o1 & 0xfe) == 18)
                || (o0 == 192 && o1 == 0))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s0 = a.segments()[0];
            !(a.is_loopback()
                || a.is_unspecified()
                || a.is_multicast()
                || (s0 & 0xfe00) == 0xfc00
                || (s0 & 0xffc0) == 0xfe80
                || (s0 == 0x2001 && a.segments()[1] == 0x0db8)
                || s0 == 0x0064)
        }
    }
}

/// Make the request: through `over` when given, otherwise with curl.
/// Blocking; run it off the host loop.
pub(crate) fn get(req: &GetRequest, over: Option<&HttpOverride>) -> Result<Value, String> {
    let (status, body) = match over {
        Some(f) => (f.0)(&req.url, &req.headers)?,
        None => curl(req)?,
    };
    if body.len() > MAX_BODY {
        return Err("the response is larger than 1 MiB".into());
    }
    Ok(serde_json::json!({ "status": status, "body": body }))
}

/// An HTTPS GET with the same rules as `stellar.net.get`, for Stellar's own
/// use (the update check). Returns `(status, body)`.
pub fn https_get(url: &str, headers: &[(&str, &str)]) -> Result<(u16, String), String> {
    let map: serde_json::Map<String, Value> = headers
        .iter()
        .map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned())))
        .collect();
    let req = parse(&serde_json::json!({ "url": url, "headers": map }))?;
    curl(&req)
}

/// Download `url` to `dest` over HTTPS, following at most five redirects
/// (all HTTPS) and stopping past `max_bytes`. For release files, which
/// GitHub serves through a redirect to its file host.
pub fn download(url: &str, dest: &std::path::Path, max_bytes: u64) -> Result<(), String> {
    let req = parse(&serde_json::json!({ "url": url }))?;
    // A host that resolves to a private address (this computer, the local
    // network) is refused, as for plugins. One that doesn't resolve here is
    // left to curl, which may reach it through a proxy. Redirects (GitHub
    // sends release files to its storage host) stay HTTPS.
    let pin = match public_pin(&req.host) {
        Ok(pin) => Some(pin),
        Err(e) if e.ends_with("is not a public host") => return Err(e),
        Err(_) => None,
    };
    let mut cmd = Command::new(curl_exe()?);
    cmd.arg("-q"); // first, or curl reads ~/.curlrc
    if let Some(pin) = &pin {
        cmd.args(["--resolve", pin]);
    }
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-redirs",
        "5",
        "--max-time",
        "600",
        "--max-filesize",
    ])
    .arg(max_bytes.to_string())
    .arg("--output")
    .arg(dest)
    .args(["--config", "-"])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(curl_config(&req).as_bytes())
            .map_err(|e| format!("could not configure curl: {e}"))?;
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    match status.code() {
        Some(0) => Ok(()),
        Some(22) => Err(format!("{} answered with an error", req.host)),
        Some(63) => Err("the download is larger than expected".into()),
        Some(28) => Err("the download took too long".into()),
        Some(n) => Err(format!("download from {} failed (curl exit {n})", req.host)),
        None => Err("the download was stopped".into()),
    }
}

/// Resolve `host` and check every address is public; the `--resolve` pin
/// that makes curl connect to the address checked (no second lookup).
fn public_pin(host: &str) -> Result<String, String> {
    let ip = (host, 443)
        .to_socket_addrs()
        .map_err(|_| format!("could not look up {host}"))?
        .map(|a| a.ip())
        .collect::<Vec<_>>();
    if ip.is_empty() || !ip.iter().all(|a| is_public(*a)) {
        return Err(format!("{host} is not a public host"));
    }
    Ok(match ip[0] {
        IpAddr::V4(a) => format!("{host}:443:{a}"),
        IpAddr::V6(a) => format!("{host}:443:[{a}]"),
    })
}

fn curl(req: &GetRequest) -> Result<(u16, String), String> {
    let pin = public_pin(&req.host)?;

    let mut cmd = Command::new(curl_exe()?);
    cmd.args([
        "-q", // ignore any .curlrc
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--max-redirs",
        "0",
        "--max-time",
        "10",
        "--max-filesize",
        "1048576",
        "--resolve",
        &pin,
        "--config",
        "-",
        "--output",
        "-",
        "--write-out",
    ])
    .arg(format!("{STATUS_MARK}%{{http_code}}"))
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(curl_config(req).as_bytes())
            .map_err(|e| format!("could not configure curl: {e}"))?;
    }
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let limit = (MAX_BODY + 256) as u64;
        stdout
            .take(limit)
            .read_to_end(&mut out)
            .map_err(|e| e.to_string())?;
        if out.len() as u64 >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the response is larger than 1 MiB".into());
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(match status.code() {
            Some(6) => format!("could not look up {}", req.host),
            Some(7) => format!("could not connect to {}", req.host),
            Some(28) => format!("{} did not answer in time", req.host),
            Some(35 | 51 | 58 | 60) => format!("secure connection to {} failed", req.host),
            Some(63) => "the response is larger than 1 MiB".into(),
            Some(n) => format!("request to {} failed (curl exit {n})", req.host),
            None => "the request was stopped".into(),
        });
    }
    split_output(&out)
}

/// curl's config file syntax: one `option = "value"` per line.
fn curl_config(req: &GetRequest) -> String {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut c = format!("url = \"{}\"\n", quote(&req.url));
    for (name, value) in &req.headers {
        c.push_str(&format!("header = \"{}: {}\"\n", quote(name), quote(value)));
    }
    c
}

fn split_output(out: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(out);
    let at = text.rfind(STATUS_MARK).ok_or("curl returned no status")?;
    let status = text[at + STATUS_MARK.len()..]
        .trim()
        .parse::<u16>()
        .map_err(|_| "curl returned no status")?;
    Ok((status, text[..at].to_owned()))
}

/// The system curl, by absolute path where there's a standard one, so a
/// `curl` planted earlier on PATH isn't picked up.
fn curl_exe() -> Result<std::path::PathBuf, String> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let exe = std::path::Path::new(&root)
            .join("System32")
            .join("curl.exe");
        return if exe.is_file() {
            Ok(exe)
        } else {
            Err("Windows' curl.exe was not found (it ships with Windows 10 1803 and later)".into())
        };
    }
    for p in [
        "/usr/bin/curl",
        "/bin/curl",
        "/usr/local/bin/curl",
        "/opt/homebrew/bin/curl",
    ] {
        if std::path::Path::new(p).is_file() {
            return Ok(p.into());
        }
    }
    Err("curl was not found; install it to use plugins that need the network".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn valve_servers_are_refused() {
        for url in [
            "https://steamcommunity.com/id/x",
            "https://api.steampowered.com/ISteamUser/x",
            "https://store.steampowered.com/",
            "https://cdn.akamai.steamstatic.com/x.jpg",
            "https://steamcommunity-a.akamaihd.net/x",
        ] {
            let e = parse(&json!({ "url": url })).unwrap_err();
            assert!(e.contains("off limits"), "{url}: {e}");
        }
        // A look-alike that isn't Valve's is fine.
        assert!(parse(&json!({ "url": "https://notsteamcommunity.com/x" })).is_ok());
        assert!(parse(&json!({ "url": "https://open.faceit.com/data/v4/players" })).is_ok());
    }

    #[test]
    fn accepts_a_plain_https_get() {
        let r = parse(&json!({
            "url": "https://open.faceit.com/data/v4/players?game=cs2&game_player_id=76561197960287930#x",
            "headers": { "Authorization": "Bearer abc", "Accept": "application/json" }
        }))
        .unwrap();
        assert_eq!(r.host, "open.faceit.com");
        assert!(!r.url.contains('#'));
        assert_eq!(
            r.headers,
            vec![
                ("authorization".into(), "Bearer abc".into()),
                ("accept".into(), "application/json".into())
            ]
        );
    }

    #[test]
    fn refuses_anything_that_isnt_a_public_https_get() {
        for (url, why) in [
            ("http://example.com/", "https"),
            ("https://127.0.0.1/", "IP address"),
            ("https://[::1]/", "IP address"),
            ("https://localhost/", "public"),
            ("https://intranet/", "public"),
            ("https://a.localhost/", "public"),
            ("https://example.com:8080/", "port"),
            ("https://user:pw@example.com/", "user name"),
            ("file:///etc/passwd", "https"),
            ("not a url", "valid"),
        ] {
            let err = parse(&json!({ "url": url })).unwrap_err();
            assert!(err.contains(why), "{url}: {err}");
        }
        for headers in [
            json!({ "Cookie": "steamLoginSecure=x" }),
            json!({ "Host": "localhost" }),
            json!({ "Authorization": "a\r\nCookie: x" }),
            json!({ "Accept": 1 }),
        ] {
            assert!(
                parse(&json!({ "url": "https://example.com/", "headers": headers })).is_err(),
                "{headers}"
            );
        }
    }

    #[test]
    fn only_public_addresses_count() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.1.1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "151.101.1.69", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn curl_config_quotes_values_and_output_splits() {
        let req = GetRequest {
            url: "https://example.com/a?b=\"c\"".into(),
            host: "example.com".into(),
            headers: vec![("authorization".into(), "Bearer a\\b".into())],
        };
        assert_eq!(
            curl_config(&req),
            "url = \"https://example.com/a?b=\\\"c\\\"\"\nheader = \"authorization: Bearer a\\\\b\"\n"
        );
        let out = format!("{{\"ok\":1}}{STATUS_MARK}200");
        assert_eq!(
            split_output(out.as_bytes()).unwrap(),
            (200, "{\"ok\":1}".into())
        );
        assert!(split_output(b"garbage").is_err());
    }

    #[test]
    fn override_replaces_the_transfer_and_caps_the_body() {
        let req = parse(&json!({ "url": "https://example.com/" })).unwrap();
        let ok = HttpOverride(Arc::new(|url, _| Ok((404, format!("missing {url}")))));
        assert_eq!(
            get(&req, Some(&ok)).unwrap(),
            json!({ "status": 404, "body": "missing https://example.com/" })
        );
        let big = HttpOverride(Arc::new(|_, _| Ok((200, "x".repeat(MAX_BODY + 1)))));
        assert!(get(&req, Some(&big)).unwrap_err().contains("1 MiB"));
    }
}
