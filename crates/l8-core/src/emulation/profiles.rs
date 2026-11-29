//! The emulators L8Play knows: how to recognise each from its executable, which systems it runs, and the
//! command line that opens one game directly (no game list), full screen where the emulator allows it.
//!
//! Arguments are passed to the process one by one (never through a shell), so a game path cannot inject
//! anything. Adding an emulator later only needs a new entry here.

use std::path::{Path, PathBuf};

use crate::emulation::systems::GameSystem;

/// Replaced by the game file (or the file that boots a folder game).
pub const ROM_PLACEHOLDER: &str = "{rom}";
/// Replaced by the RetroArch core for the game's system.
pub const CORE_PLACEHOLDER: &str = "{core}";

/// How an emulator's games are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameLayout {
    /// One file per game (disc image, cartridge dump); unpacked Wii U games are folders too.
    Files,
    /// PS3: a disc game folder (`PS3_GAME\USRDIR\EBOOT.BIN`) or an installed one (`USRDIR\EBOOT.BIN`).
    Ps3Folders,
    /// PS4: a game folder holding `eboot.bin` and `sce_sys\param.sfo`.
    Ps4Folders,
}

#[derive(Debug)]
pub struct EmulatorProfile {
    pub id: &'static str,
    pub name: &'static str,
    /// Lower-case executable file names that identify it.
    pub executables: &'static [&'static str],
    /// Lower-case starts of executable names that carry a build flavour (`duckstation-qt-x64-releaseltcg.exe`).
    pub executable_prefixes: &'static [&'static str],
    pub systems: &'static [GameSystem],
    pub arguments: &'static [&'static str],
    pub layout: GameLayout,
    /// RetroArch: each folder says its system, which picks the core.
    pub needs_core: bool,
}

/// RetroArch cores by system, the most recommended first (file names in RetroArch's `cores` folder).
const RETROARCH_CORES: &[(GameSystem, &[&str])] = &[
    (GameSystem::Nes, &["mesen_libretro", "nestopia_libretro", "fceumm_libretro"]),
    (GameSystem::Snes, &["snes9x_libretro", "bsnes_libretro", "mesen-s_libretro"]),
    (GameSystem::N64, &["mupen64plus_next_libretro", "parallel_n64_libretro"]),
    (GameSystem::Gb, &["gambatte_libretro", "sameboy_libretro", "mgba_libretro"]),
    (GameSystem::Gbc, &["gambatte_libretro", "sameboy_libretro", "mgba_libretro"]),
    (GameSystem::Gba, &["mgba_libretro", "vbam_libretro", "gpsp_libretro"]),
    (GameSystem::Nds, &["melondsds_libretro", "melonds_libretro", "desmume_libretro"]),
    (GameSystem::MasterSystem, &["genesis_plus_gx_libretro", "picodrive_libretro"]),
    (GameSystem::MegaDrive, &["genesis_plus_gx_libretro", "picodrive_libretro", "blastem_libretro"]),
    (
        GameSystem::Ps1,
        &["mednafen_psx_hw_libretro", "swanstation_libretro", "mednafen_psx_libretro", "pcsx_rearmed_libretro"],
    ),
    (GameSystem::Psp, &["ppsspp_libretro"]),
    (GameSystem::Saturn, &["mednafen_saturn_libretro", "yabasanshiro_libretro", "kronos_libretro"]),
    (GameSystem::Dreamcast, &["flycast_libretro"]),
    (GameSystem::GameCube, &["dolphin_libretro"]),
    (GameSystem::Wii, &["dolphin_libretro"]),
    (GameSystem::Arcade, &["fbneo_libretro", "mame_libretro", "mame2003_plus_libretro"]),
];

const RETROARCH_SYSTEMS: &[GameSystem] = &[
    GameSystem::Nes,
    GameSystem::Snes,
    GameSystem::N64,
    GameSystem::Gb,
    GameSystem::Gbc,
    GameSystem::Gba,
    GameSystem::Nds,
    GameSystem::MasterSystem,
    GameSystem::MegaDrive,
    GameSystem::Ps1,
    GameSystem::Psp,
    GameSystem::Saturn,
    GameSystem::Dreamcast,
    GameSystem::GameCube,
    GameSystem::Wii,
    GameSystem::Arcade,
];

/// Archive types RetroArch opens itself, accepted in a RetroArch folder of a known system.
const RETROARCH_ARCHIVES: &[&str] = &["zip", "7z"];

pub static PROFILES: &[EmulatorProfile] = &[
    EmulatorProfile {
        id: "ppsspp",
        name: "PPSSPP",
        executables: &["ppssppwindows64.exe", "ppssppwindows.exe", "ppssppwindowsarm64.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Psp],
        // `--pause-menu-exit`: leaving the game closes PPSSPP instead of showing its game list.
        arguments: &["--fullscreen", "--pause-menu-exit", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "retroarch",
        name: "RetroArch",
        executables: &["retroarch.exe"],
        executable_prefixes: &[],
        systems: RETROARCH_SYSTEMS,
        arguments: &["-f", "-L", CORE_PLACEHOLDER, ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: true,
    },
    EmulatorProfile {
        id: "duckstation",
        name: "DuckStation",
        executables: &["duckstation.exe"],
        executable_prefixes: &["duckstation-qt"],
        systems: &[GameSystem::Ps1],
        // `-batch`: DuckStation exits when the game shuts down. `--` must come last, right before the file.
        arguments: &["-batch", "-fullscreen", "--", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "pcsx2",
        name: "PCSX2",
        executables: &["pcsx2.exe"],
        executable_prefixes: &["pcsx2-qt"],
        systems: &[GameSystem::Ps2],
        arguments: &["-batch", "-fullscreen", "--", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "rpcs3",
        name: "RPCS3",
        executables: &["rpcs3.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Ps3],
        // Without its game list RPCS3 quits with the game; `--fullscreen` only works with `--no-gui`.
        arguments: &["--no-gui", "--fullscreen", ROM_PLACEHOLDER],
        layout: GameLayout::Ps3Folders,
        needs_core: false,
    },
    EmulatorProfile {
        id: "shadps4",
        name: "shadPS4",
        executables: &["shadps4.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Ps4],
        // The shadPS4 core itself (not its separate Qt launcher): `-f` takes a value, `-g` the game.
        arguments: &["-f", "true", "-g", ROM_PLACEHOLDER],
        layout: GameLayout::Ps4Folders,
        needs_core: false,
    },
    EmulatorProfile {
        id: "azahar",
        name: "Azahar",
        executables: &["azahar.exe", "citra-qt.exe", "lime3ds-gui.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::N3ds],
        arguments: &["-f", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "melonds",
        name: "melonDS",
        executables: &["melonds.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Nds],
        arguments: &["-f", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "mgba",
        name: "mGBA",
        executables: &["mgba.exe", "mgba-sdl.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Gba, GameSystem::Gbc, GameSystem::Gb],
        arguments: &["-f", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "dolphin",
        name: "Dolphin",
        executables: &["dolphin.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::GameCube, GameSystem::Wii],
        // `-b` (batch): no main window, and Dolphin exits when the game stops.
        arguments: &["-b", "-C", "Dolphin.Display.Fullscreen=True", "-e", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "cemu",
        name: "Cemu",
        executables: &["cemu.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::WiiU],
        arguments: &["-f", "-g", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "ryujinx",
        name: "Ryujinx",
        executables: &["ryujinx.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Switch],
        // Any argument Ryujinx does not know is taken as the game.
        arguments: &["-f", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "citron",
        name: "Citron",
        executables: &["citron.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Switch],
        arguments: &["-f", "-g", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "eden",
        name: "Eden",
        executables: &["eden.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Switch],
        arguments: &["-f", "-g", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "rmg",
        name: "Rosalie's Mupen GUI",
        executables: &["rmg.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::N64],
        // `-q`: quit when the game ends; `-n`: no menu, toolbar or status bar.
        arguments: &["-f", "-q", "-n", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "project64",
        name: "Project64",
        executables: &["project64.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::N64],
        // No full screen option: Project64's own "start in full screen" setting applies.
        arguments: &[ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "gopher64",
        name: "gopher64",
        executables: &[],
        executable_prefixes: &["gopher64"],
        systems: &[GameSystem::N64],
        arguments: &["--fullscreen", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "xemu",
        name: "xemu",
        executables: &["xemu.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Xbox],
        arguments: &["-full-screen", "-dvd_path", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "xenia",
        name: "Xenia",
        executables: &["xenia_canary.exe", "xenia.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Xbox360],
        arguments: &["--fullscreen", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "snes9x",
        name: "Snes9x",
        executables: &["snes9x-x64.exe", "snes9x.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Snes],
        arguments: &["-fullscreen", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "flycast",
        name: "Flycast",
        executables: &["flycast.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Dreamcast],
        // The game goes last: Flycast ignores anything after it.
        arguments: &["-config", "window:fullscreen=yes", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
    EmulatorProfile {
        id: "mesen",
        name: "Mesen",
        executables: &["mesen.exe"],
        executable_prefixes: &[],
        systems: &[GameSystem::Nes, GameSystem::Snes, GameSystem::Gb, GameSystem::Gbc, GameSystem::MasterSystem],
        // `--doNotSaveSettings`: full screen applies to this launch only, not to Mesen's own settings.
        arguments: &["--fullscreen", "--doNotSaveSettings", ROM_PLACEHOLDER],
        layout: GameLayout::Files,
        needs_core: false,
    },
];

/// Any emulator L8Play does not know. It is added all the same: the user says which console it emulates
/// (stored in `emulators.system`, which gives the file types to list), and a game opens by giving the
/// emulator its file, the one argument nearly every emulator accepts.
pub static CUSTOM_PROFILE: EmulatorProfile = EmulatorProfile {
    id: "custom",
    name: "",
    executables: &[],
    executable_prefixes: &[],
    systems: &[],
    arguments: &[ROM_PLACEHOLDER],
    layout: GameLayout::Files,
    needs_core: false,
};

impl EmulatorProfile {
    /// `false` for an emulator L8Play does not know ([`CUSTOM_PROFILE`]).
    pub fn is_recognised(&self) -> bool {
        self.id != CUSTOM_PROFILE.id
    }

    /// Each folder must say which system it holds: RetroArch, whose core depends on it.
    pub fn needs_system(&self) -> bool {
        self.needs_core
    }

    /// How the games of `system` are stored. An unknown emulator follows the console's usual layout.
    pub fn layout_for(&self, system: Option<GameSystem>) -> GameLayout {
        match (self.is_recognised(), system) {
            (false, Some(GameSystem::Ps3)) => GameLayout::Ps3Folders,
            (false, Some(GameSystem::Ps4)) => GameLayout::Ps4Folders,
            _ => self.layout,
        }
    }

    /// The systems it can run from this executable. RetroArch: only those with a core installed.
    pub fn available_systems(&self, executable: &Path) -> Vec<GameSystem> {
        if !self.needs_core {
            return self.systems.to_vec();
        }
        self.systems.iter().copied().filter(|system| self.find_core(executable, *system).is_some()).collect()
    }

    /// The installed RetroArch core for `system`, the most recommended first.
    pub fn find_core(&self, executable: &Path, system: GameSystem) -> Option<PathBuf> {
        let cores = executable.parent()?.join("cores");
        let (_, names) = RETROARCH_CORES.iter().find(|(core_system, _)| *core_system == system)?;
        names.iter().map(|name| cores.join(format!("{name}.dll"))).find(|path| path.is_file())
    }

    /// Extra file types a folder accepts once its system is known (RetroArch's archives).
    pub fn extra_extensions(&self, system: Option<GameSystem>) -> &'static [&'static str] {
        if self.needs_core && system.is_some() { RETROARCH_ARCHIVES } else { &[] }
    }
}

pub fn profile_by_id(id: &str) -> Option<&'static EmulatorProfile> {
    if id == CUSTOM_PROFILE.id {
        return Some(&CUSTOM_PROFILE);
    }
    PROFILES.iter().find(|profile| profile.id == id)
}

/// The profile of an emulator executable, from its file name.
pub fn recognise(executable: &Path) -> Option<&'static EmulatorProfile> {
    let name = executable.file_name()?.to_string_lossy().to_lowercase();
    PROFILES.iter().find(|profile| {
        profile.executables.contains(&name.as_str())
            || profile.executable_prefixes.iter().any(|prefix| name.starts_with(prefix) && name.ends_with(".exe"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_emulators_from_their_executable() {
        let cases = [
            (r"D:\Emu\PPSSPP\PPSSPPWindows64.exe", "ppsspp"),
            (r"D:\Emu\DuckStation\duckstation-qt-x64-ReleaseLTCG.exe", "duckstation"),
            (r"D:\Emu\PCSX2\pcsx2-qt.exe", "pcsx2"),
            (r"D:\Emu\Azahar\azahar.exe", "azahar"),
            (r"D:\Emu\shadPS4\shadPS4.exe", "shadps4"),
            (r"D:\RetroArch\retroarch.exe", "retroarch"),
        ];
        for (path, id) in cases {
            assert_eq!(recognise(Path::new(path)).map(|profile| profile.id), Some(id), "{path}");
        }
        assert!(recognise(Path::new(r"D:\Games\HollowKnight\hollow_knight.exe")).is_none());
    }

    #[test]
    fn an_unknown_emulator_gets_the_custom_profile() {
        let custom = profile_by_id("custom").map(|profile| profile.id);
        assert_eq!(custom, Some("custom"));
        assert!(!CUSTOM_PROFILE.is_recognised() && !CUSTOM_PROFILE.needs_system());
        assert_eq!(CUSTOM_PROFILE.layout_for(Some(GameSystem::Ps4)), GameLayout::Ps4Folders);
        assert_eq!(CUSTOM_PROFILE.arguments, [ROM_PLACEHOLDER]);
        assert!(PROFILES.iter().all(|profile| profile.is_recognised()));
    }

    #[test]
    fn every_profile_opens_the_game_and_every_retroarch_system_has_cores() {
        for profile in PROFILES {
            assert!(profile.arguments.contains(&ROM_PLACEHOLDER), "{}", profile.id);
            assert_eq!(profile.needs_core, profile.arguments.contains(&CORE_PLACEHOLDER), "{}", profile.id);
            assert!(profile_by_id(profile.id).is_some());
        }
        for system in RETROARCH_SYSTEMS {
            assert!(RETROARCH_CORES.iter().any(|(core_system, _)| core_system == system), "{system:?}");
        }
    }
}
