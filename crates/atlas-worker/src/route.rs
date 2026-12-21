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
}

pub fn target(request: &Incoming) -> Target {
    if request.method == "OPTIONS" {
        return Target::Preflight;
    }
    match request.path.as_str() {
        "/mcp" => Target::Mcp,
        path if path.starts_with("/api/") => Target::Api,
        path if crate::site::owns(path) => Target::Site,
        _ => Target::Assets,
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
        assert_eq!(target(&request("POST", "/mcp/x")), Target::Assets);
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
}
