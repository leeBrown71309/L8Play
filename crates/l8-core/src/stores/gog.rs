//! GOG account: sign-in, token refresh and the owned library.
//!
//! GOG documents no sign-in for third-party launchers. This follows the flow GOG Galaxy itself uses
//! (and the open-source Heroic and Playnite after it): the user signs in on GOG's own page as the
//! Galaxy client, GOG redirects to a fixed page with a code in its address, and the code is traded
//! for tokens. Unofficial: every failure is reported, never fatal.

use std::collections::HashSet;

use serde_json::Value;

use crate::artwork::http::percent_encode;
use crate::cloud::transport::Transport;
use crate::error::{CoreError, CoreResult};
use crate::stores::api::{StoreTokens, clean_title, get_json, required_str};
use crate::stores::model::OwnedTitle;

const SERVICE: &str = "GOG";

/// GOG Galaxy's public OAuth client. Not a secret of this project: it ships inside every copy of GOG
/// Galaxy and is published in Heroic's and Playnite's sources. It identifies the client, not the user.
const GALAXY_CLIENT_ID: &str = "46899977096215655";
const GALAXY_CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";

/// Where GOG sends the browser after sign-in, with `code=` in the query string.
pub const REDIRECT_URI: &str = "https://embed.gog.com/on_login_success?origin=client";

const TOKEN_URL: &str = "https://auth.gog.com/token";
const OWNED_URL: &str = "https://embed.gog.com/user/data/games";
const USER_URL: &str = "https://embed.gog.com/userData.json";
const PRODUCTS_URL: &str = "https://api.gog.com/products";

/// Product ids per `products` request (GOG's limit).
const PRODUCTS_PER_REQUEST: usize = 50;
/// Owned ids accepted at most: far more than any real library.
const MAX_OWNED: usize = 20_000;

/// GOG's sign-in page for the Galaxy client.
pub fn login_url() -> String {
    format!(
        "https://auth.gog.com/auth?client_id={GALAXY_CLIENT_ID}&redirect_uri={}&response_type=code&layout=galaxy",
        percent_encode(REDIRECT_URI)
    )
}

/// The code from the address GOG redirected to, or `None` for any other address.
pub fn code_from_redirect(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://embed.gog.com/on_login_success?")?;
    rest.split('&').find_map(|pair| pair.strip_prefix("code=")).filter(|code| is_code(code)).map(str::to_owned)
}

/// The code from what the user pasted after signing in in their own browser: the address GOG ended on
/// (it holds `code=`), or the code itself.
pub fn code_from_pasted(text: &str) -> Option<String> {
    let text = text.trim();
    code_from_redirect(text).or_else(|| is_code(text).then(|| text.to_owned()))
}

/// GOG codes are URL-safe tokens; anything else is refused before it reaches a request.
fn is_code(value: &str) -> bool {
    (16..=512).contains(&value.len())
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn grant(transport: &dyn Transport, query: &str) -> CoreResult<StoreTokens> {
    let url = format!("{TOKEN_URL}?client_id={GALAXY_CLIENT_ID}&client_secret={GALAXY_CLIENT_SECRET}&{query}");
    let json = get_json(transport, SERVICE, &url, None).map_err(|error| match error {
        // The token endpoint answers 400 / 401 for a used, expired or revoked code or token.
        CoreError::External(message) if message.contains("HTTP 400") => {
            CoreError::Auth("GOG refused the sign-in (HTTP 400)".into())
        }
        other => other,
    })?;
    let tokens = StoreTokens {
        access_token: required_str(SERVICE, &json, "access_token")?,
        refresh_token: required_str(SERVICE, &json, "refresh_token")?,
        account_name: None,
    };
    tokens.register();
    Ok(tokens)
}

/// Trades the code from the redirect for tokens, then reads the account's name (best effort).
pub fn exchange_code(transport: &dyn Transport, code: &str) -> CoreResult<StoreTokens> {
    if !is_code(code) {
        return Err(CoreError::Validation("this is not a GOG authorization code".into()));
    }
    let mut tokens = grant(
        transport,
        &format!("grant_type=authorization_code&code={code}&redirect_uri={}", percent_encode(REDIRECT_URI)),
    )?;
    tokens.account_name = match get_json(transport, SERVICE, USER_URL, Some(&tokens.access_token)) {
        Ok(user) => user.get("username").and_then(Value::as_str).and_then(clean_title),
        Err(error) => {
            tracing::info!(%error, "the GOG account name could not be read");
            None
        }
    };
    Ok(tokens)
}

pub fn refresh(transport: &dyn Transport, refresh_token: &str) -> CoreResult<StoreTokens> {
    grant(transport, &format!("grant_type=refresh_token&refresh_token={}", percent_encode(refresh_token)))
}

/// Reads the owned product ids, then their titles. Add-ons and bundles are left out: only games.
pub fn fetch_owned(transport: &dyn Transport, access_token: &str) -> CoreResult<Vec<OwnedTitle>> {
    let owned = get_json(transport, SERVICE, OWNED_URL, Some(access_token))?;
    let ids: Vec<u64> = owned
        .get("owned")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::External("GOG sent no owned games".into()))?
        .iter()
        .filter_map(Value::as_u64)
        .take(MAX_OWNED)
        .collect();
    let mut games = Vec::new();
    let mut seen = HashSet::new();
    for chunk in ids.chunks(PRODUCTS_PER_REQUEST) {
        let list = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let products = get_json(transport, SERVICE, &format!("{PRODUCTS_URL}?ids={list}"), None)?;
        for game in parse_products(&products) {
            if seen.insert(game.platform_game_id.clone()) {
                games.push(game);
            }
        }
    }
    Ok(games)
}

/// Games of a `products` answer (an array of products; ids GOG no longer lists are simply missing).
fn parse_products(json: &Value) -> Vec<OwnedTitle> {
    json.as_array()
        .map(|products| {
            products
                .iter()
                .filter(|product| {
                    // Older answers have no `game_type`: keep them; otherwise only games.
                    product.get("game_type").and_then(Value::as_str).is_none_or(|kind| kind == "game")
                })
                .filter_map(|product| {
                    let id = product.get("id").and_then(Value::as_u64)?;
                    let title = product.get("title").and_then(Value::as_str).and_then(clean_title)?;
                    Some(OwnedTitle { platform_game_id: id.to_string(), title })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::api::fake::FakeTransport;

    const CODE: &str = "abcDEF123_-abcDEF123_-abcDEF";

    #[test]
    fn the_login_page_redirects_to_the_galaxy_success_page() {
        let url = login_url();
        assert!(url.starts_with("https://auth.gog.com/auth?client_id=46899977096215655&redirect_uri=https%3A%2F%2F"));
        assert!(url.ends_with("&response_type=code&layout=galaxy"));
    }

    #[test]
    fn the_code_is_read_only_from_the_success_page() {
        let redirect = format!("https://embed.gog.com/on_login_success?origin=client&code={CODE}");
        assert_eq!(code_from_redirect(&redirect).as_deref(), Some(CODE));
        assert_eq!(
            code_from_redirect(&format!("https://evil.example/on_login_success?origin=client&code={CODE}")),
            None
        );
        assert_eq!(code_from_redirect("https://embed.gog.com/on_login_success?origin=client&code=a b"), None);
        assert_eq!(code_from_redirect("https://embed.gog.com/on_login_success?origin=client"), None);
    }

    #[test]
    fn a_pasted_address_or_code_is_accepted() {
        let address = format!(
            "  https://embed.gog.com/on_login_success?origin=client&code={CODE}
"
        );
        assert_eq!(code_from_pasted(&address).as_deref(), Some(CODE));
        assert_eq!(code_from_pasted(CODE).as_deref(), Some(CODE));
        assert_eq!(code_from_pasted("not a code"), None);
        assert_eq!(code_from_pasted("https://evil.example/?code=abcDEF123_-abcDEF123_-abcDEF"), None);
    }

    #[test]
    fn a_code_becomes_tokens_and_an_account_name() -> CoreResult<()> {
        let transport = FakeTransport::default()
            .route(
                TOKEN_URL,
                200,
                r#"{"access_token":"gog-access-1","refresh_token":"gog-refresh-1","expires_in":3600}"#,
            )
            .route(USER_URL, 200, r#"{"username":"galaxy_player"}"#);
        let tokens = exchange_code(&transport, CODE)?;
        assert_eq!(tokens.refresh_token, "gog-refresh-1");
        assert_eq!(tokens.account_name.as_deref(), Some("galaxy_player"));

        let refused = FakeTransport::default().route(TOKEN_URL, 400, r#"{"error":"invalid_grant"}"#);
        assert!(matches!(refresh(&refused, "old-token"), Err(CoreError::Auth(_))));
        Ok(())
    }

    #[test]
    fn owned_games_keep_games_only() -> CoreResult<()> {
        let transport =
            FakeTransport::default().route(OWNED_URL, 200, r#"{"owned":[1207658924,1207664643,1,1207658924]}"#).route(
                PRODUCTS_URL,
                200,
                r#"[{"id":1207658924,"title":"The Witcher","game_type":"game"},
                    {"id":1207664643,"title":"The Witcher: Bonus","game_type":"dlc"},
                    {"id":1,"title":"   "}]"#,
            );
        let owned = fetch_owned(&transport, "token")?;
        assert_eq!(owned, vec![OwnedTitle { platform_game_id: "1207658924".into(), title: "The Witcher".into() }]);
        Ok(())
    }
}
