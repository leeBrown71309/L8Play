-- Store accounts (Epic Games, GOG): how each store's owned library is read.
--   mode            -> 'account': signed in on the store's own page; the refresh token lives in the Windows
--                      Credential Manager (entry `L8Play` / `<store>-refresh-token`), never here.
--                      'galaxy': GOG only, the owned games are read from the local GOG Galaxy database.
--   account_name    -> the store's display name, shown in Settings (not a secret).
--   status          -> 'connected', or 'needs_reauth' when the store refused the saved token.
--   last_sync_*     -> what the last owned-library read found, for the Settings card.
CREATE TABLE store_accounts (
  store            TEXT PRIMARY KEY CHECK (store IN ('epic', 'gog')),
  mode             TEXT NOT NULL CHECK (mode IN ('account', 'galaxy')),
  account_name     TEXT,
  status           TEXT NOT NULL CHECK (status IN ('connected', 'needs_reauth')),
  connected_at     TEXT NOT NULL,
  last_sync_at     TEXT,
  last_sync_count  INTEGER,
  last_error       TEXT,
  CHECK (mode = 'account' OR store = 'gog')
);
