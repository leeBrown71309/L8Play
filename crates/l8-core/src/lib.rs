//! L8Play core: all business logic, independent of Tauri so it can be tested with `cargo test`.
//!
//! - Phase 1: persistence (SQLite + migrations), settings, log redaction.
//! - Phase 2: library discovery (Steam, Epic, standalone), launching, play sessions.
//! - Phase 3: save detection (Ludusavi sidecar) and the snapshot engine.
//! - Phase 4: artwork (SteamGridDB, local cache, manual overrides) and metadata editing.
//! - Store accounts: owned Epic Games and GOG libraries (sign-in on the store's page, or GOG Galaxy).
//! - Emulated games: game files in the user's folders, started straight through their emulator.

pub mod artwork;
pub mod clock;
pub mod cloud;
pub mod db;
pub mod emulation;
pub mod error;
pub mod launcher;
pub mod library;
pub mod platforms;
pub mod redact;
pub mod saves;
pub mod settings;
pub mod snapshots;
pub mod stores;

pub use error::{CoreError, CoreResult};
