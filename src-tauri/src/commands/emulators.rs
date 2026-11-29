//! Emulators and their game folders (the Emulation page). Each game found in a folder becomes a
//! library game that starts straight through its emulator.

use std::path::PathBuf;

use l8_core::CoreResult;
use l8_core::artwork::store::ArtworkStore;
use l8_core::emulation::{
    EmulatorFolderAdded, EmulatorInfo, EmulatorProfileInfo, EmulatorRepository, GameSystem, GameSystemInfo,
    game_system_infos, supported_emulators,
};
use tauri::{AppHandle, Manager, State};

use crate::error::{CommandError, CommandErrorCode, CommandResult};
use crate::events;
use crate::state::AppState;

/// Runs blocking emulator work (folder scans) off the async runtime.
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
pub async fn list_emulators(state: State<'_, AppState>) -> CommandResult<Vec<EmulatorInfo>> {
    Ok(EmulatorRepository::new(&state.db).list()?)
}

/// The emulators L8Play recognises, for the Settings help text.
#[tauri::command]
pub async fn list_supported_emulators() -> CommandResult<Vec<EmulatorProfileInfo>> {
    Ok(supported_emulators())
}

/// Every console and its file types, for the folder dialog.
#[tauri::command]
pub async fn list_game_systems() -> CommandResult<Vec<GameSystemInfo>> {
    Ok(game_system_infos())
}

/// Adds an emulator from the executable the user picked. One L8Play does not recognise is added too.
#[tauri::command]
pub async fn add_emulator(app: AppHandle, executable_path: String) -> CommandResult<EmulatorInfo> {
    blocking(&app, move |state| EmulatorRepository::new(&state.db).add_emulator(&PathBuf::from(executable_path))).await
}

/// Removes an emulator. Its games leave the library unless they have snapshots (those stay, not installed).
#[tauri::command]
pub async fn remove_emulator(app: AppHandle, emulator_id: i64) -> CommandResult<()> {
    blocking(&app, move |state| {
        let _guard = state.snapshot_lock()?;
        let deleted = EmulatorRepository::new(&state.db).remove_emulator(emulator_id)?;
        forget_art(state, &deleted);
        Ok(())
    })
    .await?;
    events::library_changed(&app);
    Ok(())
}

/// Adds a game folder to an emulator and lists its games right away, then looks for their covers.
#[tauri::command]
pub async fn add_emulator_folder(
    app: AppHandle,
    emulator_id: i64,
    folder_path: String,
    system: Option<GameSystem>,
    extensions: Vec<String>,
) -> CommandResult<EmulatorFolderAdded> {
    let added = blocking(&app, move |state| {
        let _guard = state.scan_lock()?;
        EmulatorRepository::new(&state.db).add_folder(emulator_id, &PathBuf::from(folder_path), system, &extensions)
    })
    .await?;
    events::library_changed(&app);
    if added.added > 0 {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::background::fetch_missing_artwork(&app, &app.state::<AppState>());
        });
    }
    Ok(added)
}

/// Says which console an emulator L8Play does not recognise emulates; its folders are read again.
#[tauri::command]
pub async fn set_emulator_system(app: AppHandle, emulator_id: i64, system: GameSystem) -> CommandResult<EmulatorInfo> {
    let info = blocking(&app, move |state| {
        let _guard = state.scan_lock()?;
        EmulatorRepository::new(&state.db).set_emulator_system(emulator_id, system)
    })
    .await?;
    events::library_changed(&app);
    Ok(info)
}

/// Removes a game folder. Its games leave the library unless they have snapshots.
#[tauri::command]
pub async fn remove_emulator_folder(app: AppHandle, folder_id: i64) -> CommandResult<()> {
    blocking(&app, move |state| {
        let _guard = state.snapshot_lock()?;
        let deleted = EmulatorRepository::new(&state.db).remove_folder(folder_id)?;
        forget_art(state, &deleted);
        Ok(())
    })
    .await?;
    events::library_changed(&app);
    Ok(())
}

/// Deleted games no longer need their cached covers.
fn forget_art(state: &AppState, game_ids: &[i64]) {
    let store = ArtworkStore::new(&state.db, state.artwork_root());
    for game_id in game_ids {
        store.remove_game_folder(*game_id);
    }
}
