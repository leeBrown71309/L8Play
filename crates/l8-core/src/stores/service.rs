//! Connecting, reading and disconnecting store accounts.
//!
//! Refresh tokens live only in the Windows Credential Manager; the database keeps the account's display
//! name and the last read's outcome. Reading a store adds the games it owns as "not installed" games:
//! nothing is ever removed or renamed, exactly like the owned Steam games.

use std::path::PathBuf;

use crate::artwork::secrets::SecretStore;
use crate::cloud::transport::Transport;
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::library::LibraryRepository;
use crate::stores::api::StoreTokens;
use crate::stores::model::{OwnedTitle, StoreAccountInfo, StoreConnection, StoreId, StoreMode, StoreSyncReport};
use crate::stores::repository::StoreAccountRepository;
use crate::stores::{epic, galaxy, gog};

pub struct StoreAccounts<'a> {
    db: &'a Database,
    secrets: &'a dyn SecretStore,
    transport: &'a dyn Transport,
    galaxy_path: Option<PathBuf>,
}

impl<'a> StoreAccounts<'a> {
    pub fn new(db: &'a Database, secrets: &'a dyn SecretStore, transport: &'a dyn Transport) -> Self {
        Self { db, secrets, transport, galaxy_path: galaxy::database_path() }
    }

    /// Same, with the GOG Galaxy database at a given place (tests) or absent.
    pub fn with_galaxy_path(mut self, path: Option<PathBuf>) -> Self {
        self.galaxy_path = path;
        self
    }

    fn repository(&self) -> StoreAccountRepository<'a> {
        StoreAccountRepository::new(self.db)
    }

    /// Every store's card, in a fixed order.
    pub fn list(&self) -> CoreResult<Vec<StoreAccountInfo>> {
        StoreId::ALL.iter().map(|store| self.info(*store)).collect()
    }

    pub fn info(&self, store: StoreId) -> CoreResult<StoreAccountInfo> {
        let galaxy_available = store == StoreId::Gog && self.galaxy_path.is_some();
        Ok(match self.repository().get(store)? {
            Some(row) => StoreAccountInfo {
                store,
                connection: row.connection,
                mode: Some(row.mode),
                account_name: row.account_name,
                last_sync_at: row.last_sync_at,
                last_sync_count: row.last_sync_count,
                last_error: row.last_error,
                galaxy_available,
            },
            None => StoreAccountInfo {
                store,
                connection: StoreConnection::NotConnected,
                mode: None,
                account_name: None,
                last_sync_at: None,
                last_sync_count: None,
                last_error: None,
                galaxy_available,
            },
        })
    }

    /// Finishes a sign-in: trades the code from the store's page for tokens, keeps the refresh token,
    /// then reads the library. A failed read leaves the account connected, with the reason on its card.
    pub fn connect_with_code(&self, store: StoreId, code: &str) -> CoreResult<StoreSyncReport> {
        let tokens = match store {
            StoreId::Epic => epic::exchange_code(self.transport, code)?,
            StoreId::Gog => gog::exchange_code(self.transport, code)?,
        };
        self.connect_with_tokens(store, tokens)
    }

    /// Finishes any sign-in once the store's tokens are in hand: keeps the refresh token, records the
    /// account, then reads the library.
    pub fn connect_with_tokens(&self, store: StoreId, tokens: StoreTokens) -> CoreResult<StoreSyncReport> {
        self.secrets.set(store.secret_name(), &tokens.refresh_token)?;
        self.repository().save_connected(store, StoreMode::Account, tokens.account_name.as_deref())?;
        tracing::info!(store = store.as_db(), "store account connected");
        Ok(self.sync_recorded(store, StoreMode::Account, Some(tokens)))
    }

    /// Same, from what the user pasted after signing in in their own browser (see each store's
    /// `code_from_pasted`). Anything that holds no code is refused before any request.
    pub fn connect_with_pasted(&self, store: StoreId, pasted: &str) -> CoreResult<StoreSyncReport> {
        let code = match store {
            StoreId::Epic => epic::code_from_pasted(pasted),
            StoreId::Gog => gog::code_from_pasted(pasted),
        };
        let code = code.ok_or_else(|| {
            CoreError::Validation(match store {
                StoreId::Epic => {
                    "no Epic Games code found: copy the authorizationCode value shown after signing in".into()
                }
                StoreId::Gog => "no GOG code found: copy the whole address of the page shown after signing in".into(),
            })
        })?;
        self.connect_with_code(store, &code)
    }

    /// Reads GOG through the local GOG Galaxy database instead of an account.
    pub fn connect_galaxy(&self) -> CoreResult<StoreSyncReport> {
        if self.galaxy_path.is_none() {
            return Err(CoreError::NotFound("GOG Galaxy is not installed on this PC".into()));
        }
        // A previous sign-in is replaced: its token would only go stale.
        self.secrets.delete(StoreId::Gog.secret_name())?;
        self.repository().save_connected(StoreId::Gog, StoreMode::Galaxy, None)?;
        tracing::info!("GOG library linked through GOG Galaxy");
        Ok(self.sync_recorded(StoreId::Gog, StoreMode::Galaxy, None))
    }

    /// Forgets the account. The games it listed stay in the library.
    pub fn disconnect(&self, store: StoreId) -> CoreResult<()> {
        self.secrets.delete(store.secret_name())?;
        self.repository().delete(store)?;
        tracing::info!(store = store.as_db(), "store account disconnected");
        Ok(())
    }

    /// Reads every connected store. Never fails: each store's outcome lands on its card.
    pub fn sync_all(&self) -> StoreSyncReport {
        let mut report = StoreSyncReport::default();
        for store in StoreId::ALL {
            let row = match self.repository().get(store) {
                Ok(Some(row)) => row,
                Ok(None) => continue,
                Err(error) => {
                    tracing::warn!(store = store.as_db(), %error, "the store account could not be read");
                    continue;
                }
            };
            // A refused token needs the user: retrying it on every scan would only fail again.
            if row.connection == StoreConnection::NeedsReauth {
                continue;
            }
            report.added += self.sync_recorded(store, row.mode, None).added;
        }
        report
    }

    /// One store's read, with its outcome recorded on the card.
    fn sync_recorded(&self, store: StoreId, mode: StoreMode, fresh: Option<StoreTokens>) -> StoreSyncReport {
        match self.sync(store, mode, fresh) {
            Ok((listed, added)) => {
                if let Err(error) = self.repository().record_sync(store, listed) {
                    tracing::warn!(%error, "the store read could not be recorded");
                }
                tracing::info!(store = store.as_db(), listed, added, "store library read");
                StoreSyncReport { added }
            }
            Err(error) => {
                let needs_reauth = matches!(error, CoreError::Auth(_));
                tracing::warn!(store = store.as_db(), %error, "store library could not be read");
                if let Err(record) = self.repository().record_failure(store, &error.to_string(), needs_reauth) {
                    tracing::warn!(error = %record, "the store failure could not be recorded");
                }
                StoreSyncReport::default()
            }
        }
    }

    /// Reads the owned games and merges them. Returns (listed, added).
    fn sync(&self, store: StoreId, mode: StoreMode, fresh: Option<StoreTokens>) -> CoreResult<(usize, u32)> {
        let owned = match mode {
            StoreMode::Galaxy => {
                let path = self
                    .galaxy_path
                    .as_deref()
                    .ok_or_else(|| CoreError::NotFound("GOG Galaxy is no longer installed on this PC".into()))?;
                galaxy::read_owned(path)?
            }
            StoreMode::Account => {
                let tokens = match fresh {
                    Some(tokens) => tokens,
                    None => self.refreshed_tokens(store)?,
                };
                self.fetch_owned(store, &tokens.access_token)?
            }
        };
        let added = LibraryRepository::new(self.db).merge_owned(store.platform(), &owned)?;
        Ok((owned.len(), added))
    }

    /// New tokens from the saved refresh token; the rotated refresh token replaces the saved one.
    fn refreshed_tokens(&self, store: StoreId) -> CoreResult<StoreTokens> {
        let saved = self
            .secrets
            .get(store.secret_name())?
            .ok_or_else(|| CoreError::Auth("no saved sign-in: connect the account again".into()))?;
        let tokens = match store {
            StoreId::Epic => epic::refresh(self.transport, &saved)?,
            StoreId::Gog => gog::refresh(self.transport, &saved)?,
        };
        self.secrets.set(store.secret_name(), &tokens.refresh_token)?;
        Ok(tokens)
    }

    fn fetch_owned(&self, store: StoreId, access_token: &str) -> CoreResult<Vec<OwnedTitle>> {
        match store {
            StoreId::Epic => {
                let known = LibraryRepository::new(self.db).titles_by_platform_id(store.platform())?;
                epic::fetch_owned(self.transport, access_token, &known)
            }
            StoreId::Gog => gog::fetch_owned(self.transport, access_token),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artwork::secrets::MemorySecretStore;
    use crate::platforms::Platform;
    use crate::stores::api::fake::FakeTransport;

    const GOG_CODE: &str = "abcDEF123_-abcDEF123_-abcDEF";

    fn gog_transport(token_status: u16) -> FakeTransport {
        FakeTransport::default()
            .route("https://auth.gog.com/token", token_status, r#"{"access_token":"a-1","refresh_token":"r-2"}"#)
            .route("https://embed.gog.com/userData.json", 200, r#"{"username":"player"}"#)
            .route("https://embed.gog.com/user/data/games", 200, r#"{"owned":[1207658924]}"#)
            .route(
                "https://api.gog.com/products",
                200,
                r#"[{"id":1207658924,"title":"The Witcher","game_type":"game"}]"#,
            )
    }

    #[test]
    fn connecting_gog_keeps_the_token_secret_and_lists_owned_games() -> CoreResult<()> {
        let db = Database::open_in_memory()?;
        let secrets = MemorySecretStore::default();
        let transport = gog_transport(200);
        let accounts = StoreAccounts::new(&db, &secrets, &transport).with_galaxy_path(None);

        let report = accounts.connect_with_code(StoreId::Gog, GOG_CODE)?;
        assert_eq!(report.added, 1);
        assert_eq!(secrets.get("gog-refresh-token")?.as_deref(), Some("r-2"));
        let info = accounts.info(StoreId::Gog)?;
        assert_eq!(info.connection, StoreConnection::Connected);
        assert_eq!(info.account_name.as_deref(), Some("player"));
        assert_eq!(info.last_sync_count, Some(1));
        assert!(!info.galaxy_available);

        let games = LibraryRepository::new(&db).list()?;
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].platform, games[0].installed), (Platform::Gog, false));

        // A later scan refreshes the token and adds nothing new.
        assert_eq!(accounts.sync_all().added, 0);
        accounts.disconnect(StoreId::Gog)?;
        assert_eq!(secrets.get("gog-refresh-token")?, None);
        assert_eq!(accounts.info(StoreId::Gog)?.connection, StoreConnection::NotConnected);
        assert_eq!(LibraryRepository::new(&db).list()?.len(), 1, "listed games stay after disconnecting");
        Ok(())
    }

    #[test]
    fn a_refused_token_asks_to_sign_in_again_and_stops_retrying() -> CoreResult<()> {
        let db = Database::open_in_memory()?;
        let secrets = MemorySecretStore::default();
        let accounts_ok = gog_transport(200);
        StoreAccounts::new(&db, &secrets, &accounts_ok)
            .with_galaxy_path(None)
            .connect_with_code(StoreId::Gog, GOG_CODE)?;

        let refused = gog_transport(401);
        let accounts = StoreAccounts::new(&db, &secrets, &refused).with_galaxy_path(None);
        accounts.sync_all();
        let info = accounts.info(StoreId::Gog)?;
        assert_eq!(info.connection, StoreConnection::NeedsReauth);
        assert!(info.last_error.is_some_and(|error| !error.contains("r-2")), "no token in the message");

        let calls = refused.urls().len();
        accounts.sync_all();
        assert_eq!(refused.urls().len(), calls, "a refused sign-in is not retried on every scan");
        Ok(())
    }

    #[test]
    fn galaxy_mode_needs_galaxy_on_this_pc() -> CoreResult<()> {
        let db = Database::open_in_memory()?;
        let secrets = MemorySecretStore::default();
        let transport = FakeTransport::default();
        let accounts = StoreAccounts::new(&db, &secrets, &transport).with_galaxy_path(None);
        assert!(matches!(accounts.connect_galaxy(), Err(CoreError::NotFound(_))));
        assert!(transport.urls().is_empty(), "the local route never touches the network");
        Ok(())
    }
}
