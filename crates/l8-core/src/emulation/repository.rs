//! Emulators, their game folders, and the scan that turns those folders into library games.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use crate::clock::now_rfc3339;
use crate::db::Database;
use crate::emulation::model::{EmulatorFolderAdded, EmulatorFolderInfo, EmulatorInfo};
use crate::emulation::profiles::{CUSTOM_PROFILE, EmulatorProfile, profile_by_id, recognise};
use crate::emulation::rom_scan::scan_folder;
use crate::emulation::systems::{GameSystem, normalize_extensions};
use crate::error::{CoreError, CoreResult};
use crate::library::paths::{dunce_canonicalize, path_key};
use crate::library::{LibraryRepository, MergeCounts};
use crate::platforms::{DiscoveredGame, Discovery, Platform};

/// One folder to scan, with what is needed to read it.
#[derive(Debug, Clone)]
struct FolderSetup {
    folder_id: i64,
    emulator_id: i64,
    profile: &'static EmulatorProfile,
    path: PathBuf,
    system: Option<GameSystem>,
    /// File types the folder was given on top of its system's.
    extensions: Vec<String>,
}

/// Outcome of scanning every emulator folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmulatedScan {
    pub counts: MergeCounts,
    pub found: u32,
    pub warnings: Vec<String>,
}

pub struct EmulatorRepository<'db> {
    db: &'db Database,
}

impl<'db> EmulatorRepository<'db> {
    pub fn new(db: &'db Database) -> Self {
        Self { db }
    }

    /// Adds an emulator by its executable. One L8Play does not recognise is added too, with the custom
    /// profile. Adding the same executable again returns it unchanged.
    pub fn add_emulator(&self, executable: &Path) -> CoreResult<EmulatorInfo> {
        let is_exe = executable.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        if !is_exe || !executable.is_file() {
            return Err(CoreError::Validation("choose the emulator's .exe file".into()));
        }
        let executable = dunce_canonicalize(executable);
        let profile = recognise(&executable).unwrap_or(&CUSTOM_PROFILE);
        let connection = self.db.connection()?;
        let path = executable.to_string_lossy().to_string();
        connection.execute(
            "INSERT INTO emulators (profile, executable_path, added_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(executable_path) DO NOTHING",
            params![profile.id, path, now_rfc3339()],
        )?;
        let id: i64 =
            connection.query_row("SELECT id FROM emulators WHERE executable_path = ?1", [&path], |row| row.get(0))?;
        // The connection is one shared lock: release it before `info` takes it again.
        drop(connection);
        tracing::info!(emulator_id = id, profile = profile.id, "emulator added");
        self.info(id)
    }

    /// Removes an emulator and its folders. Its games without snapshots leave the library; the others
    /// stay (as not installed) so their saves are kept. Returns the deleted game ids (their art goes too).
    pub fn remove_emulator(&self, emulator_id: i64) -> CoreResult<Vec<i64>> {
        let mut connection = self.db.connection()?;
        let tx = connection.transaction()?;
        let deleted = delete_games_where(&tx, "eg.emulator_id = ?1", emulator_id)?;
        mark_not_installed_where(&tx, "eg.emulator_id = ?1", emulator_id)?;
        let removed = tx.execute("DELETE FROM emulators WHERE id = ?1", [emulator_id])?;
        if removed == 0 {
            return Err(CoreError::NotFound(format!("emulator {emulator_id}")));
        }
        tx.commit()?;
        tracing::info!(emulator_id, deleted = deleted.len(), "emulator removed");
        Ok(deleted)
    }

    /// Adds a game folder to an emulator. `system` is required when the emulator needs one per folder
    /// (RetroArch) and must be one it runs; an unknown emulator's folders take the console the user gave it.
    /// `extensions` adds file types to look for (a new dump format). The folder is scanned right away.
    pub fn add_folder(
        &self,
        emulator_id: i64,
        folder: &Path,
        system: Option<GameSystem>,
        extensions: &[String],
    ) -> CoreResult<EmulatorFolderAdded> {
        if !folder.is_dir() {
            return Err(CoreError::Validation(format!("{} is not an available folder", folder.display())));
        }
        let extensions = normalize_extensions(extensions).map_err(CoreError::Validation)?;
        let info = self.info(emulator_id)?;
        let profile = profile_by_id(&info.profile).ok_or_else(|| CoreError::NotFound(info.profile.clone()))?;
        // The console whose file types the folder holds, and what is stored for the folder itself.
        let (effective, stored) = if profile.is_recognised() {
            match system {
                Some(system) if !profile.systems.contains(&system) => {
                    return Err(CoreError::Validation(format!("{} does not run {}", profile.name, system.as_db_id())));
                }
                None if profile.needs_system() => {
                    return Err(CoreError::Validation("choose which system this folder holds".into()));
                }
                _ => (system.or_else(|| profile.systems.first().copied()), system),
            }
        } else {
            let console =
                info.systems.first().copied().ok_or_else(|| {
                    CoreError::Validation(format!("choose which console {} emulates first", info.name))
                })?;
            (Some(console), None)
        };
        let folder_games = matches!(effective, Some(GameSystem::Ps3 | GameSystem::Ps4));
        if effective.is_some_and(|system| system.extensions().is_empty()) && extensions.is_empty() && !folder_games {
            return Err(CoreError::Validation("list the file types of this folder's games (like nup or iso)".into()));
        }
        let folder = dunce_canonicalize(folder);
        let folder_text = folder.to_string_lossy().to_string();
        let stored_extensions = (!extensions.is_empty()).then(|| extensions.join(","));
        let connection = self.db.connection()?;
        connection.execute(
            "INSERT INTO emulator_folders (emulator_id, path, system, extensions, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(emulator_id, path) DO UPDATE SET system = excluded.system, extensions = excluded.extensions",
            params![emulator_id, folder_text, stored.map(GameSystem::as_db_id), stored_extensions, now_rfc3339()],
        )?;
        let folder_id: i64 = connection.query_row(
            "SELECT id FROM emulator_folders WHERE emulator_id = ?1 AND path = ?2",
            params![emulator_id, folder_text],
            |row| row.get(0),
        )?;
        drop(connection);
        let scan = self.scan()?;
        let found: u32 = self.db.connection()?.query_row(
            "SELECT COUNT(*) FROM emulated_games WHERE folder_id = ?1",
            [folder_id],
            |row| row.get(0),
        )?;
        Ok(EmulatorFolderAdded { emulator: self.info(emulator_id)?, found, added: scan.counts.added })
    }

    /// Removes a game folder: its games without snapshots leave the library, the others stay as not
    /// installed. Returns the deleted game ids.
    pub fn remove_folder(&self, folder_id: i64) -> CoreResult<Vec<i64>> {
        let mut connection = self.db.connection()?;
        let tx = connection.transaction()?;
        let deleted = delete_games_where(&tx, "eg.folder_id = ?1", folder_id)?;
        mark_not_installed_where(&tx, "eg.folder_id = ?1", folder_id)?;
        let removed = tx.execute("DELETE FROM emulator_folders WHERE id = ?1", [folder_id])?;
        if removed == 0 {
            return Err(CoreError::NotFound(format!("emulator folder {folder_id}")));
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// Says which console an emulator L8Play does not recognise emulates. Its folders follow (their games
    /// are listed again with that console's file types). Refused for a known emulator: its profile says.
    pub fn set_emulator_system(&self, emulator_id: i64, system: GameSystem) -> CoreResult<EmulatorInfo> {
        let info = self.info(emulator_id)?;
        if info.recognised {
            return Err(CoreError::Validation(format!("{} is a known emulator: its consoles are fixed", info.name)));
        }
        {
            let mut connection = self.db.connection()?;
            let tx = connection.transaction()?;
            tx.execute("UPDATE emulators SET system = ?2 WHERE id = ?1", params![emulator_id, system.as_db_id()])?;
            tx.execute("UPDATE emulator_folders SET system = NULL WHERE emulator_id = ?1", [emulator_id])?;
            tx.commit()?;
        }
        if !info.folders.is_empty() {
            self.scan()?;
        }
        self.info(emulator_id)
    }

    pub fn list(&self) -> CoreResult<Vec<EmulatorInfo>> {
        let ids: Vec<i64> = {
            let connection = self.db.connection()?;
            let mut statement = connection.prepare("SELECT id FROM emulators ORDER BY added_at, id")?;
            statement.query_map([], |row| row.get(0))?.collect::<Result<_, _>>()?
        };
        ids.into_iter().map(|id| self.info(id)).collect()
    }

    pub fn info(&self, emulator_id: i64) -> CoreResult<EmulatorInfo> {
        let connection = self.db.connection()?;
        let (profile_id, executable_path, chosen): (String, String, Option<String>) = connection
            .query_row("SELECT profile, executable_path, system FROM emulators WHERE id = ?1", [emulator_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("emulator {emulator_id}")))?;
        let profile = profile_by_id(&profile_id);
        let executable = PathBuf::from(&executable_path);
        let mut statement = connection.prepare(
            "SELECT f.id, f.path, f.system,
                    (SELECT COUNT(*) FROM emulated_games eg JOIN games g ON g.id = eg.game_id
                     WHERE eg.folder_id = f.id AND g.is_hidden = 0),
                    f.extensions
             FROM emulator_folders f WHERE f.emulator_id = ?1 ORDER BY f.path",
        )?;
        let folders = statement
            .query_map([emulator_id], |row| {
                let path: String = row.get(1)?;
                Ok(EmulatorFolderInfo {
                    id: row.get(0)?,
                    available: Path::new(&path).is_dir(),
                    path,
                    system: row.get::<_, Option<String>>(2)?.as_deref().and_then(GameSystem::from_db_id),
                    game_count: row.get(3)?,
                    extensions: split_extensions(row.get::<_, Option<String>>(4)?.as_deref()),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let game_count = folders.iter().map(|folder| folder.game_count).sum();
        Ok(EmulatorInfo {
            id: emulator_id,
            name: match profile {
                Some(profile) if profile.is_recognised() => profile.name.to_owned(),
                _ => name_from_executable(&executable),
            },
            recognised: profile.is_some_and(EmulatorProfile::is_recognised),
            systems: match profile {
                Some(profile) if profile.is_recognised() => profile.available_systems(&executable),
                // An unknown emulator runs the console the user chose (none until then).
                _ => chosen.as_deref().and_then(GameSystem::from_db_id).into_iter().collect(),
            },
            needs_system: profile.is_some_and(EmulatorProfile::needs_system),
            profile: profile_id,
            available: executable.is_file(),
            executable_path,
            folders,
            game_count,
        })
    }

    /// Reads every emulator folder and merges the games into the library. A folder that cannot be read
    /// only adds a warning; its games are then marked not installed, like a launcher's removed games.
    /// `None` when no emulator was added.
    pub fn scan(&self) -> CoreResult<EmulatedScan> {
        let setups = self.folder_setups()?;
        let mut discovery = Discovery::default();
        let mut links: Vec<(String, i64, i64, GameSystem)> = Vec::new();
        let mut seen = HashSet::new();
        for setup in &setups {
            match scan_folder(&setup.path, setup.profile, setup.system, &setup.extensions) {
                Ok(scan) => {
                    discovery.warnings.extend(scan.warnings);
                    for game in scan.games {
                        let key = path_key(&game.file);
                        // The same file in two emulators' folders is one game: the first folder starts it.
                        if !seen.insert(key.clone()) {
                            continue;
                        }
                        links.push((key.clone(), setup.emulator_id, setup.folder_id, game.system));
                        discovery.games.push(DiscoveredGame {
                            platform_game_id: key,
                            title: game.title,
                            install_path: game.folder,
                            executable_path: Some(game.file),
                            size_bytes: game.size_bytes,
                            last_played_at: None,
                            playtime_seconds: None,
                        });
                    }
                }
                Err(error) => discovery.warnings.push(error.to_string()),
            }
        }
        let counts = LibraryRepository::new(self.db).merge_discovery(Platform::Emulated, &discovery)?;
        let mut connection = self.db.connection()?;
        let tx = connection.transaction()?;
        for (key, emulator_id, folder_id, system) in &links {
            tx.execute(
                "INSERT INTO emulated_games (game_id, emulator_id, folder_id, system)
                 SELECT id, ?2, ?3, ?4 FROM games WHERE platform_id = 'emulated' AND platform_game_id = ?1
                 ON CONFLICT(game_id) DO UPDATE SET
                    emulator_id = excluded.emulator_id, folder_id = excluded.folder_id, system = excluded.system",
                params![key, emulator_id, folder_id, system.as_db_id()],
            )?;
        }
        tx.commit()?;
        let found = u32::try_from(discovery.games.len()).unwrap_or(u32::MAX);
        tracing::info!(found, added = counts.added, uninstalled = counts.uninstalled, "emulated games scanned");
        Ok(EmulatedScan { counts, found, warnings: discovery.warnings })
    }

    /// `true` once at least one emulator was added (otherwise the scan has nothing to report).
    pub fn has_emulators(&self) -> CoreResult<bool> {
        Ok(self.db.connection()?.query_row("SELECT EXISTS(SELECT 1 FROM emulators)", [], |row| row.get(0))?)
    }

    fn folder_setups(&self) -> CoreResult<Vec<FolderSetup>> {
        let connection = self.db.connection()?;
        let mut statement = connection.prepare(
            "SELECT f.id, e.id, e.profile, f.path, COALESCE(f.system, e.system), f.extensions
             FROM emulator_folders f JOIN emulators e ON e.id = f.emulator_id ORDER BY e.added_at, e.id, f.id",
        )?;
        type Row = (i64, i64, String, String, Option<String>, Option<String>);
        let rows: Vec<Row> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(folder_id, emulator_id, profile, path, system, extensions)| {
                let Some(profile) = profile_by_id(&profile) else {
                    tracing::warn!(profile, "emulator profile unknown to this version; its folders are skipped");
                    return None;
                };
                Some(FolderSetup {
                    folder_id,
                    emulator_id,
                    profile,
                    path: PathBuf::from(path),
                    system: system.as_deref().and_then(GameSystem::from_db_id),
                    extensions: split_extensions(extensions.as_deref()),
                })
            })
            .collect())
    }
}

/// `"nup,nx"` → `["nup", "nx"]`.
fn split_extensions(stored: Option<&str>) -> Vec<String> {
    stored.map(|text| text.split(',').filter(|ext| !ext.is_empty()).map(str::to_owned).collect()).unwrap_or_default()
}

/// An unknown emulator's name: its program's name without the extension (`fritchie.exe` → `Fritchie`).
fn name_from_executable(executable: &Path) -> String {
    let stem = executable.file_stem().map(|stem| stem.to_string_lossy().to_string()).unwrap_or_default();
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Emulator".to_owned(),
    }
}

/// Deletes the emulated games matching `condition` (on `emulated_games eg`) that have no snapshot or sync
/// conflict: nothing of the user's would be lost. Returns their ids.
fn delete_games_where(tx: &Connection, condition: &'static str, id: i64) -> CoreResult<Vec<i64>> {
    let mut statement = tx.prepare(&format!(
        "SELECT eg.game_id FROM emulated_games eg WHERE {condition}
           AND NOT EXISTS (SELECT 1 FROM snapshots s WHERE s.game_id = eg.game_id)
           AND NOT EXISTS (SELECT 1 FROM sync_conflicts c WHERE c.game_id = eg.game_id)"
    ))?;
    let ids: Vec<i64> = statement.query_map([id], |row| row.get(0))?.collect::<Result<_, _>>()?;
    for game_id in &ids {
        tx.execute("DELETE FROM games WHERE id = ?1", [game_id])?;
    }
    Ok(ids)
}

/// The kept games (those with saves) of a removed folder or emulator can no longer start.
fn mark_not_installed_where(tx: &Connection, condition: &'static str, id: i64) -> CoreResult<()> {
    tx.execute(
        &format!(
            "UPDATE installations SET is_installed = 0
             WHERE game_id IN (SELECT eg.game_id FROM emulated_games eg WHERE {condition})"
        ),
        [id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, b"x")
    }

    #[test]
    fn a_folder_lists_its_games_and_removing_it_takes_them_out() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("PPSSPP").join("PPSSPPWindows64.exe");
        touch(&exe)?;
        let games = dir.path().join("PSP");
        touch(&games.join("Monster Hunter Freedom Unite (Europe).iso"))?;
        touch(&games.join("Need for Speed - Most Wanted 5-1-0 (USA).cso"))?;

        let db = Database::open_in_memory()?;
        let repository = EmulatorRepository::new(&db);
        assert!(repository.add_emulator(&dir.path().join("notes.txt")).is_err());
        let unknown = dir.path().join("Fritchie").join("fritchie.exe");
        touch(&unknown)?;
        let custom = repository.add_emulator(&unknown)?;
        assert_eq!((custom.name.as_str(), custom.recognised, custom.systems.len()), ("Fritchie", false, 0));
        assert!(repository.add_folder(custom.id, &games, None, &[]).is_err(), "its console comes first");
        let custom = repository.set_emulator_system(custom.id, GameSystem::Psp)?;
        assert_eq!(custom.systems, [GameSystem::Psp]);
        assert!(repository.set_emulator_system(repository.add_emulator(&exe)?.id, GameSystem::Ps2).is_err());
        assert_eq!(repository.add_folder(custom.id, &games, None, &[])?.found, 2);
        repository.remove_emulator(custom.id)?;
        let emulator = repository.add_emulator(&exe)?;
        assert_eq!((emulator.profile.as_str(), emulator.name.as_str()), ("ppsspp", "PPSSPP"));
        assert_eq!(repository.add_emulator(&exe)?.id, emulator.id, "adding it again changes nothing");

        let added = repository.add_folder(emulator.id, &games, None, &[])?;
        assert_eq!((added.found, added.added, added.emulator.game_count), (2, 2, 2));
        let library = LibraryRepository::new(&db);
        let listed = library.list()?;
        assert!(listed.iter().all(|game| game.platform == Platform::Emulated && game.system == Some(GameSystem::Psp)));
        let target = library.launch_target(listed[0].id)?;
        let launch = target.emulation.ok_or("no emulation")?;
        assert_eq!(launch.emulator.map(|(profile, _)| profile).as_deref(), Some("ppsspp"));
        assert!(library.watched_games()?.is_empty(), "followed by process, not by folder");

        // A rescan finds the same games; a missing file is marked not installed.
        std::fs::remove_file(games.join("Need for Speed - Most Wanted 5-1-0 (USA).cso"))?;
        let scan = repository.scan()?;
        assert_eq!((scan.found, scan.counts.added, scan.counts.uninstalled), (1, 0, 1));

        let folder_id = added.emulator.folders[0].id;
        assert_eq!(repository.remove_folder(folder_id)?.len(), 2);
        assert!(library.list()?.is_empty());
        repository.remove_emulator(emulator.id)?;
        assert!(repository.list()?.is_empty());
        Ok(())
    }

    #[test]
    fn a_retroarch_folder_needs_a_system_it_can_run() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("retroarch.exe");
        touch(&exe)?;
        std::fs::create_dir_all(dir.path().join("roms"))?;
        let db = Database::open_in_memory()?;
        let repository = EmulatorRepository::new(&db);
        let emulator = repository.add_emulator(&exe)?;
        assert!(emulator.needs_system && emulator.systems.is_empty(), "no core installed yet");
        assert!(repository.add_folder(emulator.id, &dir.path().join("roms"), None, &[]).is_err());
        assert!(repository.add_folder(emulator.id, &dir.path().join("roms"), Some(GameSystem::Ps4), &[]).is_err());
        assert!(repository.add_folder(emulator.id, &dir.path().join("roms"), Some(GameSystem::N64), &[]).is_ok());
        Ok(())
    }
}
