//! Emulator types shared with the frontend (exported to TypeScript).

use serde::Serialize;
use ts_rs::TS;

use crate::emulation::systems::GameSystem;

/// An emulator the user added, with its game folders (the Emulation page).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmulatorInfo {
    #[ts(type = "number")]
    pub id: i64,
    /// The known emulator it was recognised as (`ppsspp`, `retroarch`…), or `custom`.
    pub profile: String,
    /// `false` for an emulator L8Play does not know: its games open with the game file as only argument.
    pub recognised: bool,
    pub name: String,
    pub executable_path: String,
    /// `false` when the executable was moved or deleted: its games cannot start.
    pub available: bool,
    /// The systems it can run here (RetroArch: those with a core installed; an unknown emulator: the console
    /// the user chose, none until then).
    pub systems: Vec<GameSystem>,
    /// Each folder must say which system it holds (RetroArch, whose core depends on it; unknown emulators).
    pub needs_system: bool,
    pub folders: Vec<EmulatorFolderInfo>,
    #[ts(type = "number")]
    pub game_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmulatorFolderInfo {
    #[ts(type = "number")]
    pub id: i64,
    pub path: String,
    pub system: Option<GameSystem>,
    /// `false` when the folder is missing (an unplugged drive): its games show as not installed.
    pub available: bool,
    #[ts(type = "number")]
    pub game_count: i64,
    /// File types the folder was given on top of its system's (`nup`, `nx`…).
    pub extensions: Vec<String>,
}

/// A supported emulator, for the "which emulators work" list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmulatorProfileInfo {
    pub id: String,
    pub name: String,
    pub systems: Vec<GameSystem>,
}

/// What adding a folder did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EmulatorFolderAdded {
    pub emulator: EmulatorInfo,
    /// Games found in the folder (already in the library or new).
    pub found: u32,
    /// Games new to the library.
    pub added: u32,
}

/// What the launcher needs to start an emulated game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorLaunch {
    /// `None` when the game's emulator was removed from L8Play.
    pub emulator: Option<(String, std::path::PathBuf)>,
    pub system: Option<GameSystem>,
}
