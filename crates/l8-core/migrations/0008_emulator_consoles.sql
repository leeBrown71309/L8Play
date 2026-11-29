-- What the user tells L8Play about emulators and folders it cannot work out by itself.
--   emulators.system           -> the console an emulator L8Play does not recognise emulates (chosen by the user);
--                                 NULL for a known emulator (its profile says), or until the user chooses.
--   emulator_folders.extensions-> extra file types to list in that folder, comma separated, lower case, no dot
--                                 (`nup,nx`): a new dump format, or one only that emulator opens.
ALTER TABLE emulators ADD COLUMN system TEXT;
ALTER TABLE emulator_folders ADD COLUMN extensions TEXT;
