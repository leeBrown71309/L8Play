//! Starts an emulated game: the emulator's executable, with the arguments that open that one game directly.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::emulation::profiles::{CORE_PLACEHOLDER, ROM_PLACEHOLDER, profile_by_id};
use crate::error::{CoreError, CoreResult};
use crate::launcher::LaunchPlan;
use crate::library::LaunchTarget;

/// The launch plan of an emulated game, or why it cannot start.
pub fn plan_emulated(target: &LaunchTarget) -> CoreResult<LaunchPlan> {
    let emulation =
        target.emulation.as_ref().ok_or_else(|| CoreError::Validation("this game has no emulator".into()))?;
    let (profile_id, executable) = emulation.emulator.as_ref().ok_or_else(|| {
        CoreError::Validation("this game's emulator was removed from L8Play: add it again in Settings".into())
    })?;
    let rom =
        target.executable_path.clone().ok_or_else(|| CoreError::Validation("this game has no game file".into()))?;
    if !target.installed || !rom.exists() {
        return Err(CoreError::Validation(format!("{} is no longer available", rom.display())));
    }
    if !executable.is_file() {
        return Err(CoreError::Validation(format!("the emulator {} no longer exists", executable.display())));
    }
    let profile = profile_by_id(profile_id)
        .ok_or_else(|| CoreError::Validation(format!("the emulator profile {profile_id} is unknown")))?;
    let core = if profile.needs_core {
        let system = emulation.system.ok_or_else(|| CoreError::Validation("this game's system is unknown".into()))?;
        Some(profile.find_core(executable, system).ok_or_else(|| {
            CoreError::Validation(format!(
                "no {} core for this system is installed: add one from RetroArch's Online Updater",
                profile.name
            ))
        })?)
    } else {
        None
    };
    let args = profile
        .arguments
        .iter()
        .map(|argument| match *argument {
            ROM_PLACEHOLDER => rom.clone().into_os_string(),
            CORE_PLACEHOLDER => core.clone().map(PathBuf::into_os_string).unwrap_or_default(),
            fixed => OsString::from(fixed),
        })
        .collect();
    let working_dir = executable
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| CoreError::Validation("the emulator has no folder".into()))?;
    Ok(LaunchPlan::Process { path: executable.clone(), args, working_dir })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulation::model::EmulatorLaunch;
    use crate::emulation::systems::GameSystem;
    use crate::platforms::Platform;

    fn target(emulator: Option<(String, PathBuf)>, rom: PathBuf, system: GameSystem) -> LaunchTarget {
        LaunchTarget {
            game_id: 1,
            platform: Platform::Emulated,
            platform_game_id: None,
            installed: true,
            install_path: rom.parent().map(PathBuf::from),
            executable_path: Some(rom),
            emulation: Some(EmulatorLaunch { emulator, system: Some(system) }),
        }
    }

    #[test]
    fn opens_the_game_directly_with_the_profile_arguments() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("PPSSPPWindows64.exe");
        let rom = dir.path().join("games").join("Monster Hunter.iso");
        std::fs::create_dir_all(dir.path().join("games"))?;
        std::fs::write(&exe, b"MZ")?;
        std::fs::write(&rom, b"x")?;
        let plan = plan_emulated(&target(Some(("ppsspp".into(), exe.clone())), rom.clone(), GameSystem::Psp))?;
        let LaunchPlan::Process { path, args, working_dir } = plan else { return Err("not a process".into()) };
        assert_eq!((path, working_dir), (exe.clone(), dir.path().to_path_buf()));
        assert!(args.contains(&rom.clone().into_os_string()));

        assert!(plan_emulated(&target(None, rom.clone(), GameSystem::Psp)).is_err(), "emulator removed");
        let missing = dir.path().join("gone.iso");
        assert!(plan_emulated(&target(Some(("ppsspp".into(), exe)), missing, GameSystem::Psp)).is_err());
        Ok(())
    }

    #[test]
    fn retroarch_needs_an_installed_core() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("retroarch.exe");
        let rom = dir.path().join("Super Mario 64.z64");
        std::fs::write(&exe, b"MZ")?;
        std::fs::write(&rom, b"x")?;
        let game = target(Some(("retroarch".into(), exe)), rom.clone(), GameSystem::N64);
        assert!(plan_emulated(&game).is_err(), "no core yet");
        std::fs::create_dir_all(dir.path().join("cores"))?;
        let core = dir.path().join("cores").join("mupen64plus_next_libretro.dll");
        std::fs::write(&core, b"MZ")?;
        let LaunchPlan::Process { args, .. } = plan_emulated(&game)? else { return Err("not a process".into()) };
        assert!(args.contains(&core.into_os_string()));
        assert_eq!(args.last(), Some(&rom.into_os_string()));
        Ok(())
    }
}
