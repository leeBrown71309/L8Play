//! SQLite access for the `store_accounts` table (no secret is ever stored here).

use rusqlite::{OptionalExtension, params};

use crate::clock::now_rfc3339;
use crate::db::Database;
use crate::error::CoreResult;
use crate::stores::model::{StoreConnection, StoreId, StoreMode};

/// A stored row, without the GOG Galaxy availability (that comes from the disk, not the database).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreAccountRow {
    pub mode: StoreMode,
    pub account_name: Option<String>,
    pub connection: StoreConnection,
    pub last_sync_at: Option<String>,
    pub last_sync_count: Option<u32>,
    pub last_error: Option<String>,
}

/// Longest error text kept for the Settings card.
const MAX_ERROR_CHARS: usize = 300;

pub struct StoreAccountRepository<'db> {
    db: &'db Database,
}

impl<'db> StoreAccountRepository<'db> {
    pub fn new(db: &'db Database) -> Self {
        Self { db }
    }

    pub fn get(&self, store: StoreId) -> CoreResult<Option<StoreAccountRow>> {
        let row = self
            .db
            .connection()?
            .query_row(
                "SELECT mode, account_name, status, last_sync_at, last_sync_count, last_error
                 FROM store_accounts WHERE store = ?1",
                [store.as_db()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(mode, account_name, status, last_sync_at, count, last_error)| StoreAccountRow {
            mode: StoreMode::from_db(&mode).unwrap_or(StoreMode::Account),
            account_name,
            connection: if status == "needs_reauth" {
                StoreConnection::NeedsReauth
            } else {
                StoreConnection::Connected
            },
            last_sync_at,
            last_sync_count: count.and_then(|value| u32::try_from(value).ok()),
            last_error,
        }))
    }

    /// Records a fresh connection (replacing any previous one for the store).
    pub fn save_connected(&self, store: StoreId, mode: StoreMode, account_name: Option<&str>) -> CoreResult<()> {
        self.db.connection()?.execute(
            "INSERT INTO store_accounts (store, mode, account_name, status, connected_at)
             VALUES (?1, ?2, ?3, 'connected', ?4)
             ON CONFLICT(store) DO UPDATE SET mode = excluded.mode, account_name = excluded.account_name,
                status = 'connected', connected_at = excluded.connected_at, last_error = NULL",
            params![store.as_db(), mode.as_db(), account_name, now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn record_sync(&self, store: StoreId, count: usize) -> CoreResult<()> {
        self.db.connection()?.execute(
            "UPDATE store_accounts SET status = 'connected', last_sync_at = ?2, last_sync_count = ?3, last_error = NULL
             WHERE store = ?1",
            params![store.as_db(), now_rfc3339(), i64::try_from(count).unwrap_or(i64::MAX)],
        )?;
        Ok(())
    }

    /// Keeps the reason of a failed read; `needs_reauth` when the store refused the saved token.
    pub fn record_failure(&self, store: StoreId, message: &str, needs_reauth: bool) -> CoreResult<()> {
        let message: String = message.chars().take(MAX_ERROR_CHARS).collect();
        self.db.connection()?.execute(
            "UPDATE store_accounts SET last_error = ?2,
                status = CASE WHEN ?3 THEN 'needs_reauth' ELSE status END
             WHERE store = ?1",
            params![store.as_db(), message, needs_reauth],
        )?;
        Ok(())
    }

    pub fn delete(&self, store: StoreId) -> CoreResult<()> {
        self.db.connection()?.execute("DELETE FROM store_accounts WHERE store = ?1", [store.as_db()])?;
        Ok(())
    }
}
