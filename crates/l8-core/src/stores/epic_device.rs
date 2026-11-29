//! Epic Games sign-in without copying anything: the device authorization flow.
//!
//! L8Play asks Epic for a short user code, opens `epicgames.com/activate` with that code already filled
//! in, and the user signs in there in their own browser, any way they like (Google, Steam, consoles…),
//! then confirms. Meanwhile L8Play asks Epic every few seconds whether the sign-in is done. Epic offers
//! this flow to its console client only, so the console session is then traded for launcher tokens
//! (exchange code), which the rest of L8Play uses. Unofficial, like the rest of the Epic route.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::cloud::transport::{Method, Request, Transport};
use crate::error::{CoreError, CoreResult};
use crate::redact::register_secret;
use crate::stores::api::{StoreTokens, base64_standard, post_token_form, required_str, send_token_form, status_error};
use crate::stores::epic::{TOKEN_URL, exchange_for_launcher_tokens};

const SERVICE: &str = "Epic Games";

/// Epic's public console (Nintendo Switch) client, the one Epic lets use the device flow. Not a secret of
/// this project: it ships with the console app and is published by the community that documents Epic's
/// account service. It identifies the client, not the user.
const DEVICE_CLIENT_ID: &str = "98f7e42c2e3a4f86a74eb43fbb41ed39";
const DEVICE_CLIENT_SECRET: &str = "0a2449a2-001a-451e-afec-3e812901c4d7";

const DEVICE_AUTHORIZATION_URL: &str =
    "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/deviceAuthorization";
const EXCHANGE_URL: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/exchange";

/// Epic's error codes while the user has not finished (or asks to slow down).
const PENDING_CODES: [&str; 2] =
    ["errors.com.epicgames.account.oauth.authorization_pending", "errors.com.epicgames.common.slow_down"];

/// Bounds for Epic's suggested values, so a strange answer can neither hammer Epic nor wait forever.
const MIN_INTERVAL: Duration = Duration::from_secs(3);
const MAX_INTERVAL: Duration = Duration::from_secs(30);
const MAX_LIFETIME: Duration = Duration::from_secs(30 * 60);

/// What the user sees and opens. The device code stays in the backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EpicDeviceSignIn {
    /// Shown in the dialog, so the user can check it matches the one on Epic's page.
    pub user_code: String,
    /// `https://www.epicgames.com/activate?userCode=…`
    pub verification_url: String,
}

/// A started device sign-in.
#[derive(Debug, Clone)]
pub struct DeviceSession {
    pub public: EpicDeviceSignIn,
    pub device_code: String,
    pub interval: Duration,
    pub expires_in: Duration,
}

/// One poll's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicePoll {
    /// The user has not confirmed yet.
    Pending,
    Done(StoreTokens),
}

fn device_credentials() -> String {
    base64_standard(format!("{DEVICE_CLIENT_ID}:{DEVICE_CLIENT_SECRET}").as_bytes())
}

/// Asks Epic for a user code and the page where the user confirms it.
pub fn start(transport: &dyn Transport) -> CoreResult<DeviceSession> {
    // The device request needs a token of the client itself (no user yet).
    let client =
        post_token_form(transport, SERVICE, TOKEN_URL, "grant_type=client_credentials", Some(&device_credentials()))?;
    let client_token = required_str(SERVICE, &client, "access_token")?;
    register_secret(&client_token);

    let response = transport.send(
        &Request::new(Method::Post, DEVICE_AUTHORIZATION_URL)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json")
            .header("Authorization", format!("bearer {client_token}"))
            .body(b"prompt=login".to_vec()),
    )?;
    if !response.is_success() {
        return Err(status_error(SERVICE, response.status, false));
    }
    let json: Value = serde_json::from_slice(&response.body)
        .map_err(|_| CoreError::External(format!("{SERVICE} sent an unexpected answer")))?;
    parse_session(&json)
}

fn parse_session(json: &Value) -> CoreResult<DeviceSession> {
    let device_code = required_str(SERVICE, json, "device_code")?;
    register_secret(&device_code);
    let user_code = required_str(SERVICE, json, "user_code")?;
    let verification_url = required_str(SERVICE, json, "verification_uri_complete")?;
    // Only Epic's own activation page may be opened in the user's browser.
    if !verification_url.starts_with("https://www.epicgames.com/activate?")
        || !user_code.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(CoreError::External(format!("{SERVICE} sent an unexpected sign-in page")));
    }
    let seconds =
        |field: &str, default: u64| Duration::from_secs(json.get(field).and_then(Value::as_u64).unwrap_or(default));
    Ok(DeviceSession {
        public: EpicDeviceSignIn { user_code, verification_url },
        device_code,
        interval: seconds("interval", 10).clamp(MIN_INTERVAL, MAX_INTERVAL),
        expires_in: seconds("expires_in", 600).min(MAX_LIFETIME),
    })
}

/// Asks Epic once whether the user confirmed. On success the console session becomes launcher tokens.
pub fn poll(transport: &dyn Transport, device_code: &str) -> CoreResult<DevicePoll> {
    let form = format!("grant_type=device_code&device_code={device_code}");
    let (status, json) = send_token_form(transport, TOKEN_URL, &form, Some(&device_credentials()))?;
    if !(200..300).contains(&status) {
        let code = json.as_ref().and_then(|json| json.get("errorCode")).and_then(Value::as_str).unwrap_or_default();
        if PENDING_CODES.contains(&code) {
            return Ok(DevicePoll::Pending);
        }
        // Expired, refused or already used: the user has to start again.
        return Err(CoreError::Auth(format!("{SERVICE} ended the sign-in (HTTP {status}); start again")));
    }
    let json = json.ok_or_else(|| CoreError::External(format!("{SERVICE} sent an unexpected answer")))?;
    let console_token = required_str(SERVICE, &json, "access_token")?;
    register_secret(&console_token);

    let response = transport.send(
        &Request::new(Method::Get, EXCHANGE_URL)
            .header("Accept", "application/json")
            .header("Authorization", format!("bearer {console_token}")),
    )?;
    if !response.is_success() {
        return Err(status_error(SERVICE, response.status, false));
    }
    let exchange: Value = serde_json::from_slice(&response.body)
        .map_err(|_| CoreError::External(format!("{SERVICE} sent an unexpected answer")))?;
    let exchange_code = required_str(SERVICE, &exchange, "code")?;
    register_secret(&exchange_code);
    Ok(DevicePoll::Done(exchange_for_launcher_tokens(transport, &exchange_code)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::api::fake::FakeTransport;

    const DEVICE: &str = r#"{"user_code":"SGGCXTRM","device_code":"dev-code-123456","verification_uri":"https://www.epicgames.com/activate",
        "verification_uri_complete":"https://www.epicgames.com/activate?userCode=SGGCXTRM","expires_in":600,"interval":10}"#;

    #[test]
    fn a_session_shows_the_code_and_epic_activation_page_only() -> CoreResult<()> {
        let transport = FakeTransport::default().route(TOKEN_URL, 200, r#"{"access_token":"client-token-1"}"#).route(
            DEVICE_AUTHORIZATION_URL,
            200,
            DEVICE,
        );
        let session = start(&transport)?;
        assert_eq!(session.public.user_code, "SGGCXTRM");
        assert_eq!(session.public.verification_url, "https://www.epicgames.com/activate?userCode=SGGCXTRM");
        assert_eq!((session.interval, session.expires_in), (Duration::from_secs(10), Duration::from_secs(600)));

        let elsewhere = DEVICE.replace("https://www.epicgames.com/activate?", "https://evil.example/activate?");
        assert!(
            parse_session(&serde_json::from_str(&elsewhere).map_err(|_| CoreError::NotFound("json".into()))?).is_err()
        );
        Ok(())
    }

    #[test]
    fn polling_waits_then_trades_the_console_session_for_launcher_tokens() -> CoreResult<()> {
        let pending = FakeTransport::default().route(
            TOKEN_URL,
            400,
            r#"{"errorCode":"errors.com.epicgames.account.oauth.authorization_pending","numericErrorCode":18115}"#,
        );
        assert_eq!(poll(&pending, "dev-code-123456")?, DevicePoll::Pending);

        let expired = FakeTransport::default().route(
            TOKEN_URL,
            400,
            r#"{"errorCode":"errors.com.epicgames.account.oauth.expired_device_code"}"#,
        );
        assert!(matches!(poll(&expired, "dev-code-123456"), Err(CoreError::Auth(_))));

        // The same token URL answers the console grant and the launcher grant: both carry what each step reads.
        let done = FakeTransport::default()
            .route(
                TOKEN_URL,
                200,
                r#"{"access_token":"launcher-access","refresh_token":"launcher-refresh","displayName":"Player"}"#,
            )
            .route(EXCHANGE_URL, 200, r#"{"code":"exchange-code-1","expiresInSeconds":300}"#);
        let DevicePoll::Done(tokens) = poll(&done, "dev-code-123456")? else {
            return Err(CoreError::NotFound("tokens".into()));
        };
        assert_eq!(tokens.refresh_token, "launcher-refresh");
        assert_eq!(tokens.account_name.as_deref(), Some("Player"));
        let urls = done.urls();
        assert!(urls.iter().any(|url| url == EXCHANGE_URL));
        Ok(())
    }
}
