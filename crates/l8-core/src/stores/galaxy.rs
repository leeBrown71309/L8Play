//! GOG games owned by the account signed in to GOG Galaxy, read from Galaxy's local database
//! (`%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db`). No sign-in, no network.
//!
//! The schema is Galaxy's own and undocumented, so the database is opened read-only and every query
//! has a simpler fallback: an unknown layout gives an error, never a wrong library.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::stores::api::clean_title;
use crate::stores::model::OwnedTitle;

const DATABASE_PARTS: [&str; 4] = ["GOG.com", "Galaxy", "storage", "galaxy-2.0.db"];

/// Owned GOG releases (`gog_<product id>`) with their title pieces, add-ons left out when Galaxy says so.
const QUERY_WITHOUT_DLC: &str = "
    SELECT lr.releaseKey, gpt.type, gp.value
    FROM LibraryReleases lr
    JOIN GamePieces gp ON gp.releaseKey = lr.releaseKey
    JOIN GamePieceTypes gpt ON gpt.id = gp.gamePieceTypeId
    LEFT JOIN ReleaseProperties rp ON rp.releaseKey = lr.releaseKey
    WHERE lr.releaseKey LIKE 'gog\\_%' ESCAPE '\\'
      AND gpt.type IN ('originalTitle', 'title')
      AND COALESCE(rp.isDlc, 0) = 0";

/// The same without `ReleaseProperties`, for Galaxy versions that lack it.
const QUERY_ALL: &str = "
    SELECT lr.releaseKey, gpt.type, gp.value
    FROM LibraryReleases lr
    JOIN GamePieces gp ON gp.releaseKey = lr.releaseKey
    JOIN GamePieceTypes gpt ON gpt.id = gp.gamePieceTypeId
    WHERE lr.releaseKey LIKE 'gog\\_%' ESCAPE '\\'
      AND gpt.type IN ('originalTitle', 'title')";

/// Galaxy's database under `%ProgramData%`, when it exists.
pub fn database_path() -> Option<PathBuf> {
    let program_data = std::env::var_os("ProgramData").map(PathBuf::from)?;
    let path = DATABASE_PARTS.iter().fold(program_data, |path, part| path.join(part));
    path.is_file().then_some(path)
}

/// Reads the owned GOG games from a Galaxy database file.
pub fn read_owned(path: &Path) -> CoreResult<Vec<OwnedTitle>> {
    let connection =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .map_err(|error| CoreError::External(format!("the GOG Galaxy database could not be opened: {error}")))?;
    // Galaxy may be writing at the same moment: wait a little instead of failing at once.
    connection.busy_timeout(Duration::from_secs(3))?;
    let rows = query_rows(&connection, QUERY_WITHOUT_DLC).or_else(|error| {
        tracing::info!(%error, "GOG Galaxy has no add-on flags; reading every release");
        query_rows(&connection, QUERY_ALL)
    })?;
    Ok(titles_from_rows(rows))
}

fn query_rows(connection: &Connection, sql: &str) -> CoreResult<Vec<(String, String, String)>> {
    let mut statement = connection
        .prepare(sql)
        .map_err(|error| CoreError::External(format!("the GOG Galaxy database has an unknown layout: {error}")))?;
    let rows =
        statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// One title per product: the store's `originalTitle`, or the `title` piece when that is all there is.
fn titles_from_rows(rows: Vec<(String, String, String)>) -> Vec<OwnedTitle> {
    let mut originals = Vec::new();
    let mut fallbacks = Vec::new();
    for (release_key, kind, value) in rows {
        let Some(id) =
            release_key.strip_prefix("gog_").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        // Pieces are JSON objects: `{"title":"The Witcher"}`.
        let title = serde_json::from_str::<Value>(&value)
            .ok()
            .and_then(|json| json.get("title").and_then(Value::as_str).and_then(clean_title));
        let Some(title) = title else { continue };
        let game = OwnedTitle { platform_game_id: id.to_owned(), title };
        if kind == "originalTitle" { originals.push(game) } else { fallbacks.push(game) }
    }
    let mut seen = HashSet::new();
    originals.into_iter().chain(fallbacks).filter(|game| seen.insert(game.platform_game_id.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn galaxy_database(path: &Path, with_properties: bool) -> rusqlite::Result<()> {
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE LibraryReleases (userId INTEGER, releaseKey TEXT);
             CREATE TABLE GamePieceTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, userId INTEGER, value TEXT);
             INSERT INTO GamePieceTypes VALUES (1, 'originalTitle'), (2, 'title'), (3, 'meta');
             INSERT INTO LibraryReleases VALUES (7, 'gog_1207658924'), (7, 'gog_1207664643'), (7, 'steam_814380'),
                                                (7, 'gog_2000');
             INSERT INTO GamePieces VALUES
                ('gog_1207658924', 1, 7, '{\"title\":\"The Witcher\"}'),
                ('gog_1207658924', 2, 7, '{\"title\":\"Witcher (my name)\"}'),
                ('gog_1207664643', 1, 7, '{\"title\":\"The Witcher: Bonus\"}'),
                ('steam_814380', 1, 7, '{\"title\":\"Sekiro\"}'),
                ('gog_2000', 2, 7, '{\"title\":\"Only A Title\"}'),
                ('gog_2000', 3, 7, '{\"genres\":[]}');",
        )?;
        if with_properties {
            connection.execute_batch(
                "CREATE TABLE ReleaseProperties (releaseKey TEXT, isDlc INTEGER, isVisibleInLibrary INTEGER);
                 INSERT INTO ReleaseProperties VALUES ('gog_1207664643', 1, 1), ('gog_1207658924', 0, 1);",
            )?;
        }
        Ok(())
    }

    #[test]
    fn owned_gog_games_are_read_and_add_ons_skipped() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("galaxy-2.0.db");
        galaxy_database(&path, true)?;
        let owned = read_owned(&path)?;
        let titles: Vec<(&str, &str)> =
            owned.iter().map(|game| (game.platform_game_id.as_str(), game.title.as_str())).collect();
        assert_eq!(titles, vec![("1207658924", "The Witcher"), ("2000", "Only A Title")]);
        Ok(())
    }

    #[test]
    fn an_older_layout_without_add_on_flags_still_reads() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("galaxy-2.0.db");
        galaxy_database(&path, false)?;
        assert_eq!(read_owned(&path)?.len(), 3, "without flags the add-on cannot be told apart");
        Ok(())
    }

    #[test]
    fn an_unknown_database_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("galaxy-2.0.db");
        Connection::open(&path)?.execute_batch("CREATE TABLE Other (x INTEGER);")?;
        assert!(matches!(read_owned(&path), Err(CoreError::External(_))));
        Ok(())
    }
}
