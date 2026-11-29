use std::path::PathBuf;

use l8_core::artwork::store::ArtworkStore;
use l8_core::emulation::EmulatorRepository;
use l8_core::launcher::{LaunchPlan, LaunchedProcess, plan_launch};
use l8_core::library::{
    FolderScanReport, GameDetail, GameRemoval, GameSummary, LibraryRepository, PlatformScan, ScanReport,
    scan_libraries, sync_owned_steam_library,
};
use l8_core::platforms::Platform;
use l8_core::platforms::epic::EpicProvider;
use l8_core::platforms::gog::GogProvider;
use l8_core::platforms::steam::SteamProvider;
use l8_core::platforms::steam_owned::{
    OwnedLibraryStatus, clear_steam_api_key, has_steam_api_key, locate_steam_id, save_steam_api_key, steam_api_key,
};
use l8_core::platforms::xbox::XboxProvider;
use l8_core::settings::SettingsRepository;
use l8_core::snapshots::SnapshotKind;
use l8_core::{CoreError, CoreResult};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::dto::{AddGamesReport, NewGameInput};
use crate::error::{CommandError, CommandErrorCode, CommandResult};
use crate::events;
use crate::saves_service;
use crate::state::AppState;

/// Reads the launchers' installed games (Steam, Epic, the Xbox app and GOG), then the emulators' game
/// folders. A game the user already added by hand is moved to its launcher's platform. Purely local.
fn run_local_scan(state: &AppState) -> CoreResult<ScanReport> {
    let _guard = state.scan_lock()?;
    let steam = SteamProvider;
    let epic = EpicProvider::from_environment();
    let xbox = XboxProvider::from_environment();
    let gog = GogProvider::from_environment();
    let mut report = scan_libraries(&state.db, &[&steam, &epic, &xbox, &gog])?;
    let emulators = EmulatorRepository::new(&state.db);
    if emulators.has_emulators()? {
        // Like a launcher: a failing emulator scan is reported, never fails the others.
        let platform = Platform::Emulated;
        match emulators.scan() {
            Ok(scan) => {
                report.added += scan.counts.added;
                report.updated += scan.counts.updated;
                report.uninstalled += scan.counts.uninstalled;
                report.warnings.extend(scan.warnings);
                report.platforms.push(PlatformScan { platform, found: Some(scan.found), error: None });
                report.total = u32::try_from(LibraryRepository::new(&state.db).list()?.len()).unwrap_or(u32::MAX);
            }
            Err(error) => {
                tracing::warn!(%error, "emulated games could not be scanned");
                report.platforms.push(PlatformScan { platform, found: None, error: Some(error.to_string()) });
            }
        }
    }
    Ok(report)
}

/// The full scan (startup and the "Scan libraries" button): the local scan, then, when the setting is
/// on, the Steam games the account owns but has not installed, then the games of the connected store
/// accounts. Those steps never fail the scan and never remove anything.
pub fn run_scan(state: &AppState) -> CoreResult<ScanReport> {
    let mut report = run_local_scan(state)?;
    let enabled = SettingsRepository::new(&state.db).load().map(|settings| settings.show_owned_not_installed)?;
    let steam_id = if enabled { locate_steam_id() } else { None };
    let api_key = if enabled {
        steam_api_key(state.secrets()).unwrap_or_else(|error| {
            tracing::warn!(%error, "the saved Steam Web API key could not be read");
            None
        })
    } else {
        None
    };
    // No scan lock here: the request can take a while and the database write is one transaction.
    let owned = sync_owned_steam_library(&state.db, state.http(), steam_id.as_deref(), api_key.as_deref(), enabled);
    state.set_owned_library_status(owned.status);
    report.owned_library = owned.status;
    report.owned_added = owned.added;
    report.added += owned.added;
    report.total += owned.added;
    // Connected store accounts (Epic, GOG): never fails the scan, each outcome lands on its Settings card.
    let stores = state.store_accounts().sync_all();
    report.owned_added += stores.added;
    report.added += stores.added;
    report.total += stores.added;
    Ok(report)
}

/// Re-reads the launchers after games were added by hand, so one that belongs to the Xbox app or
/// GOG gets its platform at once. Never fails the add: the next scan would do the same.
fn reclassify_new_games(state: &AppState, games: &mut [GameSummary]) {
    if games.is_empty() {
        return;
    }
    if let Err(error) = run_local_scan(state) {
        tracing::warn!(%error, "the platform check after adding games failed");
        return;
    }
    let repository = LibraryRepository::new(&state.db);
    for game in games {
        if let Ok(Some(fresh)) = repository.summary(game.id) {
            *game = fresh;
        }
    }
}

/// Runs blocking library work off the async runtime.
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
pub async fn scan_libraries_now(app: AppHandle) -> CommandResult<ScanReport> {
    let report = blocking(&app, run_scan).await?;
    events::library_changed(&app);
    Ok(report)
}

/// Whether a Steam Web API key is saved. The key itself never goes back to the WebView.
#[tauri::command]
pub async fn get_steam_key_status(app: AppHandle) -> CommandResult<bool> {
    blocking(&app, |state| has_steam_api_key(state.secrets())).await
}

/// Stores the user's own Steam Web API key in the Windows Credential Manager (32 hex characters).
#[tauri::command]
pub async fn save_steam_key(app: AppHandle, key: String) -> CommandResult<()> {
    blocking(&app, move |state| save_steam_api_key(state.secrets(), &key)).await
}

#[tauri::command]
pub async fn clear_steam_key(app: AppHandle) -> CommandResult<()> {
    blocking(&app, |state| clear_steam_api_key(state.secrets())).await
}

/// Opens Steam's API-key page in the default browser. The address is fixed here, never supplied by the
/// WebView.
#[tauri::command]
pub async fn open_steam_api_key_page(app: AppHandle) -> CommandResult<()> {
    app.opener()
        .open_url("https://steamcommunity.com/dev/apikey", None::<&str>)
        .map_err(|error| CommandError::new(CommandErrorCode::Io, error.to_string()))
}

/// What the last owned-games lookup found, for the hint under the Game Libraries setting.
#[tauri::command]
pub async fn get_owned_library_status(state: State<'_, AppState>) -> CommandResult<OwnedLibraryStatus> {
    Ok(state.owned_library_status())
}

#[tauri::command]
pub async fn list_games(state: State<'_, AppState>) -> CommandResult<Vec<GameSummary>> {
    // "Show games I own but haven't installed" decides whether owned-only games are in the app at all.
    let owned = SettingsRepository::new(&state.db).load()?.show_owned_not_installed;
    Ok(LibraryRepository::new(&state.db).list_visible(owned)?)
}

#[tauri::command]
pub async fn get_game(state: State<'_, AppState>, game_id: i64) -> CommandResult<GameDetail> {
    LibraryRepository::new(&state.db)
        .detail(game_id)?
        .ok_or_else(|| CoreError::NotFound(format!("game {game_id}")).into())
}

/// Installed games with the same title as a saves-only game: where its snapshots could be joined.
#[tauri::command]
pub async fn get_link_candidates(state: State<'_, AppState>, game_id: i64) -> CommandResult<Vec<GameSummary>> {
    Ok(LibraryRepository::new(&state.db).link_candidates(game_id)?)
}

/// Joins a saves-only game to the installed game it turned out to be. Its snapshots move to that game.
#[tauri::command]
pub async fn link_archived_game(
    app: AppHandle,
    state: State<'_, AppState>,
    archived_id: i64,
    target_id: i64,
) -> CommandResult<GameSummary> {
    let _guard = state.snapshot_lock()?;
    let game = LibraryRepository::new(&state.db).merge_archived_into(archived_id, target_id)?;
    events::library_changed(&app);
    events::saves_changed(&app, target_id);
    Ok(game)
}

#[tauri::command]
pub async fn set_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: i64,
    favorite: bool,
) -> CommandResult<GameSummary> {
    let game = LibraryRepository::new(&state.db).set_favorite(game_id, favorite)?;
    events::library_changed(&app);
    Ok(game)
}

/// Takes a game out of the library (see [`LibraryRepository::remove_game`]). Refused while the game runs,
/// and under the snapshot lock so no snapshot of it can start halfway through.
#[tauri::command]
pub async fn remove_game(app: AppHandle, game_id: i64) -> CommandResult<GameRemoval> {
    let removal = blocking(&app, move |state| {
        state.ensure_not_running(game_id)?;
        let _guard = state.snapshot_lock()?;
        let removal = LibraryRepository::new(&state.db).remove_game(game_id)?;
        if removal == GameRemoval::Deleted {
            ArtworkStore::new(&state.db, state.artwork_root()).remove_game_folder(game_id);
        }
        Ok(removal)
    })
    .await?;
    events::library_changed(&app);
    Ok(removal)
}

/// Removed games that were kept (hidden), for Settings › Game libraries.
#[tauri::command]
pub async fn list_hidden_games(state: State<'_, AppState>) -> CommandResult<Vec<GameSummary>> {
    Ok(LibraryRepository::new(&state.db).hidden_games()?)
}

/// Puts a removed game back in the library.
#[tauri::command]
pub async fn restore_game(app: AppHandle, state: State<'_, AppState>, game_id: i64) -> CommandResult<GameSummary> {
    let game = LibraryRepository::new(&state.db).restore_game(game_id)?;
    events::library_changed(&app);
    Ok(game)
}

#[tauri::command]
pub async fn add_standalone_game(
    app: AppHandle,
    executable_path: String,
    title: Option<String>,
) -> CommandResult<GameSummary> {
    let game = blocking(&app, move |state| {
        let game =
            LibraryRepository::new(&state.db).add_standalone(&PathBuf::from(executable_path), title.as_deref())?;
        let mut games = [game];
        reclassify_new_games(state, &mut games);
        let [game] = games;
        Ok(game)
    })
    .await?;
    super::artwork::fetch_for_new_game(&app, game.id);
    events::library_changed(&app);
    Ok(game)
}

#[tauri::command]
pub async fn get_running_games(state: State<'_, AppState>) -> CommandResult<Vec<i64>> {
    Ok(state.tracker()?.running())
}

/// Starts a game through its launcher (Steam/Epic URI, Xbox package) or its executable.
#[tauri::command]
pub async fn launch_game(app: AppHandle, state: State<'_, AppState>, game_id: i64) -> CommandResult<()> {
    let target = LibraryRepository::new(&state.db).launch_target(game_id)?;
    // A game that is not installed is only sent to its store's install page: nothing to back up,
    // and no play session to expect.
    if target.installed {
        pre_launch_snapshot(&app, game_id).await;
    }
    let plan = plan_launch(&target)?;
    let mut process = None;
    match &plan {
        LaunchPlan::Uri(uri) => app
            .opener()
            .open_url(uri, None::<&str>)
            .map_err(|error| CommandError::new(CommandErrorCode::Launch, format!("could not open {uri}: {error}")))?,
        LaunchPlan::AppPackage(id) => {
            // The Start menu's own way to start an installed package (also a Game Pass game).
            std::process::Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{id}")).spawn().map_err(
                |error| CommandError::new(CommandErrorCode::Launch, format!("could not start {id}: {error}")),
            )?;
        }
        LaunchPlan::Executable { path, working_dir } => {
            match std::process::Command::new(path).current_dir(working_dir).spawn() {
                Ok(_) => {}
                Err(error) if error.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
                    // The game's manifest asks for administrator rights, which CreateProcess cannot
                    // grant: hand it to the shell, which shows the Windows UAC prompt.
                    let (path, working_dir) = (path.clone(), working_dir.clone());
                    tauri::async_runtime::spawn_blocking(move || launch_elevated(&path, &working_dir))
                        .await
                        .map_err(|error| CommandError::new(CommandErrorCode::Launch, error.to_string()))??;
                }
                Err(error) => {
                    return Err(CommandError::new(
                        CommandErrorCode::Launch,
                        format!("could not start {}: {error}", path.display()),
                    ));
                }
            }
        }
        LaunchPlan::Process { path, args, working_dir } => {
            let child =
                std::process::Command::new(path).args(args).current_dir(working_dir).spawn().map_err(|error| {
                    CommandError::new(CommandErrorCode::Launch, format!("could not start {}: {error}", path.display()))
                })?;
            // The emulator is followed by this process: its folder runs every game it emulates.
            process = Some(LaunchedProcess { game_id, pid: child.id(), executable: path.clone() });
        }
    }
    if let Some(process) = process {
        state.tracker()?.note_process(process);
    } else if target.installed {
        state.tracker()?.note_launch(game_id);
    }
    tracing::info!(game_id, installed = target.installed, ?plan, "game launch requested");
    Ok(())
}

/// Windows error returned by CreateProcess for an executable that requires administrator rights.
const ERROR_ELEVATION_REQUIRED: i32 = 740;
/// Keeps the helper PowerShell from flashing a console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts an executable with the "runas" verb so Windows shows the UAC prompt. The path goes through
/// environment variables, never through the command line, so no quoting can break or inject.
/// Fails if the user declines the prompt.
fn launch_elevated(path: &std::path::Path, working_dir: &std::path::Path) -> CommandResult<()> {
    use std::os::windows::process::CommandExt;

    let status = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Process -FilePath $env:L8_GAME_EXE -WorkingDirectory $env:L8_GAME_DIR -Verb RunAs",
        ])
        .env("L8_GAME_EXE", path)
        .env("L8_GAME_DIR", working_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|error| CommandError::new(CommandErrorCode::Launch, format!("could not ask for elevation: {error}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(CommandError::new(
            CommandErrorCode::Launch,
            format!("{} needs administrator rights and the request was declined", path.display()),
        ))
    }
}

/// A store where a game can be bought or installed.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    Steam,
    Epic,
    Gog,
    Xbox,
}

/// Percent-encodes `text` for a URL query (everything but unreserved characters).
fn encode_query(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Where a store searches for `title`: its app when it has a link scheme, its site otherwise.
fn store_search_url(store: Store, title: &str) -> String {
    let query = encode_query(title.trim());
    match store {
        // `steam://openurl/` shows the store page inside the Steam app (the browser if Steam is missing).
        Store::Steam => format!("steam://openurl/https://store.steampowered.com/search/?term={query}"),
        Store::Epic => format!("https://store.epicgames.com/browse?q={query}"),
        Store::Gog => format!("https://www.gog.com/en/games?query={query}"),
        Store::Xbox => format!("ms-windows-store://search/?query={query}"),
    }
}

/// Opens a store's search for a game title, to install a game whose saves are already here.
#[tauri::command]
pub async fn open_store_search(app: AppHandle, store: Store, title: String) -> CommandResult<()> {
    if title.trim().is_empty() {
        return Err(CoreError::Validation("the game has no title to search for".into()).into());
    }
    let url = store_search_url(store, &title);
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|error| CommandError::new(CommandErrorCode::Launch, format!("could not open the store: {error}")))
}

#[tauri::command]
pub async fn open_install_folder(app: AppHandle, state: State<'_, AppState>, game_id: i64) -> CommandResult<()> {
    let target = LibraryRepository::new(&state.db).launch_target(game_id)?;
    let folder = target
        .install_path
        .filter(|path| path.is_dir())
        .ok_or_else(|| CoreError::Validation("the install folder no longer exists".into()))?;
    app.opener().open_path(folder.to_string_lossy(), None::<&str>).map_err(|error| {
        CommandError::new(CommandErrorCode::Io, format!("could not open {}: {error}", folder.display()))
    })
}

/// Optional snapshot before launching. A failure is reported but never blocks the launch.
async fn pre_launch_snapshot(app: &AppHandle, game_id: i64) {
    let app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        match SettingsRepository::new(&state.db).load() {
            Ok(settings) if settings.snapshot_before_launch => {
                saves_service::automatic_snapshot_and_notify(&app, &state, game_id, SnapshotKind::AutoLaunch);
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "could not read settings; skipping the pre-launch snapshot"),
        }
    })
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "pre-launch snapshot task failed");
    }
}

/// Scans a folder for games that are not yet in the library (read-only).
#[tauri::command]
pub async fn scan_game_folder(app: AppHandle, folder: String) -> CommandResult<FolderScanReport> {
    blocking(&app, move |state| l8_core::library::scan_game_folder(&state.db, &PathBuf::from(folder))).await
}

/// Adds the games chosen after a folder scan. A game whose executable is already in the library
/// is skipped, so repeating a scan or a click never creates duplicates.
#[tauri::command]
pub async fn add_games(app: AppHandle, games: Vec<NewGameInput>) -> CommandResult<AddGamesReport> {
    if games.len() > 300 {
        return Err(CoreError::Validation("too many games at once".into()).into());
    }
    let report = blocking(&app, move |state| {
        let repository = LibraryRepository::new(&state.db);
        let mut report = AddGamesReport { added: Vec::new(), skipped: 0, failed: 0 };
        for game in games {
            let outcome = repository.add_standalone_in(
                Some(&PathBuf::from(&game.folder)),
                &PathBuf::from(&game.executable),
                Some(&game.title),
            );
            match outcome {
                Ok(added) if added.created => report.added.push(added.game),
                Ok(_) => report.skipped += 1,
                Err(error) => {
                    tracing::warn!(%error, executable = %game.executable, "a scanned game could not be added");
                    report.failed += 1;
                }
            }
        }
        reclassify_new_games(state, &mut report.added);
        Ok(report)
    })
    .await?;
    for game in &report.added {
        super::artwork::fetch_for_new_game(&app, game.id);
    }
    events::library_changed(&app);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_encoded_for_each_store() {
        assert_eq!(encode_query("Hades II: Night & Day"), "Hades%20II%3A%20Night%20%26%20Day");
        assert_eq!(
            store_search_url(Store::Steam, " Elden Ring "),
            "steam://openurl/https://store.steampowered.com/search/?term=Elden%20Ring"
        );
        assert_eq!(store_search_url(Store::Epic, "A+B"), "https://store.epicgames.com/browse?q=A%2BB");
        assert!(store_search_url(Store::Xbox, "Halo").starts_with("ms-windows-store://search/?query="));
        assert!(store_search_url(Store::Gog, "Witcher").contains("query=Witcher"));
    }
}
