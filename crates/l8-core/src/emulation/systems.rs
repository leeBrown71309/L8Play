//! The consoles an emulated game can belong to, and the game file types each one uses.
//!
//! The file types follow what the main emulators of each console open (their own docs and file pickers).
//! A folder can add more (a new dump format, an emulator's own one): see `emulator_folders.extensions`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A console (or arcade) system. Its display name lives in the frontend: these are brand names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GameSystem {
    Ps1,
    Ps2,
    Ps3,
    Ps4,
    Psp,
    PsVita,
    Nes,
    Snes,
    N64,
    GameCube,
    Wii,
    WiiU,
    Switch,
    Switch2,
    Gb,
    Gbc,
    Gba,
    Nds,
    N3ds,
    VirtualBoy,
    MasterSystem,
    GameGear,
    MegaDrive,
    Sega32x,
    SegaCd,
    Saturn,
    Dreamcast,
    PcEngine,
    NeoGeoPocket,
    WonderSwan,
    Atari2600,
    Atari7800,
    AtariLynx,
    AtariJaguar,
    ThreeDo,
    Msx,
    Commodore64,
    Amiga,
    Xbox,
    Xbox360,
    Arcade,
    /// Any other console: its folder lists the file types to look for.
    Other,
}

/// Each system with its stored id and the lower-case extensions of the files that start one of its games.
/// Disc track files (`.bin` next to a `.cue`) and the discs a `.m3u` playlist lists are filtered out by the
/// folder scan, not here.
const SYSTEMS: &[(GameSystem, &str, &[&str])] = &[
    (GameSystem::Ps1, "ps1", &["cue", "chd", "pbp", "m3u", "iso", "img", "ecm", "mds", "ccd", "bin", "exe", "psexe"]),
    (GameSystem::Ps2, "ps2", &["iso", "chd", "cso", "zso", "gz", "cue", "bin", "mdf", "nrg", "img", "elf", "m3u"]),
    // PS3 and PS4 games are folders (see `profiles::GameLayout`); RPCS3 also opens disc images.
    (GameSystem::Ps3, "ps3", &["iso"]),
    (GameSystem::Ps4, "ps4", &[]),
    (GameSystem::Psp, "psp", &["iso", "cso", "chd", "pbp", "elf", "prx"]),
    (GameSystem::PsVita, "ps_vita", &["vpk"]),
    (GameSystem::Nes, "nes", &["nes", "fds", "unf", "unif"]),
    (GameSystem::Snes, "snes", &["sfc", "smc", "fig", "swc", "bs", "st"]),
    (GameSystem::N64, "n64", &["z64", "n64", "v64", "ndd"]),
    (GameSystem::GameCube, "game_cube", &["iso", "gcm", "rvz", "gcz", "ciso", "wia", "dol", "elf"]),
    (GameSystem::Wii, "wii", &["iso", "wbfs", "rvz", "gcz", "ciso", "wia", "wad"]),
    (GameSystem::WiiU, "wii_u", &["wua", "wux", "wud", "rpx", "elf"]),
    (GameSystem::Switch, "switch", &["nsp", "xci", "nsz", "xcz", "nro", "nca", "nso", "nup", "nx"]),
    // `.nup` and its compressed form `.nx` hold decrypted Switch 2 dumps; some arrive converted to `.nsp`/`.xci`.
    (GameSystem::Switch2, "switch2", &["nup", "nx", "nsp", "xci", "nsz", "xcz"]),
    (GameSystem::Gb, "gb", &["gb", "sgb"]),
    (GameSystem::Gbc, "gbc", &["gbc"]),
    (GameSystem::Gba, "gba", &["gba", "agb", "mb"]),
    (GameSystem::Nds, "nds", &["nds", "dsi", "srl", "ids"]),
    // A `.cia` is an installer: Azahar installs it, it cannot start it.
    (GameSystem::N3ds, "n3ds", &["3ds", "cci", "cxi", "3dsx", "app", "axf", "zcci", "zcxi", "z3dsx"]),
    (GameSystem::VirtualBoy, "virtual_boy", &["vb", "vboy"]),
    (GameSystem::MasterSystem, "master_system", &["sms"]),
    (GameSystem::GameGear, "game_gear", &["gg"]),
    (GameSystem::MegaDrive, "mega_drive", &["md", "gen", "smd", "sg"]),
    (GameSystem::Sega32x, "sega32x", &["32x"]),
    (GameSystem::SegaCd, "sega_cd", &["cue", "chd", "iso", "m3u"]),
    (GameSystem::Saturn, "saturn", &["cue", "chd", "ccd", "mds", "m3u", "iso"]),
    (GameSystem::Dreamcast, "dreamcast", &["gdi", "cdi", "chd", "cue", "m3u"]),
    (GameSystem::PcEngine, "pc_engine", &["pce", "sgx", "cue", "chd", "ccd"]),
    (GameSystem::NeoGeoPocket, "neo_geo_pocket", &["ngp", "ngc"]),
    (GameSystem::WonderSwan, "wonder_swan", &["ws", "wsc"]),
    (GameSystem::Atari2600, "atari2600", &["a26", "bin"]),
    (GameSystem::Atari7800, "atari7800", &["a78"]),
    (GameSystem::AtariLynx, "atari_lynx", &["lnx", "lyx"]),
    (GameSystem::AtariJaguar, "atari_jaguar", &["j64", "jag", "cue", "chd"]),
    (GameSystem::ThreeDo, "three_do", &["iso", "chd", "cue"]),
    (GameSystem::Msx, "msx", &["rom", "mx1", "mx2", "dsk", "cas"]),
    (GameSystem::Commodore64, "commodore64", &["d64", "t64", "prg", "crt", "tap"]),
    (GameSystem::Amiga, "amiga", &["adf", "ipf", "hdf", "lha", "dms"]),
    (GameSystem::Xbox, "xbox", &["iso", "xiso"]),
    (GameSystem::Xbox360, "xbox360", &["iso", "xex", "zar"]),
    (GameSystem::Arcade, "arcade", &["zip", "7z", "chd"]),
    (GameSystem::Other, "other", &[]),
];

/// Every system, in the order the Emulation page lists them.
pub fn all_systems() -> impl Iterator<Item = GameSystem> {
    SYSTEMS.iter().map(|(system, _, _)| *system)
}

impl GameSystem {
    fn entry(self) -> &'static (GameSystem, &'static str, &'static [&'static str]) {
        // Every variant has its row (checked by a test), so the fallback is never used.
        SYSTEMS.iter().find(|(system, _, _)| *system == self).unwrap_or(&SYSTEMS[SYSTEMS.len() - 1])
    }

    /// Value stored in `emulator_folders.system` and `emulated_games.system`.
    pub fn as_db_id(self) -> &'static str {
        self.entry().1
    }

    pub fn from_db_id(value: &str) -> Option<Self> {
        SYSTEMS.iter().find(|(_, id, _)| *id == value).map(|(system, _, _)| *system)
    }

    /// Lower-case extensions of the files that start a game of this system.
    pub fn extensions(self) -> &'static [&'static str] {
        self.entry().2
    }
}

/// A system and its file types, for the folder dialog (it shows what will be looked for).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameSystemInfo {
    pub id: GameSystem,
    pub extensions: Vec<String>,
}

pub fn game_system_infos() -> Vec<GameSystemInfo> {
    SYSTEMS
        .iter()
        .map(|(id, _, extensions)| GameSystemInfo {
            id: *id,
            extensions: extensions.iter().map(|ext| (*ext).to_owned()).collect(),
        })
        .collect()
}

/// Cleans file types typed by the user: `".NUP, nx;  .Iso"` → `["nup", "nx", "iso"]`. Refuses anything that is
/// not a plain extension (letters and digits, at most 10), so nothing odd ends up in a scan.
pub fn normalize_extensions(raw: &[String]) -> Result<Vec<String>, String> {
    let mut cleaned = Vec::new();
    for part in raw.iter().flat_map(|item| item.split([',', ';', ' '])) {
        let extension = part.trim().trim_start_matches("*.").trim_start_matches('.').to_lowercase();
        if extension.is_empty() {
            continue;
        }
        if extension.len() > 10 || !extension.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(format!("“{part}” is not a file type (letters and digits only, like nup or iso)"));
        }
        if !cleaned.contains(&extension) {
            cleaned.push(extension);
        }
    }
    if cleaned.len() > 20 {
        return Err("at most 20 extra file types per folder".into());
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_ids_round_trip_and_every_system_has_its_row() {
        for system in all_systems() {
            assert_eq!(GameSystem::from_db_id(system.as_db_id()), Some(system));
        }
        let ids: std::collections::HashSet<&str> = SYSTEMS.iter().map(|(_, id, _)| *id).collect();
        assert_eq!(ids.len(), SYSTEMS.len(), "ids are unique");
        assert_eq!(GameSystem::from_db_id("dreamcast2"), None);
        assert!(GameSystem::Switch2.extensions().contains(&"nup"));
    }

    #[test]
    fn typed_file_types_are_cleaned_or_refused() {
        let typed = vec![".NUP, nx;  .Iso".to_owned(), "*.nup".to_owned()];
        assert_eq!(normalize_extensions(&typed), Ok(vec!["nup".into(), "nx".into(), "iso".into()]));
        assert!(normalize_extensions(&["../evil".to_owned()]).is_err());
        assert!(normalize_extensions(&["toolongextension".to_owned()]).is_err());
    }
}
