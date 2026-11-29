//! Store accounts (Epic Games, GOG): connect, disconnect and list their cards for Settings.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use l8_core::stores::epic_device::{self, DevicePoll, EpicDeviceSignIn};
use l8_core::stores::{StoreAccountInfo, StoreId, epic, gog};
use l8_core::{CoreError, CoreResult};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::error::{CommandError, CommandErrorCode, CommandResult};
use crate::events;
use crate::state::AppState;
use crate::store_login;

/// Runs blocking store work (network, Credential Manager, database) off the async runtime.
async fn blocking<T, F>(app: &AppHandle, work: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> CoreResult<T> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>()))
        .await
        .map_err(|error| CommandError::new(CommandErrorCode::Internal, error.to_string()))?
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn get_store_accounts(app: AppHandle) -> CommandResult<Vec<StoreAccountInfo>> {
    blocking(&app, |state| state.store_accounts().list()).await
}

/// Opens the store's sign-in page in a L8Play window (email and password only: other sign-in methods
/// open popups that window cannot show), then reads the account's library. `None` when the user closed
/// the window without signing in.
#[tauri::command]
pub async fn connect_store_account(app: AppHandle, store: StoreId) -> CommandResult<Option<StoreAccountInfo>> {
    let Some(code) = store_login::sign_in(&app, store).await? else { return Ok(None) };
    let info = blocking(&app, move |state| {
        let accounts = state.store_accounts();
        accounts.connect_with_code(store, &code)?;
        accounts.info(store)
    })
    .await?;
    events::library_changed(&app);
    Ok(Some(info))
}

/// Opens the store's sign-in page in the user's own browser, where every sign-in method works (Google,
/// Steam, Apple, consoles…). The address is fixed here, never supplied by the WebView.
#[tauri::command]
pub async fn open_store_sign_in_page(app: AppHandle, store: StoreId) -> CommandResult<()> {
    let url = match store {
        StoreId::Epic => epic::login_url(),
        StoreId::Gog => gog::login_url(),
    };
    open_url(&app, &url)
}

/// Finishes a browser sign-in with what the user pasted (Epic: the code or the JSON page; GOG: the
/// address of the page GOG ended on), then reads the account's library.
#[tauri::command]
pub async fn connect_store_with_code(
    app: AppHandle,
    store: StoreId,
    pasted: String,
) -> CommandResult<StoreAccountInfo> {
    let info = blocking(&app, move |state| {
        let accounts = state.store_accounts();
        accounts.connect_with_pasted(store, &pasted)?;
        accounts.info(store)
    })
    .await?;
    events::library_changed(&app);
    Ok(info)
}

/// Reads GOG through the local GOG Galaxy database instead of an account.
#[tauri::command]
pub async fn connect_gog_galaxy(app: AppHandle) -> CommandResult<StoreAccountInfo> {
    let info = blocking(&app, |state| {
        let accounts = state.store_accounts();
        accounts.connect_galaxy()?;
        accounts.info(StoreId::Gog)
    })
    .await?;
    events::library_changed(&app);
    Ok(info)
}

/// Forgets the account (and its saved sign-in). The games it listed stay in the library.
#[tauri::command]
pub async fn disconnect_store_account(app: AppHandle, store: StoreId) -> CommandResult<StoreAccountInfo> {
    blocking(&app, move |state| {
        let accounts = state.store_accounts();
        accounts.disconnect(store)?;
        accounts.info(store)
    })
    .await
}

/// How often the waiting loop checks whether the dialog was closed.
const CANCEL_CHECK: Duration = Duration::from_millis(250);

/// Starts the Epic sign-in that needs no copying: opens `epicgames.com/activate` with the code filled in.
/// The user signs in there any way they like and confirms; [`finish_epic_sign_in`] waits for it.
#[tauri::command]
pub async fn start_epic_sign_in(app: AppHandle) -> CommandResult<EpicDeviceSignIn> {
    let session = blocking(&app, |state| {
        let session = epic_device::start(state.store_transport())?;
        *state.epic_device.lock().map_err(|_| CoreError::LockPoisoned("epic device sign-in"))? =
            Some((session.clone(), Instant::now()));
        state.epic_device_cancelled.store(false, Ordering::SeqCst);
        Ok(session.public)
    })
    .await?;
    open_url(&app, &session.verification_url)?;
    Ok(session)
}

/// Opens Epic's confirmation page again (the user closed the browser tab).
#[tauri::command]
pub async fn open_epic_sign_in_page(app: AppHandle) -> CommandResult<()> {
    let url = {
        let state = app.state::<AppState>();
        let pending = state.epic_device.lock().map_err(|_| CoreError::LockPoisoned("epic device sign-in"))?;
        pending.as_ref().map(|(session, _)| session.public.verification_url.clone())
    };
    let url = url.ok_or_else(|| CoreError::NotFound("no Epic sign-in in progress; start again".into()))?;
    open_url(&app, &url)
}

/// Waits until the user confirms on Epic's page, then connects the account and reads its library.
/// `None` when the dialog was closed first.
#[tauri::command]
pub async fn finish_epic_sign_in(app: AppHandle) -> CommandResult<Option<StoreAccountInfo>> {
    let info = blocking(&app, |state| {
        let pending = state.epic_device.lock().map_err(|_| CoreError::LockPoisoned("epic device sign-in"))?.clone();
        let (session, started) = pending.ok_or_else(|| CoreError::NotFound("no Epic sign-in in progress".into()))?;
        let result = wait_for_confirmation(state, &session.device_code, session.interval, started + session.expires_in);
        // Whatever happened, this code is spent.
        if let Ok(mut pending) = state.epic_device.lock() {
            *pending = None;
        }
        match result? {
            Some(tokens) => {
                let accounts = state.store_accounts();
                accounts.connect_with_tokens(StoreId::Epic, tokens)?;
                Ok(Some(accounts.info(StoreId::Epic)?))
            }
            None => Ok(None),
        }
    })
    .await?;
    if info.is_some() {
        events::library_changed(&app);
    }
    Ok(info)
}

/// Stops the waiting loop (the user closed the dialog).
#[tauri::command]
pub async fn cancel_epic_sign_in(app: AppHandle) -> CommandResult<()> {
    app.state::<AppState>().epic_device_cancelled.store(true, Ordering::SeqCst);
    Ok(())
}

/// Polls Epic at its pace until the user confirms, the code expires or the dialog is closed.
fn wait_for_confirmation(
    state: &AppState,
    device_code: &str,
    interval: Duration,
    deadline: Instant,
) -> CoreResult<Option<l8_core::stores::StoreTokens>> {
    loop {
        let next = Instant::now() + interval;
        while Instant::now() < next {
            if state.epic_device_cancelled.load(Ordering::SeqCst) {
                return Ok(None);
            }
            std::thread::sleep(CANCEL_CHECK);
        }
        if Instant::now() > deadline {
            return Err(CoreError::Auth("the Epic Games code expired; start again".into()));
        }
        match epic_device::poll(state.store_transport(), device_code)? {
            DevicePoll::Pending => {}
            DevicePoll::Done(tokens) => return Ok(Some(tokens)),
        }
    }
}

/// Opens a store page in the user's browser.
fn open_url(app: &AppHandle, url: &str) -> CommandResult<()> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| CommandError::new(CommandErrorCode::Io, format!("the browser could not be opened: {error}")))
}
