//! Which part of the Worker answers a request.

use crate::http::Incoming;

#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// `OPTIONS` anywhere: the CORS preflight.
    Preflight,
    /// `/api/*` (and `/api/v1/*`).
    Api,
    /// Exactly `/mcp`.
    Mcp,
    /// `/places/<id>`, `/a2a`, `/.well-known/search`: see [`crate::site`].
    Site,
    /// Anything else, including `/mcp/*`: the static assets (a 404 if none).
    Assets,
    /// A write (`POST`, `PUT`, ...) to a static asset path: 405.
    WrongMethod,
}

pub fn target(request: &Incoming) -> Target {
    if request.method == "OPTIONS" {
        return Target::Preflight;
    }
    match request.path.as_str() {
        "/mcp" => Target::Mcp,
        path if path.starts_with("/api/") => Target::Api,
        path if crate::site::owns(path) => Target::Site,
        _ if !request.is_read() => Target::WrongMethod,
        _ => Target::Assets,
    }
}

/// Whether the answer needs the request body: POSTs to MCP, A2A and the planner.
/// Every other body stays unread, so the request can still be passed to the assets.
pub fn reads_body(request: &Incoming) -> bool {
    request.method == "POST"
        && match request.path.as_str() {
            "/mcp" | "/a2a" => true,
            path => matches!(crate::api::sub_path(path), Some("/plan" | "/plan/tour")),
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, path: &str) -> Incoming {
        Incoming {
            method: method.into(),
            path: path.into(),
            ..Incoming::default()
        }
    }

    #[test]
    fn routes() {
        assert_eq!(target(&request("OPTIONS", "/mcp")), Target::Preflight);
        assert_eq!(
            target(&request("OPTIONS", "/api/search")),
            Target::Preflight
        );
        assert_eq!(target(&request("GET", "/api/v1/search")), Target::Api);
        assert_eq!(target(&request("POST", "/mcp")), Target::Mcp);
        assert_eq!(target(&request("POST", "/mcp/x")), Target::WrongMethod);
        assert_eq!(target(&request("GET", "/mcp/x")), Target::Assets);
        assert_eq!(target(&request("POST", "/nope")), Target::WrongMethod);
        assert_eq!(target(&request("PUT", "/index.html")), Target::WrongMethod);
        assert_eq!(target(&request("GET", "/")), Target::Assets);
        assert_eq!(target(&request("GET", "/api")), Target::Assets);
        assert_eq!(
            target(&request("GET", "/places/gtadb:L12.md")),
            Target::Site
        );
        assert_eq!(target(&request("POST", "/a2a")), Target::Site);
        assert_eq!(target(&request("GET", "/.well-known/search")), Target::Site);
        assert_eq!(
            target(&request("GET", "/.well-known/mcp.json")),
            Target::Assets
        );
    }

    #[test]
    fn only_mcp_a2a_and_plan_posts_read_the_body() {
        for (method, path) in [
            ("POST", "/mcp"),
            ("POST", "/a2a"),
            ("POST", "/api/plan"),
            ("POST", "/api/v1/plan/tour"),
        ] {
            assert!(reads_body(&request(method, path)), "{method} {path}");
        }
        for (method, path) in [
            ("GET", "/mcp"),
            ("POST", "/api/search"),
            ("POST", "/api/docs"),
            ("POST", "/nope"),
            ("PUT", "/a2a"),
        ] {
            assert!(!reads_body(&request(method, path)), "{method} {path}");
        }
    }
}
