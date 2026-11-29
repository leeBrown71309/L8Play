//! Store accounts: the games an Epic Games or GOG account owns, listed as "not installed" games.
//!
//! - `epic`, `gog`: sign-in on the store's own page (the code it shows is traded for tokens), token
//!   refresh and the owned library. Both flows are the ones the stores' own launchers use; they are
//!   unofficial for third parties and may break, so every failure is reported, never fatal.
//! - `epic_device`: Epic sign-in without copying a code (device flow: confirm on epicgames.com/activate).
//! - `galaxy`: GOG's owned games from the local GOG Galaxy database, without signing in.
//! - `service`: connect, read and disconnect, with refresh tokens in the Windows Credential Manager.
//!
//! The user's password never reaches L8Play: they type it on the store's page.

mod api;
pub mod epic;
pub mod epic_device;
pub mod galaxy;
pub mod gog;
mod model;
mod repository;
mod service;

pub use api::StoreTokens;
pub use model::{OwnedTitle, StoreAccountInfo, StoreConnection, StoreId, StoreMode, StoreSyncReport};
pub use service::StoreAccounts;
