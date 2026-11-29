//! Emulated games: games kept as files (disc images, cartridge dumps) that an emulator runs.
//!
//! The user adds an emulator once (recognised from its executable, see [`profiles`]), then the folders
//! holding their games. Each game found becomes a library game of the `emulated` platform, started through
//! the emulator's command line straight into that game, so the emulator's own game list never shows.
//! L8Play only reads the files the user already has.

mod disc;
mod launch;
mod model;
pub mod profiles;
mod repository;
mod rom_scan;
mod sfo;
mod systems;
mod titles;

pub use launch::plan_emulated;
pub use model::{EmulatorFolderAdded, EmulatorFolderInfo, EmulatorInfo, EmulatorLaunch, EmulatorProfileInfo};
pub use repository::{EmulatedScan, EmulatorRepository};
pub use systems::{GameSystem, GameSystemInfo, all_systems, game_system_infos};

/// The supported emulators, for the Settings list.
pub fn supported_emulators() -> Vec<EmulatorProfileInfo> {
    profiles::PROFILES
        .iter()
        .map(|profile| EmulatorProfileInfo {
            id: profile.id.to_owned(),
            name: profile.name.to_owned(),
            systems: profile.systems.to_vec(),
        })
        .collect()
}
