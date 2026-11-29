//! Epic Games account: sign-in, token refresh and the owned library.
//!
//! Epic publishes no API for third-party launchers. This follows the flow the open-source launchers
//! Legendary and Heroic use: the user signs in on Epic's own page as the Epic Games Launcher client,
//! Epic shows an authorization code, and that code is traded for launcher tokens. It is unofficial and
//! may stop working if Epic changes it; every failure is reported, never fatal.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::artwork::http::percent_encode;
use crate::cloud::transport::Transport;
use crate::error::{CoreError, CoreResult};
use crate::stores::api::{StoreTokens, base64_standard, clean_title, get_json, post_token_form, required_str};
use crate::stores::model::OwnedTitle;

const SERVICE: &str = "Epic Games";

/// The Epic Games Launcher's public OAuth client. Not a secret of this project: it ships inside every
/// copy of the launcher and is published in Legendary's source. It identifies the client, not the user.
const LAUNCHER_CLIENT_ID: &str = "34a02cf8f4414e29b15921876da36f9a";
const LAUNCHER_CLIENT_SECRET: &str = "daafbccc737745039dffe53d94fc76cf";

pub(crate) const TOKEN_URL: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token";
const LIBRARY_URL: &str = "https://library-service.live.use1a.on.epicgames.com/library/api/public/items";
const CATALOG_URL: &str = "https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace";

/// Page Epic redirects to after sign-in; its body is JSON holding the authorization code.
pub const REDIRECT_PAGE: &str = "https://www.epicgames.com/id/api/redirect";

/// Library pages read at most (100 records each): far more than any real library.
const MAX_PAGES: usize = 100;
/// Catalog look-ups per sync. A new library may need many; later syncs only ask for unknown games.
const MAX_CATALOG_LOOKUPS: usize = 2_000;

/// Epic's sign-in page, set to come back to [`REDIRECT_PAGE`] with a code for the launcher client.
pub fn login_url() -> String {
    let redirect = format!("{REDIRECT_PAGE}?clientId={LAUNCHER_CLIENT_ID}&responseType=code");
    format!("https://www.epicgames.com/id/login?redirectUrl={}", percent_encode(&redirect))
}

/// The authorization code from the JSON body of [`REDIRECT_PAGE`].
pub fn code_from_redirect_body(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body.trim()).ok()?;
    json.get("authorizationCode").and_then(Value::as_str).filter(|code| is_code(code)).map(str::to_owned)
}

/// The code from what the user pasted after signing in in their own browser: the code itself, the whole
/// JSON page Epic showed, or any part of it that still holds `authorizationCode` and its value.
pub fn code_from_pasted(text: &str) -> Option<String> {
    let text = text.trim().trim_matches('"');
    if is_code(text) {
        return Some(text.to_owned());
    }
    if let Some(code) = code_from_redirect_body(text) {
        return Some(code);
    }
    let rest = text.split("authorizationCode").nth(1)?;
    let value = rest.trim_start_matches(|c: char| c == '"' || c == ':' || c.is_whitespace());
    let code: String = value.chars().take_while(char::is_ascii_hexdigit).collect();
    is_code(&code).then_some(code)
}

/// Epic codes are 32 hexadecimal characters; anything else is refused before it reaches a request.
pub fn is_code(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn basic_credentials() -> String {
    base64_standard(format!("{LAUNCHER_CLIENT_ID}:{LAUNCHER_CLIENT_SECRET}").as_bytes())
}

fn grant(transport: &dyn Transport, form: &str) -> CoreResult<StoreTokens> {
    let json = post_token_form(transport, SERVICE, TOKEN_URL, form, Some(&basic_credentials()))?;
    let tokens = StoreTokens {
        access_token: required_str(SERVICE, &json, "access_token")?,
        refresh_token: required_str(SERVICE, &json, "refresh_token")?,
        account_name: json.get("displayName").and_then(Value::as_str).and_then(clean_title),
    };
    tokens.register();
    Ok(tokens)
}

/// Trades the code shown after sign-in for tokens.
pub fn exchange_code(transport: &dyn Transport, code: &str) -> CoreResult<StoreTokens> {
    if !is_code(code) {
        return Err(CoreError::Validation("this is not an Epic Games authorization code".into()));
    }
    grant(transport, &format!("grant_type=authorization_code&code={code}&token_type=eg1"))
}

/// Trades an exchange code (from another Epic client's session) for launcher tokens.
pub(crate) fn exchange_for_launcher_tokens(transport: &dyn Transport, exchange_code: &str) -> CoreResult<StoreTokens> {
    grant(
        transport,
        &format!("grant_type=exchange_code&exchange_code={}&token_type=eg1", percent_encode(exchange_code)),
    )
}

pub fn refresh(transport: &dyn Transport, refresh_token: &str) -> CoreResult<StoreTokens> {
    grant(
        transport,
        &format!("grant_type=refresh_token&refresh_token={}&token_type=eg1", percent_encode(refresh_token)),
    )
}

/// One entitlement of the library service.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LibraryRecord {
    namespace: String,
    catalog_item_id: String,
    app_name: String,
}

/// Parses one library page: its usable records and the cursor of the next page.
fn parse_library_page(json: &Value) -> (Vec<LibraryRecord>, Option<String>) {
    let records = json
        .get("records")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let text = |field: &str| row.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
                    let record_type = text("recordType");
                    let record = LibraryRecord {
                        namespace: text("namespace"),
                        catalog_item_id: text("catalogItemId"),
                        app_name: text("appName"),
                    };
                    // `ue` holds Unreal Engine assets, not games; only applications can be launched.
                    let usable = record.namespace != "ue"
                        && (record_type.is_empty() || record_type == "APPLICATION")
                        && !record.app_name.is_empty()
                        && !record.catalog_item_id.is_empty()
                        && is_path_safe(&record.namespace)
                        && is_path_safe(&record.catalog_item_id);
                    usable.then_some(record)
                })
                .collect()
        })
        .unwrap_or_default();
    let cursor = json
        .pointer("/responseMetadata/nextCursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_owned);
    (records, cursor)
}

/// Namespaces and catalog ids go into a URL path: only plain identifier characters are accepted.
fn is_path_safe(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Whether a catalog item is a game and its title. Add-ons point to their main game (`mainGameItem`).
fn parse_catalog_item(json: &Value, catalog_item_id: &str) -> Option<String> {
    let item = json.get(catalog_item_id)?;
    if item.get("mainGameItem").is_some_and(|main| !main.is_null()) {
        return None;
    }
    let categories: HashSet<&str> = item
        .get("categories")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|category| category.get("path").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    if categories.contains("addons") || categories.contains("digitalextras") {
        return None;
    }
    item.get("title").and_then(Value::as_str).and_then(clean_title)
}

/// Reads the owned games. `known` maps AppNames already in the library to their title, so only new
/// games cost a catalog look-up.
pub fn fetch_owned(
    transport: &dyn Transport,
    access_token: &str,
    known: &BTreeMap<String, String>,
) -> CoreResult<Vec<OwnedTitle>> {
    let mut records = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let url = match &cursor {
            Some(cursor) => format!("{LIBRARY_URL}?includeMetadata=true&cursor={}", percent_encode(cursor)),
            None => format!("{LIBRARY_URL}?includeMetadata=true"),
        };
        let page = get_json(transport, SERVICE, &url, Some(access_token))?;
        let (rows, next) = parse_library_page(&page);
        records.extend(rows);
        match next {
            Some(next) if Some(&next) != cursor.as_ref() => cursor = Some(next),
            _ => break,
        }
    }

    let mut owned = Vec::new();
    let mut seen = HashSet::new();
    let mut lookups = 0;
    for record in records {
        if !seen.insert(record.app_name.clone()) {
            continue;
        }
        if let Some(title) = known.get(&record.app_name) {
            owned.push(OwnedTitle { platform_game_id: record.app_name, title: title.clone() });
            continue;
        }
        if lookups >= MAX_CATALOG_LOOKUPS {
            tracing::warn!("Epic catalog look-up limit reached; the remaining games wait for the next sync");
            break;
        }
        lookups += 1;
        let url = format!(
            "{CATALOG_URL}/{}/bulk/items?id={}&includeDLCDetails=true&includeMainGameDetails=true&country=US&locale=en",
            record.namespace, record.catalog_item_id
        );
        match get_json(transport, SERVICE, &url, Some(access_token)) {
            Ok(item) => {
                if let Some(title) = parse_catalog_item(&item, &record.catalog_item_id) {
                    owned.push(OwnedTitle { platform_game_id: record.app_name, title });
                }
            }
            // A refused token stops the sync; one missing catalog entry only skips that game.
            Err(error @ CoreError::Auth(_)) => return Err(error),
            Err(error) => tracing::info!(%error, "an Epic catalog entry could not be read"),
        }
    }
    Ok(owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::api::fake::FakeTransport;

    const CODE: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_login_page_comes_back_to_the_redirect_with_the_launcher_client() {
        let url = login_url();
        assert!(url.starts_with("https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fwww.epicgames.com"));
        assert!(url.contains(LAUNCHER_CLIENT_ID));
        assert!(url.contains("responseType%3Dcode"));
    }

    #[test]
    fn the_code_is_read_from_the_redirect_page_and_validated() {
        let body = format!(r#"{{"redirectUrl":"https://localhost","authorizationCode":"{CODE}","sid":null}}"#);
        assert_eq!(code_from_redirect_body(&body).as_deref(), Some(CODE));
        assert_eq!(code_from_redirect_body(r#"{"authorizationCode":null}"#), None);
        assert_eq!(code_from_redirect_body(r#"{"authorizationCode":"abc&grant_type=x"}"#), None);
        assert_eq!(code_from_redirect_body("<html>"), None);
    }

    #[test]
    fn a_pasted_code_is_found_in_the_code_the_json_or_a_partial_copy() {
        assert_eq!(
            code_from_pasted(&format!(
                "  {CODE}
"
            ))
            .as_deref(),
            Some(CODE)
        );
        assert_eq!(code_from_pasted(&format!("\"{CODE}\"")).as_deref(), Some(CODE));
        let json = format!(r#"{{"redirectUrl":"https://localhost","authorizationCode":"{CODE}","sid":null}}"#);
        assert_eq!(code_from_pasted(&json).as_deref(), Some(CODE));
        let partial = format!(r#""authorizationCode": "{CODE}", "sid""#);
        assert_eq!(code_from_pasted(&partial).as_deref(), Some(CODE));
        assert_eq!(code_from_pasted("my password"), None);
        assert_eq!(code_from_pasted(r#"{"authorizationCode":null}"#), None);
    }

    #[test]
    fn basic_credentials_are_the_launcher_client() {
        assert_eq!(
            basic_credentials(),
            "MzRhMDJjZjhmNDQxNGUyOWIxNTkyMTg3NmRhMzZmOWE6ZGFhZmJjY2M3Mzc3NDUwMzlkZmZlNTNkOTRmYzc2Y2Y="
        );
    }

    #[test]
    fn a_code_is_traded_for_tokens() -> CoreResult<()> {
        let transport = FakeTransport::default().route(
            TOKEN_URL,
            200,
            r#"{"access_token":"epic-access-1","refresh_token":"epic-refresh-1","displayName":"Player One"}"#,
        );
        let tokens = exchange_code(&transport, CODE)?;
        assert_eq!(tokens.access_token, "epic-access-1");
        assert_eq!(tokens.account_name.as_deref(), Some("Player One"));
        assert!(matches!(exchange_code(&transport, "not-a-code"), Err(CoreError::Validation(_))));

        let refused = FakeTransport::default().route(TOKEN_URL, 400, r#"{"errorCode":"invalid_grant"}"#);
        assert!(matches!(refresh(&refused, "old"), Err(CoreError::Auth(_))));
        Ok(())
    }

    #[test]
    fn owned_games_skip_engine_assets_add_ons_and_known_titles() -> CoreResult<()> {
        let page_one = r#"{"responseMetadata":{"nextCursor":"next-1"},"records":[
            {"namespace":"fn","catalogItemId":"c1","appName":"Fortnite","recordType":"APPLICATION"},
            {"namespace":"ue","catalogItemId":"c2","appName":"UeAsset","recordType":"APPLICATION"},
            {"namespace":"hk","catalogItemId":"c3","appName":"HollowDlc","recordType":"APPLICATION"}]}"#;
        let page_two = r#"{"responseMetadata":{},"records":[
            {"namespace":"cn","catalogItemId":"c4","appName":"Control","recordType":"APPLICATION"},
            {"namespace":"x/y","catalogItemId":"c5","appName":"Bad","recordType":"APPLICATION"}]}"#;
        let transport = FakeTransport::default()
            .route(&format!("{LIBRARY_URL}?includeMetadata=true"), 200, page_one)
            .route(&format!("{LIBRARY_URL}?includeMetadata=true&cursor=next-1"), 200, page_two)
            .route(&format!("{CATALOG_URL}/fn/"), 200, r#"{"c1":{"title":"Fortnite","categories":[{"path":"games"}]}}"#)
            .route(&format!("{CATALOG_URL}/hk/"), 200, r#"{"c3":{"title":"Hollow DLC","mainGameItem":{"id":"m"}}}"#);
        let known = BTreeMap::from([("Control".to_owned(), "Control Ultimate".to_owned())]);

        let owned = fetch_owned(&transport, "token", &known)?;
        let titles: Vec<(&str, &str)> =
            owned.iter().map(|game| (game.platform_game_id.as_str(), game.title.as_str())).collect();
        assert_eq!(titles, vec![("Fortnite", "Fortnite"), ("Control", "Control Ultimate")]);
        assert!(!transport.urls().iter().any(|url| url.contains("/cn/")), "a known game needs no look-up");
        Ok(())
    }
}
