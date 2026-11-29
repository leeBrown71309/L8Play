//! Finds the games in a folder the user gave an emulator.
//!
//! Each game file of a type the emulator runs becomes one game. Some consoles keep a game as a folder
//! instead (PS3, PS4, unpacked Wii U games); that folder is one game and is not searched further.
//! Disc track files and multi-disc sets are folded into the file that starts the game: a `.bin` next to a
//! `.cue` is a track of it, and the discs a `.m3u` playlist lists are started through that playlist.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::emulation::disc::nintendo_disc_system;
use crate::emulation::profiles::{EmulatorProfile, GameLayout};
use crate::emulation::sfo::read_sfo;
use crate::emulation::systems::GameSystem;
use crate::emulation::titles::clean_title;
use crate::error::{CoreError, CoreResult};

/// How deep below the chosen folder games are looked for (`Games\PSP\Region\Series\game.iso` is 4).
const MAX_DEPTH: usize = 6;
/// Entries read at most per folder scan, so a drive root chosen by mistake cannot stall the scan.
const MAX_ENTRIES: usize = 100_000;
/// A `.m3u` playlist is a few lines; bigger files are not read.
const MAX_PLAYLIST_BYTES: u64 = 64 * 1024;
/// File names that say nothing about the game (`default.xex`, `EBOOT.BIN`): the folder name is used.
const GENERIC_STEMS: [&str; 5] = ["default", "eboot", "boot", "main", "game"];
/// Files that only describe where the game's data is: their own size is meaningless.
const INDEX_EXTENSIONS: [&str; 5] = ["cue", "m3u", "gdi", "ccd", "mds"];

/// One game found in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundGame {
    /// What the emulator is given: the game file, or the file that boots a folder game.
    pub file: PathBuf,
    /// The game's own folder (a folder game), or the folder holding the file.
    pub folder: PathBuf,
    pub title: String,
    pub system: GameSystem,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderScan {
    pub games: Vec<FoundGame>,
    pub warnings: Vec<String>,
}

/// Lists the games under `root` that `profile` runs. `system` restricts the folder to one system (a
/// RetroArch folder, whose core depends on it); otherwise each file's type tells its system.
/// `extra` adds file types the folder was given (a new dump format), on top of the system's own.
pub fn scan_folder(
    root: &Path,
    profile: &EmulatorProfile,
    system: Option<GameSystem>,
    extra: &[String],
) -> CoreResult<FolderScan> {
    if !root.is_dir() {
        return Err(CoreError::Validation(format!("{} is not an available folder", root.display())));
    }
    let systems: Vec<GameSystem> = match system {
        Some(system) => vec![system],
        None => profile.systems.to_vec(),
    };
    let mut walker = Walker {
        layout: profile.layout_for(system),
        systems,
        extra_extensions: profile
            .extra_extensions(system)
            .iter()
            .map(|ext| (*ext).to_owned())
            .chain(extra.iter().cloned())
            .collect(),
        scan: FolderScan::default(),
        budget: MAX_ENTRIES,
    };
    walker.walk(root, 0);
    if walker.budget == 0 {
        walker.scan.warnings.push(format!("{} holds too many files: only part of it was searched", root.display()));
    }
    Ok(walker.scan)
}

struct Walker {
    layout: GameLayout,
    systems: Vec<GameSystem>,
    /// File types added to the system's own: the folder's, and RetroArch's archives once the system is known.
    extra_extensions: Vec<String>,
    scan: FolderScan,
    budget: usize,
}

impl Walker {
    fn walk(&mut self, dir: &Path, depth: usize) {
        if let Some(game) = self.folder_game(dir) {
            self.scan.games.push(game);
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            self.scan.warnings.push(format!("{} could not be read", dir.display()));
            return;
        };
        let mut files = Vec::new();
        let mut folders = Vec::new();
        for entry in entries.flatten() {
            if self.budget == 0 {
                return;
            }
            self.budget -= 1;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.starts_with('$') || name.eq_ignore_ascii_case("System Volume Information")
            {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(path),
                Ok(kind) if kind.is_file() => files.push(path),
                _ => {}
            }
        }
        files.sort();
        folders.sort();
        self.add_files(&files);
        if depth < MAX_DEPTH {
            for folder in folders {
                self.walk(&folder, depth + 1);
            }
        }
    }

    fn add_files(&mut self, files: &[PathBuf]) {
        let extension_of = |path: &Path| path.extension().map(|ext| ext.to_string_lossy().to_lowercase());
        let has_cue = files.iter().any(|file| extension_of(file).as_deref() == Some("cue"));
        let in_playlists = playlist_entries(files);
        for file in files {
            let Some(extension) = extension_of(file) else { continue };
            if extension == "bin" && has_cue {
                continue;
            }
            let name = file.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
            if in_playlists.contains(&name) || is_switch_add_on(&name) {
                continue;
            }
            let Some(system) = self.system_of(file, &extension) else { continue };
            let size_bytes = if INDEX_EXTENSIONS.contains(&extension.as_str()) {
                None
            } else {
                std::fs::metadata(file).ok().map(|meta| meta.len())
            };
            let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
            self.scan.games.push(FoundGame { title: title_for(file), file: file.clone(), folder, system, size_bytes });
        }
    }

    /// The system a file belongs to, among the folder's systems; `None` when the emulator does not run it.
    fn system_of(&self, file: &Path, extension: &str) -> Option<GameSystem> {
        let matching: Vec<GameSystem> = self
            .systems
            .iter()
            .copied()
            .filter(|system| {
                system.extensions().contains(&extension) || self.extra_extensions.iter().any(|extra| extra == extension)
            })
            .collect();
        match matching.as_slice() {
            [] => None,
            [only] => Some(*only),
            several => {
                let told = (several.contains(&GameSystem::GameCube) && several.contains(&GameSystem::Wii))
                    .then(|| nintendo_disc_system(file))
                    .flatten();
                Some(told.filter(|system| several.contains(system)).unwrap_or(several[0]))
            }
        }
    }

    /// A folder that is itself one game (PS3, PS4, an unpacked Wii U game).
    fn folder_game(&self, dir: &Path) -> Option<FoundGame> {
        let folder_title = || dir.file_name().and_then(|name| clean_title(&name.to_string_lossy()));
        match self.layout {
            GameLayout::Ps4Folders => {
                let eboot = dir.join("eboot.bin");
                let sfo = read_sfo(&dir.join("sce_sys").join("param.sfo"))?;
                if !eboot.is_file() || sfo.category.as_deref().is_some_and(|category| category.starts_with("gp")) {
                    return None;
                }
                let title = sfo.title.or_else(folder_title)?;
                Some(FoundGame {
                    file: eboot,
                    folder: dir.to_path_buf(),
                    title,
                    system: GameSystem::Ps4,
                    size_bytes: None,
                })
            }
            GameLayout::Ps3Folders => {
                // A disc game copied to the PC, or a game installed in RPCS3's dev_hdd0\game.
                let (eboot, sfo) = if dir.join("PS3_GAME").is_dir() {
                    (
                        dir.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"),
                        read_sfo(&dir.join("PS3_GAME").join("PARAM.SFO"))?,
                    )
                } else {
                    let sfo = read_sfo(&dir.join("PARAM.SFO"))?;
                    // Only games that start on their own (`HG`); updates (`GD`) and disc-game data (`DG`) do not.
                    if sfo.category.as_deref() != Some("HG") {
                        return None;
                    }
                    (dir.join("USRDIR").join("EBOOT.BIN"), sfo)
                };
                if !eboot.is_file() {
                    return None;
                }
                let title = sfo.title.or_else(folder_title)?;
                Some(FoundGame {
                    file: eboot,
                    folder: dir.to_path_buf(),
                    title,
                    system: GameSystem::Ps3,
                    size_bytes: None,
                })
            }
            GameLayout::Files if self.systems.contains(&GameSystem::WiiU) => {
                let rpx = first_with_extension(&dir.join("code"), "rpx")?;
                let title = wii_u_title(&dir.join("meta").join("meta.xml")).or_else(folder_title)?;
                Some(FoundGame {
                    file: rpx,
                    folder: dir.to_path_buf(),
                    title,
                    system: GameSystem::WiiU,
                    size_bytes: None,
                })
            }
            GameLayout::Files => None,
        }
    }
}

/// File names (lower case) the `.m3u` playlists of a folder list: those discs start through the playlist.
fn playlist_entries(files: &[PathBuf]) -> HashSet<String> {
    let mut listed = HashSet::new();
    for file in files {
        let is_playlist = file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("m3u"));
        let small = std::fs::metadata(file).is_ok_and(|meta| meta.len() <= MAX_PLAYLIST_BYTES);
        if !is_playlist || !small {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            if let Some(name) = Path::new(line).file_name() {
                listed.insert(name.to_string_lossy().to_lowercase());
            }
        }
    }
    listed
}

/// Switch updates and DLC are packaged like games: `[0100…800]` is an update, any other title id not
/// ending in `000` is DLC. Both only make sense installed into the emulator, not listed as games.
fn is_switch_add_on(name: &str) -> bool {
    if !(name.ends_with(".nsp") || name.ends_with(".nsz")) {
        return false;
    }
    if name.contains("[upd]") || name.contains("[dlc]") || name.contains("(update)") || name.contains("[update]") {
        return true;
    }
    name.split(['[', ']'])
        .any(|part| part.len() == 16 && part.bytes().all(|byte| byte.is_ascii_hexdigit()) && !part.ends_with("000"))
}

fn title_for(file: &Path) -> String {
    let stem = file.file_stem().map(|stem| stem.to_string_lossy().to_string()).unwrap_or_default();
    let generic = GENERIC_STEMS.iter().any(|generic| stem.eq_ignore_ascii_case(generic));
    let source = if generic {
        file.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().to_string()).unwrap_or(stem.clone())
    } else {
        stem.clone()
    };
    clean_title(&source).unwrap_or(if stem.is_empty() { "Game".to_owned() } else { stem })
}

fn first_with_extension(dir: &Path, extension: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension)))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// `<longname_en type="string" length="512">The Legend of Zelda</longname_en>` in an unpacked game's meta.xml.
fn wii_u_title(meta: &Path) -> Option<String> {
    let text = std::fs::read_to_string(meta).ok()?;
    let start = text.find("<longname_en")?;
    let open_end = start + text[start..].find('>')? + 1;
    let close = open_end + text[open_end..].find("</longname_en>")?;
    let title = text[open_end..close].split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulation::profiles::profile_by_id;
    use crate::emulation::sfo::tests::build_sfo;

    fn touch(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)
    }

    fn titles(scan: &FolderScan) -> Vec<&str> {
        let mut titles: Vec<&str> = scan.games.iter().map(|game| game.title.as_str()).collect();
        titles.sort_unstable();
        titles
    }

    #[test]
    fn psp_files_become_games_with_clean_titles() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        touch(&dir.path().join("Monster Hunter Freedom Unite (Europe) (En,Fr,De,Es,It).iso"), b"x")?;
        touch(&dir.path().join("Racing").join("Need for Speed - Most Wanted 5-1-0 (USA).cso"), b"x")?;
        touch(&dir.path().join("notes.txt"), b"x")?;
        let profile = profile_by_id("ppsspp").ok_or("profile")?;
        let scan = scan_folder(dir.path(), profile, None, &[])?;
        assert_eq!(titles(&scan), ["Monster Hunter Freedom Unite", "Need for Speed - Most Wanted 5-1-0"]);
        assert!(scan.games.iter().all(|game| game.system == GameSystem::Psp));
        Ok(())
    }

    #[test]
    fn disc_tracks_and_playlist_discs_fold_into_one_game() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let game = dir.path().join("Final Fantasy VII");
        for disc in 1..=3 {
            touch(&game.join(format!("Final Fantasy VII (Disc {disc}).cue")), b"FILE")?;
            touch(&game.join(format!("Final Fantasy VII (Disc {disc}).bin")), b"x")?;
        }
        touch(
            &game.join("Final Fantasy VII.m3u"),
            b"Final Fantasy VII (Disc 1).cue\nFinal Fantasy VII (Disc 2).cue\nFinal Fantasy VII (Disc 3).cue\n",
        )?;
        touch(&dir.path().join("Crash Bandicoot (Europe).cue"), b"FILE")?;
        touch(&dir.path().join("Crash Bandicoot (Europe).bin"), b"x")?;
        let profile = profile_by_id("duckstation").ok_or("profile")?;
        let scan = scan_folder(dir.path(), profile, None, &[])?;
        assert_eq!(titles(&scan), ["Crash Bandicoot", "Final Fantasy VII"]);
        assert!(scan.games.iter().any(|game| game.file.extension().is_some_and(|ext| ext == "m3u")));
        Ok(())
    }

    #[test]
    fn switch_updates_and_dlc_are_left_out() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        touch(&dir.path().join("Zelda TOTK [0100F2C0115B6000][v0].nsp"), b"x")?;
        touch(&dir.path().join("Zelda TOTK [0100F2C0115B6800][v393216].nsp"), b"x")?;
        touch(&dir.path().join("Mario Kart 8 [0100152000023001].nsp"), b"x")?;
        touch(&dir.path().join("Smash Bros.xci"), b"x")?;
        let profile = profile_by_id("ryujinx").ok_or("profile")?;
        let scan = scan_folder(dir.path(), profile, None, &[])?;
        assert_eq!(titles(&scan), ["Smash Bros", "Zelda TOTK"]);
        Ok(())
    }

    #[test]
    fn ps4_and_ps3_folders_are_one_game_each() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let ps4 = dir.path().join("CUSA00900");
        touch(&ps4.join("eboot.bin"), b"x")?;
        touch(&ps4.join("sce_sys").join("param.sfo"), &build_sfo(&[("CATEGORY", "gd"), ("TITLE", "Bloodborne")]))?;
        touch(&ps4.join("sce_module").join("libc.prx"), b"x")?;
        let patch = dir.path().join("CUSA00900-patch");
        touch(&patch.join("eboot.bin"), b"x")?;
        touch(&patch.join("sce_sys").join("param.sfo"), &build_sfo(&[("CATEGORY", "gp"), ("TITLE", "Bloodborne")]))?;
        let scan = scan_folder(dir.path(), profile_by_id("shadps4").ok_or("profile")?, None, &[])?;
        assert_eq!(titles(&scan), ["Bloodborne"]);
        assert_eq!(scan.games[0].file, ps4.join("eboot.bin"));

        let ps3 = tempfile::tempdir()?;
        let disc = ps3.path().join("Demon's Souls [BLES00932]");
        touch(&disc.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"), b"x")?;
        touch(&disc.join("PS3_GAME").join("PARAM.SFO"), &build_sfo(&[("CATEGORY", "DG"), ("TITLE", "Demon's Souls")]))?;
        let installed = ps3.path().join("dev_hdd0").join("game").join("NPEB00001");
        touch(&installed.join("USRDIR").join("EBOOT.BIN"), b"x")?;
        touch(&installed.join("PARAM.SFO"), &build_sfo(&[("CATEGORY", "HG"), ("TITLE", "Flower")]))?;
        let update = ps3.path().join("dev_hdd0").join("game").join("BLES00932");
        touch(&update.join("USRDIR").join("EBOOT.BIN"), b"x")?;
        touch(&update.join("PARAM.SFO"), &build_sfo(&[("CATEGORY", "GD"), ("TITLE", "Demon's Souls")]))?;
        let scan = scan_folder(ps3.path(), profile_by_id("rpcs3").ok_or("profile")?, None, &[])?;
        assert_eq!(titles(&scan), ["Demon's Souls", "Flower"]);
        Ok(())
    }

    #[test]
    fn a_retroarch_folder_takes_its_system_and_archives() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        touch(&dir.path().join("Super Mario 64 (USA).z64"), b"x")?;
        touch(&dir.path().join("Mario Kart 64 (Europe).zip"), b"x")?;
        touch(&dir.path().join("Pokemon Emerald.gba"), b"x")?;
        let profile = profile_by_id("retroarch").ok_or("profile")?;
        let scan = scan_folder(dir.path(), profile, Some(GameSystem::N64), &[])?;
        assert_eq!(titles(&scan), ["Mario Kart 64", "Super Mario 64"]);
        assert!(scan_folder(&dir.path().join("missing"), profile, None, &[]).is_err());
        Ok(())
    }

    #[test]
    fn an_unknown_emulator_lists_the_files_of_its_folder_console() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        touch(&dir.path().join("Mario Kart 8 Deluxe.xci"), b"x")?;
        touch(&dir.path().join("Zelda.nsp"), b"x")?;
        touch(&dir.path().join("Pokemon Emerald.gba"), b"x")?;
        touch(&dir.path().join("Ocarina of Time.nup"), b"x")?;
        touch(&dir.path().join("Homebrew.zzz"), b"x")?;
        let custom = profile_by_id("custom").ok_or("profile")?;
        let scan = scan_folder(dir.path(), custom, Some(GameSystem::Switch2), &[])?;
        assert_eq!(titles(&scan), ["Mario Kart 8 Deluxe", "Ocarina of Time", "Zelda"]);
        // A file type the folder was given is listed too, under the folder's console.
        let scan = scan_folder(dir.path(), custom, Some(GameSystem::Other), &["zzz".to_owned()])?;
        assert_eq!(titles(&scan), ["Homebrew"]);
        assert!(scan.games.iter().all(|game| game.system == GameSystem::Other));
        Ok(())
    }

    #[test]
    fn generic_file_names_take_the_folder_name() {
        assert_eq!(title_for(Path::new(r"D:\X360\Halo 3 (USA)\default.xex")), "Halo 3");
        assert_eq!(title_for(Path::new(r"D:\PSP\(USA).iso")), "(USA)");
    }
}
