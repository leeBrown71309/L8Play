-- Emulated games: the user adds an emulator once, then the folders holding their game files. Every game file
-- found becomes a library game ('emulated' platform) that L8Play starts through that emulator.
--   emulators.profile      -> the known emulator it was recognised as ('ppsspp', 'retroarch', …): the profile
--                             gives its systems, the game file types and how to start one game directly.
--   emulator_folders.system-> the system a folder holds, for emulators that run several (RetroArch picks its
--                             core from it); NULL = worked out from each file's type.
--   emulated_games         -> which emulator, folder and system a game comes from. The game's file is its
--                             installation's executable_path; games.platform_game_id is that file's path key.
-- SQLite cannot widen a CHECK constraint in place, so `platforms` and `installations` are rebuilt (as in 0003).
PRAGMA defer_foreign_keys = ON;

CREATE TEMP TABLE platforms_kept AS SELECT id, display_name FROM platforms;
DROP TABLE platforms;
CREATE TABLE platforms (
  id            TEXT PRIMARY KEY CHECK (id IN ('steam', 'epic', 'xbox', 'gog', 'standalone', 'emulated')),
  display_name  TEXT NOT NULL
);
INSERT INTO platforms (id, display_name) SELECT id, display_name FROM platforms_kept;
DROP TABLE platforms_kept;
INSERT INTO platforms (id, display_name) VALUES ('emulated', 'Emulated');

CREATE TABLE installations_new (
  id               INTEGER PRIMARY KEY,
  game_id          INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  library_root_id  INTEGER REFERENCES library_roots(id) ON DELETE SET NULL,
  install_path     TEXT NOT NULL,
  executable_path  TEXT,
  launch_uri       TEXT,
  launch_args      TEXT,
  size_bytes       INTEGER,
  is_installed     INTEGER NOT NULL DEFAULT 1,
  source           TEXT NOT NULL CHECK (source IN ('steam_manifest', 'epic_manifest', 'xbox_manifest', 'gog_registry', 'manual', 'emulator_folder')),
  detected_at      TEXT NOT NULL,
  UNIQUE (game_id, install_path)
);
INSERT INTO installations_new
  (id, game_id, library_root_id, install_path, executable_path, launch_uri, launch_args, size_bytes, is_installed, source, detected_at)
  SELECT id, game_id, library_root_id, install_path, executable_path, launch_uri, launch_args, size_bytes, is_installed, source, detected_at
  FROM installations;
DROP TABLE installations;
ALTER TABLE installations_new RENAME TO installations;

CREATE TABLE emulators (
  id               INTEGER PRIMARY KEY,
  profile          TEXT NOT NULL,
  executable_path  TEXT NOT NULL UNIQUE COLLATE NOCASE,
  added_at         TEXT NOT NULL
);

CREATE TABLE emulator_folders (
  id           INTEGER PRIMARY KEY,
  emulator_id  INTEGER NOT NULL REFERENCES emulators(id) ON DELETE CASCADE,
  path         TEXT NOT NULL,
  system       TEXT,
  added_at     TEXT NOT NULL,
  UNIQUE (emulator_id, path)
);

CREATE TABLE emulated_games (
  game_id      INTEGER PRIMARY KEY REFERENCES games(id) ON DELETE CASCADE,
  emulator_id  INTEGER REFERENCES emulators(id) ON DELETE SET NULL,
  folder_id    INTEGER REFERENCES emulator_folders(id) ON DELETE SET NULL,
  system       TEXT NOT NULL
);
CREATE INDEX idx_emulated_games_emulator ON emulated_games(emulator_id);
CREATE INDEX idx_emulated_games_folder ON emulated_games(folder_id);
