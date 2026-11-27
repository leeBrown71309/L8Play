//! JSON over HTTPS for the store services, through the store [`Transport`] (fixed host allow-list).
//! Error texts name the service and the HTTP status only: never a URL, a token or a response body.

use serde_json::Value;

use crate::cloud::transport::{Method, Request, Transport};
use crate::error::{CoreError, CoreResult};
use crate::redact::register_secret;

/// Tokens from a store's sign-in or refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreTokens {
    pub access_token: String,
    /// The store rotates it on every use: the new one must replace the saved one.
    pub refresh_token: String,
    pub account_name: Option<String>,
}

impl StoreTokens {
    /// Makes both tokens unloggable from now on (the log layer masks registered values).
    pub fn register(&self) {
        register_secret(&self.access_token);
        register_secret(&self.refresh_token);
    }
}

/// Maps a non-success status: 400/401/403 on a token request mean the saved sign-in is no longer valid.
pub fn status_error(service: &str, status: u16, token_request: bool) -> CoreError {
    match status {
        401 | 403 => CoreError::Auth(format!("{service} refused the sign-in (HTTP {status})")),
        400 if token_request => CoreError::Auth(format!("{service} refused the sign-in (HTTP 400)")),
        429 => CoreError::Busy(format!("{service} is limiting requests; try again later")),
        _ => CoreError::External(format!("{service} answered HTTP {status}")),
    }
}

fn parse_body(service: &str, body: &[u8]) -> CoreResult<Value> {
    serde_json::from_slice(body).map_err(|_| CoreError::External(format!("{service} sent an unexpected answer")))
}

/// GET with an optional bearer token; the body must be JSON.
pub fn get_json(transport: &dyn Transport, service: &str, url: &str, bearer: Option<&str>) -> CoreResult<Value> {
    let mut request = Request::new(Method::Get, url).header("Accept", "application/json");
    if let Some(token) = bearer {
        request = request.bearer(token);
    }
    let response = transport.send(&request)?;
    if !response.is_success() {
        return Err(status_error(service, response.status, false));
    }
    parse_body(service, &response.body)
}

/// POST of an `application/x-www-form-urlencoded` body to a token endpoint, with optional basic auth.
pub fn post_token_form(
    transport: &dyn Transport,
    service: &str,
    url: &str,
    form: &str,
    basic_auth: Option<&str>,
) -> CoreResult<Value> {
    let (status, json) = send_token_form(transport, url, form, basic_auth)?;
    if !(200..300).contains(&status) {
        return Err(status_error(service, status, true));
    }
    json.ok_or_else(|| CoreError::External(format!("{service} sent an unexpected answer")))
}

/// Same POST, returning the status and the JSON body whatever the status: a caller that polls needs the
/// error code of a refusal ("still waiting" is a 400 with a known code).
pub fn send_token_form(
    transport: &dyn Transport,
    url: &str,
    form: &str,
    basic_auth: Option<&str>,
) -> CoreResult<(u16, Option<Value>)> {
    let mut request = Request::new(Method::Post, url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(form.as_bytes().to_vec());
    if let Some(credentials) = basic_auth {
        request = request.header("Authorization", format!("basic {credentials}"));
    }
    let response = transport.send(&request)?;
    Ok((response.status, serde_json::from_slice(&response.body).ok()))
}

/// Standard base64 with padding (RFC 4648 §4), for HTTP basic credentials.
pub fn base64_standard(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple =
            chunk.iter().enumerate().fold(0u32, |acc, (index, byte)| acc | u32::from(*byte) << (16 - 8 * index));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((triple >> (18 - 6 * index)) & 0x3f) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A required string field of a JSON object.
pub fn required_str(service: &str, json: &Value, field: &str) -> CoreResult<String> {
    json.get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| CoreError::External(format!("{service} sent no {field}")))
}

/// Trims a store title and caps its length (a title is a short label; anything longer is malformed).
pub fn clean_title(raw: &str) -> Option<String> {
    let title: String = raw.trim().chars().take(200).collect();
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
pub mod fake {
    //! A scripted transport for the store tests: each request is matched by URL prefix.

    use std::sync::Mutex;

    use crate::cloud::transport::{Request, Response, Transport};
    use crate::error::{CoreError, CoreResult};

    #[derive(Default)]
    pub struct FakeTransport {
        routes: Vec<(String, u16, String)>,
        pub requests: Mutex<Vec<Request>>,
    }

    impl FakeTransport {
        pub fn route(mut self, url_prefix: &str, status: u16, body: &str) -> Self {
            self.routes.push((url_prefix.to_owned(), status, body.to_owned()));
            self
        }

        pub fn urls(&self) -> Vec<String> {
            self.requests.lock().map(|requests| requests.iter().map(|r| r.url.clone()).collect()).unwrap_or_default()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> CoreResult<Response> {
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request.clone());
            }
            // The longest matching prefix wins, so a specific route can override a general one.
            let route = self
                .routes
                .iter()
                .filter(|(prefix, _, _)| request.url.starts_with(prefix.as_str()))
                .max_by_key(|(prefix, _, _)| prefix.len())
                .ok_or_else(|| CoreError::External(format!("no fake route for {}", request.url)))?;
            Ok(Response { status: route.1, headers: Vec::new(), body: route.2.as_bytes().to_vec() })
        }

        fn download(
            &self,
            _url: &str,
            _headers: &[(String, String)],
            _sink: &mut dyn std::io::Write,
        ) -> CoreResult<u16> {
            Err(CoreError::External("not used by the store tests".into()))
        }
    }
}
