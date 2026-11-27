//! Store account types shared with the frontend (exported to TypeScript).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::platforms::Platform;

/// A store whose owned library can be read through an account (Steam has its own API-key route).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum StoreId {
    Epic,
    Gog,
}

impl StoreId {
    pub const ALL: [Self; 2] = [Self::Epic, Self::Gog];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::Epic => "epic",
            Self::Gog => "gog",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "epic" => Some(Self::Epic),
            "gog" => Some(Self::Gog),
            _ => None,
        }
    }

    /// The library platform the store's games belong to.
    pub fn platform(self) -> Platform {
        match self {
            Self::Epic => Platform::Epic,
            Self::Gog => Platform::Gog,
        }
    }

    /// Credential Manager entry holding the store's refresh token.
    pub fn secret_name(self) -> &'static str {
        match self {
            Self::Epic => "epic-refresh-token",
            Self::Gog => "gog-refresh-token",
        }
    }
}

/// How a connected store's library is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreMode {
    /// Signed in on the store's own page; a refresh token is kept in the Credential Manager.
    Account,
    /// GOG only: read from the local GOG Galaxy database, no sign-in.
    Galaxy,
}

impl StoreMode {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Galaxy => "galaxy",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "account" => Some(Self::Account),
            "galaxy" => Some(Self::Galaxy),
            _ => None,
        }
    }
}

/// Where a store account stands, for its Settings card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreConnection {
    NotConnected,
    Connected,
    /// The store refused the saved token (expired or revoked): sign in again.
    NeedsReauth,
}

/// One store's card in Settings › Game libraries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StoreAccountInfo {
    pub store: StoreId,
    pub connection: StoreConnection,
    pub mode: Option<StoreMode>,
    pub account_name: Option<String>,
    pub last_sync_at: Option<String>,
    /// Owned games listed by the last read.
    pub last_sync_count: Option<u32>,
    /// Why the last read failed, when it did (never contains a token).
    pub last_error: Option<String>,
    /// GOG only: the GOG Galaxy database exists on this PC, so the library can be read without signing in.
    pub galaxy_available: bool,
}

/// One owned game from a store, before it is merged into the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTitle {
    /// Epic AppName or GOG product id: the same ids the local launcher scans use.
    pub platform_game_id: String,
    pub title: String,
}

/// Result of reading the connected stores, added to the scan report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StoreSyncReport {
    /// Games created by this pass (owned but never seen before).
    pub added: u32,
}
