import { useLingui } from "@lingui/react/macro";
import { open as openFilePicker } from "@tauri-apps/plugin-dialog";
import { useState } from "react";

import { PageHeader } from "@/components/ds/page-blocks";
import { StatusBadge } from "@/components/ds/status-badge";
import { notify } from "@/components/feedback/toast-store";
import { GAME_SYSTEM_NAMES } from "@/components/game/game-systems";
import { PlatformIcon } from "@/components/game/PlatformTag";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { useFolderPicker } from "@/features/saves/use-folder-picker";
import {
  ConsoleDialog,
  FolderDialog,
  RemoveEmulatorDialog,
  type FolderChoice,
} from "@/features/emulation/EmulatorDialogs";
import { SettingGroup } from "@/features/settings/setting-blocks";
import "@/features/settings/settings-page.css";
import {
  useAddEmulator,
  useAddEmulatorFolder,
  useEmulators,
  useRemoveEmulator,
  useRemoveEmulatorFolder,
  useSetEmulatorSystem,
  useSupportedEmulators,
} from "@/features/emulation/use-emulators";
import type { EmulatorFolderInfo } from "@/lib/bindings/EmulatorFolderInfo";
import type { EmulatorInfo } from "@/lib/bindings/EmulatorInfo";
import type { GameSystem } from "@/lib/bindings/GameSystem";
import { AppError } from "@/lib/tauri/errors";
import { isTauri } from "@/lib/tauri/runtime";

/** Sample executable for the browser preview, where no file picker exists. */
const PREVIEW_EXECUTABLE = "D:\\Emulation\\PPSSPP\\PPSSPPWindows64.exe";

const errorText = (error: unknown) => (error instanceof AppError ? error.message : undefined);

/** Picks an emulator's .exe; `null` when cancelled. */
function useExecutablePicker() {
  const { t } = useLingui();
  return async (): Promise<string | null> => {
    if (!isTauri()) {
      if (import.meta.env.DEV) return PREVIEW_EXECUTABLE;
      notify({ tone: "neutral", title: t`Choosing a file needs the desktop app` });
      return null;
    }
    try {
      const picked = await openFilePicker({
        multiple: false,
        directory: false,
        title: t`Choose the emulator's program (.exe)`,
        filters: [{ name: t`Programs`, extensions: ["exe"] }],
      });
      return typeof picked === "string" ? picked : null;
    } catch (error) {
      console.error("File picker failed.", error);
      notify({ tone: "danger", title: t`The file picker could not be opened` });
      return null;
    }
  };
}

/**
 * Adds a game folder to an emulator. An emulator L8Play does not recognise first says which console it
 * emulates; then the folder dialog shows the file types looked for (and takes extra ones) before the folder.
 */
function useAddFolderFlow() {
  const { t } = useLingui();
  const pickFolder = useFolderPicker();
  const addFolder = useAddEmulatorFolder();
  const setSystem = useSetEmulatorSystem();
  const [folderFor, setFolderFor] = useState<EmulatorInfo | null>(null);
  const [consoleFor, setConsoleFor] = useState<{ emulator: EmulatorInfo; thenFolder: boolean } | null>(null);

  const addWith = async (emulator: EmulatorInfo, choice: FolderChoice) => {
    const folderPath = await pickFolder(t`Choose the folder with your ${emulator.name} games`);
    if (!folderPath) return;
    addFolder.mutate(
      { emulatorId: emulator.id, folderPath, system: choice.system, extensions: choice.extensions },
      {
        onSuccess: (result) =>
          notify({
            tone: result.found > 0 ? "success" : "warning",
            title:
              result.found > 0 ? t`${result.found} games found` : t`No ${emulator.name} games found in this folder`,
            body:
              result.found > 0
                ? t`They are in your library and start straight into the game through ${emulator.name}.`
                : t`L8Play looks for the game files ${emulator.name} opens, in this folder and its subfolders.`,
          }),
        onError: (error) => notify({ tone: "danger", title: t`The folder could not be added`, body: errorText(error) }),
      },
    );
  };

  const saveConsole = (system: GameSystem) => {
    if (!consoleFor) return;
    const { emulator, thenFolder } = consoleFor;
    setSystem.mutate(
      { emulatorId: emulator.id, system },
      {
        onSuccess: (updated) => {
          setConsoleFor(null);
          if (thenFolder) setFolderFor(updated);
        },
        onError: (error) =>
          notify({ tone: "danger", title: t`The console could not be saved`, body: errorText(error) }),
      },
    );
  };

  return {
    pending: addFolder.isPending ? addFolder.variables.emulatorId : null,
    /** Opens the folder dialog, after the console question for an unknown emulator that has none yet. */
    start(emulator: EmulatorInfo) {
      if (!emulator.recognised && emulator.systems.length === 0) setConsoleFor({ emulator, thenFolder: true });
      else setFolderFor(emulator);
    },
    /** Changes the console of an unknown emulator. */
    changeConsole(emulator: EmulatorInfo) {
      setConsoleFor({ emulator, thenFolder: false });
    },
    dialogs: (
      <>
        {folderFor ? (
          <FolderDialog
            emulator={folderFor}
            open
            onOpenChange={(open: boolean) => (open ? undefined : setFolderFor(null))}
            onChooseFolder={(choice: FolderChoice) => void addWith(folderFor, choice)}
          />
        ) : null}
        {consoleFor ? (
          <ConsoleDialog
            emulator={consoleFor.emulator}
            open
            saving={setSystem.isPending}
            onOpenChange={(open: boolean) => (open ? undefined : setConsoleFor(null))}
            onSave={saveConsole}
          />
        ) : null}
      </>
    ),
  };
}

type Removal = { kind: "emulator"; emulator: EmulatorInfo } | { kind: "folder"; folder: EmulatorFolderInfo };

/** One game folder of an emulator: its path, system and game count. */
function FolderLine({ folder, onRemove }: { folder: EmulatorFolderInfo; onRemove: () => void }) {
  const { t } = useLingui();
  const count = folder.gameCount;
  return (
    <li className="st-emu-folder">
      <span className="st-emu-path" title={folder.path}>
        {folder.path}
      </span>
      {folder.system ? <span className="st-emu-sys">{GAME_SYSTEM_NAMES[folder.system].short}</span> : null}
      {folder.extensions.length > 0 ? (
        <span className="st-emu-sys font-mono" title={t`Extra file types of this folder`}>
          {folder.extensions.map((extension) => `.${extension}`).join(" ")}
        </span>
      ) : null}
      <span className={folder.available ? "st-emu-count" : "st-emu-count st-note"}>
        {folder.available ? (count === 1 ? t`1 game` : t`${count} games`) : t`Folder not found`}
      </span>
      <IconButton label={t`Remove this folder`} icon="trash" size="sm" onClick={onRemove} />
    </li>
  );
}

/** One emulator card: name, what it runs, its folders, and its actions. */
function EmulatorCard({
  emulator,
  adding,
  onAddFolder,
  onChangeConsole,
  onRemove,
}: {
  emulator: EmulatorInfo;
  adding: boolean;
  onAddFolder: () => void;
  onChangeConsole: () => void;
  onRemove: (removal: Removal) => void;
}) {
  const { t } = useLingui();
  const systems = emulator.systems.map((system) => GAME_SYSTEM_NAMES[system].short).join(" · ");
  const consoleName = (system: GameSystem) =>
    system === "other" ? t`Another console` : GAME_SYSTEM_NAMES[system].full;
  const chosen = emulator.systems[0];
  return (
    <div className="st-row st-emu" role="group" aria-label={emulator.name}>
      <div className="st-emu-head">
        <span className="st-store-mark">
          <PlatformIcon platform="emulated" size={26} />
        </span>
        <div className="grow">
          <div className="t st-store-title">
            {emulator.name}
            {emulator.available ? (
              <StatusBadge status="created" size="sm">
                {emulator.gameCount === 1 ? t`1 game` : t`${emulator.gameCount} games`}
              </StatusBadge>
            ) : (
              <StatusBadge status="unprotected" size="sm">
                {t`Program not found`}
              </StatusBadge>
            )}
          </div>
          <div className="d st-emu-path" title={emulator.executablePath}>
            {emulator.executablePath}
          </div>
          {emulator.recognised ? (
            <div className="d">
              {systems ? t`Runs: ${systems}` : t`No core is installed yet: add one from RetroArch’s Online Updater.`}
            </div>
          ) : (
            <div className={chosen ? "d" : "d st-note"}>
              {chosen
                ? t`Emulates: ${consoleName(chosen)}. Not a known emulator yet: its games open by giving it the game file.`
                : t`Not a known emulator yet: say which console it emulates.`}{" "}
              <button type="button" className="st-emu-link" onClick={onChangeConsole}>
                {chosen ? t`Change console` : t`Choose its console`}
              </button>
            </div>
          )}
          {emulator.folders.length === 0 ? (
            <div className="d st-note">{t`Add the folder that holds your games to list them.`}</div>
          ) : null}
        </div>
        <div className="controls">
          <Button size="sm" icon="plus" loading={adding} onClick={onAddFolder}>
            {t`Add a game folder`}
          </Button>
          <IconButton
            label={t`Remove ${emulator.name}`}
            icon="trash"
            size="sm"
            onClick={() => onRemove({ kind: "emulator", emulator })}
          />
        </div>
      </div>
      {emulator.folders.length > 0 ? (
        <ul className="st-emu-folders" aria-label={t`Game folders`}>
          {emulator.folders.map((folder) => (
            <FolderLine key={folder.id} folder={folder} onRemove={() => onRemove({ kind: "folder", folder })} />
          ))}
        </ul>
      ) : null}
    </div>
  );
}

/**
 * The Emulation page: the user adds an emulator once, then the folders holding their games. Each game shows
 * in the library and starts straight into the game through its emulator, without the emulator's game list.
 */
export function EmulationPage() {
  const { t } = useLingui();
  const emulators = useEmulators().data ?? [];
  const supported = useSupportedEmulators().data ?? [];
  const pickExecutable = useExecutablePicker();
  const addEmulator = useAddEmulator();
  const removeEmulator = useRemoveEmulator();
  const removeFolder = useRemoveEmulatorFolder();
  const folderFlow = useAddFolderFlow();
  const [removal, setRemoval] = useState<Removal | null>(null);

  const add = async () => {
    const executablePath = await pickExecutable();
    if (!executablePath) return;
    addEmulator.mutate(executablePath, {
      onSuccess: (emulator) => {
        notify({
          tone: emulator.recognised ? "success" : "neutral",
          title: t`${emulator.name} added`,
          body: emulator.recognised
            ? t`Now add the folder that holds its games.`
            : t`L8Play doesn’t know this emulator yet: its games open by giving it the game file, which most emulators accept.`,
        });
        folderFlow.start(emulator);
      },
      onError: (error) =>
        notify({ tone: "danger", title: t`This emulator could not be added`, body: errorText(error) }),
    });
  };

  const confirmRemoval = () => {
    if (!removal) return;
    const done = {
      onSuccess: () => setRemoval(null),
      onError: (error: unknown) =>
        notify({ tone: "danger", title: t`It could not be removed`, body: errorText(error) }),
    };
    if (removal.kind === "emulator") removeEmulator.mutate(removal.emulator.id, done);
    else removeFolder.mutate(removal.folder.id, done);
  };

  const names = supported.map((profile) => profile.name).join(", ");
  const gameCount = emulators.reduce((sum, emulator) => sum + emulator.gameCount, 0);
  return (
    <>
      <PageHeader
        title={t`Emulation`}
        count={gameCount}
        subtitle={t`Add an emulator once, then the folders that hold your games. Each game appears in your library and starts straight into the game, full screen, without going through the emulator’s game list. L8Play only reads the game files you already have.`}
        actions={
          <Button variant="primary" icon="plus" loading={addEmulator.isPending} onClick={() => void add()}>
            {t`Add an emulator`}
          </Button>
        }
      />
      <div className="st-page">
        <SettingGroup title={t`Your emulators`}>
          {emulators.length === 0 ? (
            <div className="st-row">
              <div className="grow">
                <div className="t">{t`Add your first emulator`}</div>
                <div className="d">{t`Choose its program (.exe), then the folder that holds its games.`}</div>
              </div>
            </div>
          ) : null}
          {emulators.map((emulator) => (
            <EmulatorCard
              key={emulator.id}
              emulator={emulator}
              adding={folderFlow.pending === emulator.id}
              onAddFolder={() => folderFlow.start(emulator)}
              onChangeConsole={() => folderFlow.changeConsole(emulator)}
              onRemove={setRemoval}
            />
          ))}
          <p className="st-store-foot">
            {t`Recognised with their best launch options: ${names}. Any other emulator can be added too: L8Play then opens each game by giving it the game file.`}
          </p>
        </SettingGroup>
      </div>
      {folderFlow.dialogs}
      {removal ? (
        <RemoveEmulatorDialog
          target={
            removal.kind === "emulator"
              ? { kind: "emulator", name: removal.emulator.name, gameCount: removal.emulator.gameCount }
              : { kind: "folder", path: removal.folder.path, gameCount: removal.folder.gameCount }
          }
          open
          pending={removeEmulator.isPending || removeFolder.isPending}
          onOpenChange={(open) => (open ? undefined : setRemoval(null))}
          onConfirm={confirmRemoval}
        />
      ) : null}
    </>
  );
}
