//! A plain request and reply, and the HTTP rules every route shares: open
//! CORS, query decoding, ETags and `Accept: text/markdown`. No Workers types,
//! so all of it is tested natively.

/// One incoming request. Header names are lower case.
#[derive(Clone, Debug, Default)]
pub struct Incoming {
    pub method: String,
    pub path: String,
    /// The raw query string, without `?`.
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Incoming {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn is_read(&self) -> bool {
        self.method == "GET" || self.method == "HEAD"
    }
}

/// One reply. Header names are lower case.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

pub const JSON: &str = "application/json";
pub const MARKDOWN: &str = "text/markdown; charset=utf-8";

impl Reply {
    pub fn empty(status: u16) -> Reply {
        Reply {
            status,
            headers: Vec::new(),
            body: String::new(),
        }
    }

    pub fn json(status: u16, body: String) -> Reply {
        Reply::empty(status).with("content-type", JSON).body(body)
    }

    pub fn body(mut self, body: String) -> Reply {
        self.body = body;
        self
    }

    /// Sets a header, replacing any earlier value.
    pub fn with(mut self, name: &str, value: &str) -> Reply {
        self.headers.retain(|(k, _)| k != name);
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Open CORS, as the TypeScript Worker sent on every API and MCP response.
pub const CORS: [(&str, &str); 5] = [
    ("access-control-allow-origin", "*"),
    ("access-control-allow-methods", "GET, HEAD, POST, OPTIONS"),
    ("access-control-allow-headers", "*"),
    ("access-control-expose-headers", "*"),
    ("access-control-max-age", "86400"),
];

/// The answer to any `OPTIONS` request.
pub fn preflight() -> Reply {
    Reply::empty(204)
}

/// 405 with the methods the path does accept.
pub fn method_not_allowed(allow: &str) -> Reply {
    Reply::empty(405).with("allow", allow)
}

/// The largest request body read (MCP, A2A, the planner). Real ones are a few KB.
pub const MAX_BODY: usize = 64 * 1024;

pub fn too_large() -> Reply {
    let body = format!(r#"{{"_tag":"PayloadTooLarge","limit":{MAX_BODY}}}"#);
    Reply::json(413, body)
}

/// 413 when `Content-Length` already says the body is over [`MAX_BODY`].
pub fn oversized(request: &Incoming) -> Option<Reply> {
    let declared = request
        .header("content-length")?
        .trim()
        .parse::<u64>()
        .ok()?;
    (declared > MAX_BODY as u64).then(too_large)
}

/// Adds CORS and drops the body of a `HEAD` reply. Every reply passes here.
pub fn finish(request: &Incoming, mut reply: Reply) -> Reply {
    for (name, value) in CORS {
        reply = reply.with(name, value);
    }
    if request.method == "HEAD" {
        reply.body.clear();
    }
    reply
}

/// `URLSearchParams` decoding: `&`-separated pairs, `+` is a space, percent escapes.
pub fn query_pairs(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (form_decode(key), form_decode(value))
        })
        .collect()
}

fn form_decode(part: &str) -> String {
    percent_decode(&part.replace('+', " "))
}

/// Decodes `%XX` escapes; a malformed escape stays as written, bad UTF-8 becomes U+FFFD.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], hex_pair(bytes.get(i + 1..i + 3))) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_pair(pair: Option<&[u8]>) -> Option<u8> {
    let pair = std::str::from_utf8(pair?).ok()?;
    u8::from_str_radix(pair, 16).ok()
}

/// The TypeScript test: `/\btext\/markdown\b/` on the Accept header.
pub fn wants_markdown(request: &Incoming) -> bool {
    request
        .header("accept")
        .is_some_and(|accept| accept.contains("text/markdown"))
}

/// Identifies the code that shapes responses. Set `ATLAS_WORKER_REVISION`
/// (e.g. the git commit) at build time so a code change alone also changes ETags.
pub const REVISION: &str = match option_env!("ATLAS_WORKER_REVISION") {
    Some(revision) => revision,
    None => env!("CARGO_PKG_VERSION"),
};

/// A weak validator for one representation: the data (bundle sha256), the
/// code revision and the Markdown variant. Weak, because Cloudflare drops a
/// strong ETag from a response it compresses.
pub fn etag(bundle_sha256: &str, markdown: bool) -> String {
    let data = &bundle_sha256[..bundle_sha256.len().min(16)];
    let variant = if markdown { "-md" } else { "" };
    format!("W/\"{data}-{REVISION}{variant}\"")
}

/// `If-None-Match` with weak comparison against any listed tag. `*` never
/// matches here: these checks run before anyone knows the resource exists.
pub fn not_modified(request: &Incoming, etag: &str) -> bool {
    let Some(header) = request.header("if-none-match") else {
        return false;
    };
    let wanted = opaque(etag);
    header
        .split(',')
        .map(str::trim)
        .any(|tag| opaque(tag) == wanted)
}

fn opaque(tag: &str) -> &str {
    tag.strip_prefix("W/").unwrap_or(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(headers: &[(&str, &str)]) -> Incoming {
        let headers = headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Incoming {
            method: "GET".into(),
            path: "/api/types".into(),
            headers,
            ..Incoming::default()
        }
    }

    #[test]
    fn query_pairs_follow_url_search_params() {
        let pairs = query_pairs("q=sea+side&x=-1.5&&where=speed%3E%3D200&flag&bad=%zz&utf=%C3%A9");
        let expect = [
            ("q", "sea side"),
            ("x", "-1.5"),
            ("where", "speed>=200"),
            ("flag", ""),
            ("bad", "%zz"),
            ("utf", "é"),
        ];
        let expect: Vec<(String, String)> = expect
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        assert_eq!(pairs, expect);
        assert_eq!(percent_decode("a%2Bb%"), "a+b%");
    }

    #[test]
    fn cors_on_every_reply_and_head_has_no_body() {
        let mut head = get(&[]);
        head.method = "HEAD".into();
        let reply = finish(&head, Reply::json(200, "{}".into()));
        assert_eq!(reply.header("access-control-allow-origin"), Some("*"));
        assert_eq!(
            reply.header("access-control-allow-methods"),
            Some("GET, HEAD, POST, OPTIONS")
        );
        assert!(reply.body.is_empty());
        assert_eq!(finish(&get(&[]), Reply::json(200, "{}".into())).body, "{}");
    }

    #[test]
    fn etags_compare_weakly_and_vary_by_markdown() {
        let sha = "8846cf636ecb68dd47b81c64c1336dd5f91c09fad207053ff1cc09ca9b819050";
        let tag = etag(sha, false);
        assert!(tag.starts_with("W/\"8846cf636ecb68dd-"));
        assert_ne!(tag, etag(sha, true));
        assert!(not_modified(&get(&[("if-none-match", &tag)]), &tag));
        assert!(not_modified(
            &get(&[("if-none-match", &format!("\"x\", {}", &tag[2..]))]),
            &tag
        ));
        assert!(!not_modified(&get(&[("if-none-match", "*")]), &tag));
        assert!(!not_modified(
            &get(&[("if-none-match", "W/\"other\"")]),
            &tag
        ));
        assert!(!not_modified(&get(&[]), &tag));
    }

    #[test]
    fn bodies_over_the_limit_are_refused_by_declared_length() {
        let with_length = |n: usize| get(&[("content-length", &n.to_string())]);
        assert_eq!(oversized(&with_length(MAX_BODY)), None);
        assert_eq!(oversized(&get(&[])), None);
        let reply = oversized(&with_length(MAX_BODY + 1)).expect("413");
        assert_eq!(reply.status, 413);
        assert!(reply.body.contains("PayloadTooLarge"));
    }

    #[test]
    fn markdown_is_negotiated_from_accept() {
        assert!(wants_markdown(&get(&[(
            "accept",
            "text/markdown, application/json;q=0.5"
        )])));
        assert!(!wants_markdown(&get(&[("accept", "application/json")])));
        assert!(!wants_markdown(&get(&[])));
    }
}
