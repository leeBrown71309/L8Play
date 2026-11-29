//! Store sign-in windows: the store's own sign-in page in a separate, private window.
//!
//! The user types their password on the store's page; L8Play never sees it. The window only watches
//! where it navigates: when the store hands over its authorization code, the window catches it and
//! closes. The window loads remote pages, so it gets no capability: it cannot call any L8Play command.
//! It is private (incognito): nothing from the store stays in the app's browser data.

use std::sync::mpsc;
use std::time::Duration;

use l8_core::CoreError;
use l8_core::stores::{StoreId, epic, gog};
use tauri::webview::WebviewWindowBuilder;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WindowEvent};

use crate::error::{CommandError, CommandErrorCode, CommandResult};

/// How long a sign-in window may stay open before it counts as abandoned.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Address the Epic script navigates to with the code. The `.invalid` domain can never resolve, and the
/// navigation is stopped before it leaves the window anyway.
const EPIC_HANDOFF: &str = "https://l8play.invalid/epic-login";

/// Epic shows the code as JSON on its redirect page. This script, run only on that page, reads it and
/// hands it to [`EPIC_HANDOFF`]. It never reads anything on any other page (the sign-in form included).
const EPIC_SCRIPT: &str = r#"
(function () {
  if (location.origin !== "https://www.epicgames.com" || location.pathname !== "/id/api/redirect") return;
  document.addEventListener("DOMContentLoaded", function () {
    var text = document.body ? document.body.innerText : "";
    var match = /"authorizationCode"\s*:\s*"([0-9a-fA-F]{32})"/.exec(text);
    if (match) location.replace("https://l8play.invalid/epic-login?code=" + match[1]);
  });
})();
"#;

fn window_label(store: StoreId) -> String {
    format!("store-login-{}", store.as_db())
}

fn window_title(store: StoreId) -> &'static str {
    match store {
        StoreId::Epic => "Epic Games — L8Play",
        StoreId::Gog => "GOG — L8Play",
    }
}

fn login_url(store: StoreId) -> String {
    match store {
        StoreId::Epic => epic::login_url(),
        StoreId::Gog => gog::login_url(),
    }
}

/// The authorization code, when `url` is the address the store (or the Epic script) hands it over on.
fn captured_code(store: StoreId, url: &Url) -> Option<String> {
    match store {
        StoreId::Gog => gog::code_from_redirect(url.as_str()),
        StoreId::Epic => {
            let rest = url.as_str().strip_prefix(EPIC_HANDOFF)?.strip_prefix("?code=")?;
            epic::is_code(rest).then(|| rest.to_owned())
        }
    }
}

fn window_error(error: &tauri::Error) -> CommandError {
    CommandError::new(CommandErrorCode::Internal, format!("the sign-in window could not be opened: {error}"))
}

/// Opens the store's sign-in window and waits for its code. `None` when the user closed the window (or
/// left it open too long) without finishing.
pub async fn sign_in(app: &AppHandle, store: StoreId) -> CommandResult<Option<String>> {
    let label = window_label(store);
    if let Some(existing) = app.get_webview_window(&label) {
        // Best effort: the error below already tells the user where to look.
        let _ = existing.set_focus();
        return Err(CoreError::Busy("a sign-in window is already open".into()).into());
    }
    let url: Url = login_url(store)
        .parse()
        .map_err(|error| CommandError::new(CommandErrorCode::Internal, format!("invalid sign-in address: {error}")))?;

    let (sender, receiver) = mpsc::channel::<Option<String>>();
    let on_code = sender.clone();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(window_title(store))
        .inner_size(520.0, 760.0)
        .center()
        .incognito(true)
        .on_navigation(move |destination| match captured_code(store, destination) {
            Some(code) => {
                // The receiver may be gone (timeout): nothing left to tell.
                let _ = on_code.send(Some(code));
                false
            }
            None => destination.scheme() == "https",
        });
    if store == StoreId::Epic {
        builder = builder.initialization_script(EPIC_SCRIPT);
    }
    let window = builder.build().map_err(|error| window_error(&error))?;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let _ = sender.send(None);
        }
    });

    let code = tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(SIGN_IN_TIMEOUT).ok().flatten())
        .await
        .map_err(|error| CommandError::new(CommandErrorCode::Internal, error.to_string()))?;
    if let Some(window) = app.get_webview_window(&label)
        && let Err(error) = window.destroy()
    {
        tracing::warn!(%error, "the sign-in window could not be closed");
    }
    if code.is_none() {
        tracing::info!(store = store.as_db(), "store sign-in cancelled");
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_caught_only_on_the_handoff_addresses() -> Result<(), Box<dyn std::error::Error>> {
        let epic_code = "0123456789abcdef0123456789abcdef";
        let epic = |text: &str| -> Result<Option<String>, Box<dyn std::error::Error>> {
            Ok(captured_code(StoreId::Epic, &text.parse()?))
        };
        assert_eq!(epic(&format!("{EPIC_HANDOFF}?code={epic_code}"))?.as_deref(), Some(epic_code));
        assert_eq!(epic("https://l8play.invalid/epic-login?code=nope")?, None);
        assert_eq!(epic("https://www.epicgames.com/id/login")?, None);

        let gog = "https://embed.gog.com/on_login_success?origin=client&code=abcDEF123_-abcDEF123_-abcDEF";
        assert_eq!(captured_code(StoreId::Gog, &gog.parse()?).as_deref(), Some("abcDEF123_-abcDEF123_-abcDEF"));
        assert_eq!(captured_code(StoreId::Gog, &format!("{EPIC_HANDOFF}?code=x").parse()?), None);
        Ok(())
    }
}
