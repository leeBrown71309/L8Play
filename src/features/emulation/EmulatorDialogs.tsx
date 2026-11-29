import { useLingui } from "@lingui/react/macro";
import { useState } from "react";

import { DsIcon } from "@/components/ds/ds-icon";
import { Dropdown, TextField } from "@/components/ds/form-fields";
import { Autocomplete } from "@/components/ds/autocomplete";
import { GAME_SYSTEM_MAKERS, GAME_SYSTEM_NAMES } from "@/components/game/game-systems";
import { Button } from "@/components/ui/button";
import { Dialog, Kbd } from "@/components/ui/dialog";
import { useGameSystems } from "@/features/emulation/use-emulators";
import type { EmulatorInfo } from "@/lib/bindings/EmulatorInfo";
import type { GameSystem } from "@/lib/bindings/GameSystem";

/** What the folder dialog hands back: the system (RetroArch only) and the extra file types typed. */
export interface FolderChoice {
  system: GameSystem | null;
  extensions: string[];
}

/** `".nup, nx"` → `["nup", "nx"]` (the backend checks them again). */
function splitTypes(typed: string): string[] {
  return typed
    .split(/[,;\s]+/)
    .map((part) =>
      part
        .trim()
        .replace(/^\*?\./, "")
        .toLowerCase(),
    )
    .filter((part) => part !== "");
}

interface FolderDialogProps {
  emulator: EmulatorInfo;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Called with the choices; the caller then asks for the folder. */
  onChooseFolder: (choice: FolderChoice) => void;
}

/**
 * Before choosing a game folder: which system it holds (RetroArch, whose core depends on it), the file types
 * L8Play will look for, and any other file types to add (a new dump format such as Switch 2's `.nup`).
 */
export function FolderDialog({ emulator, open, onOpenChange, onChooseFolder }: FolderDialogProps) {
  const { t } = useLingui();
  const systemInfos = useGameSystems().data ?? [];
  const [picked, setPicked] = useState<GameSystem | null>(null);
  const [typed, setTyped] = useState("");
  const system = emulator.needsSystem ? (picked ?? emulator.systems[0] ?? null) : null;
  // The systems whose file types this folder is searched for.
  const searched = system ? [system] : emulator.systems;
  const known = [...new Set(searched.flatMap((id) => systemInfos.find((info) => info.id === id)?.extensions ?? []))];
  const extra = splitTypes(typed);
  const noCore = emulator.needsSystem && emulator.systems.length === 0;
  const nothingToFind =
    known.length === 0 && extra.length === 0 && !searched.some((id) => id === "ps3" || id === "ps4");

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      tone="flare"
      width={520}
      icon={<DsIcon name="folder" size={22} />}
      title={t`Add a ${emulator.name} game folder`}
      description={
        emulator.needsSystem
          ? t`Which system are the games in this folder for? ${emulator.name} starts each one with the matching core.`
          : t`L8Play lists the game files of this folder and its subfolders.`
      }
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            {t`Cancel`}
          </Button>
          <Button
            variant="primary"
            size="lg"
            icon="folderOpen"
            disabled={noCore || nothingToFind}
            onClick={() => {
              onOpenChange(false);
              onChooseFolder({ system, extensions: extra });
            }}
          >
            {t`Choose the folder`}
          </Button>
        </>
      }
    >
      {noCore ? (
        <p className="m-0 text-sm leading-[21px] text-ink-muted">
          {t`No core is installed in ${emulator.name} yet. Install one from its Online Updater (Core Downloader), then try again.`}
        </p>
      ) : (
        <div className="flex flex-col gap-4">
          {emulator.needsSystem && system ? (
            <Dropdown<GameSystem>
              value={system}
              options={emulator.systems.map((id) => ({ id, label: GAME_SYSTEM_NAMES[id].full }))}
              onChange={setPicked}
              label={t`System`}
            />
          ) : null}
          <div className="text-[13px] leading-[19px] text-ink-muted">
            <div className="mb-1.5 font-semibold text-ink">{t`File types L8Play looks for`}</div>
            {known.length > 0 ? (
              <div className="flex flex-wrap gap-1.5">
                {known.map((extension) => (
                  <span key={extension} className="st-emu-sys font-mono">
                    .{extension}
                  </span>
                ))}
              </div>
            ) : (
              <span>{t`None by default for this console: add its file types below.`}</span>
            )}
          </div>
          <TextField
            label={t`Other file types`}
            optional={t`optional`}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            placeholder="nup, nx"
            hint={t`For a format L8Play doesn’t list yet. Separate them with commas.`}
            mono
            autoComplete="off"
            spellCheck={false}
          />
        </div>
      )}
    </Dialog>
  );
}

interface ConsoleDialogProps {
  emulator: EmulatorInfo;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Called once saved, with the updated emulator. */
  onSave: (system: GameSystem) => void;
  saving: boolean;
}

/** For an emulator L8Play does not recognise: which console it emulates. Nothing is chosen in advance. */
export function ConsoleDialog({ emulator, open, onOpenChange, onSave, saving }: ConsoleDialogProps) {
  const { t } = useLingui();
  const systemInfos = useGameSystems().data ?? [];
  const current = emulator.systems[0] ?? null;
  const [picked, setPicked] = useState<GameSystem | null>(current);
  const options = systemInfos.map((info) => {
    const maker = GAME_SYSTEM_MAKERS[info.id];
    return info.id === "other"
      ? { id: info.id, label: t`Another console` }
      : {
          id: info.id,
          label: GAME_SYSTEM_NAMES[info.id].full,
          hint: GAME_SYSTEM_NAMES[info.id].short,
          keywords: maker ? [maker] : [],
        };
  });
  const pickedName = picked ? (options.find((option) => option.id === picked)?.label ?? picked) : null;

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      tone="flare"
      width={560}
      icon={<DsIcon name="joystick" size={22} />}
      title={t`Which console does ${emulator.name} emulate?`}
      description={t`L8Play doesn’t know this emulator yet. The console tells it which game files to list and which tag its games get.`}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            {t`Cancel`}
          </Button>
          <Button
            variant="primary"
            size="lg"
            loading={saving}
            disabled={picked === null}
            onClick={() => (picked === null ? undefined : onSave(picked))}
          >
            {pickedName ? t`Save: ${pickedName}` : t`Save`}
          </Button>
        </>
      }
    >
      <Autocomplete<GameSystem>
        label={t`Console`}
        value={picked}
        options={options}
        onChange={setPicked}
        placeholder={t`Type a console or a maker: Switch, Nintendo, PlayStation…`}
        emptyText={t`No console matches. Choose “Another console” to list its file types yourself.`}
        autoFocus
      />
    </Dialog>
  );
}

interface RemoveEmulatorDialogProps {
  /** What is removed: a whole emulator, or one of its folders. */
  target: { kind: "emulator"; name: string; gameCount: number } | { kind: "folder"; path: string; gameCount: number };
  open: boolean;
  pending: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}

/** Confirms removing an emulator or a game folder: its games leave the library (the files stay on disk). */
export function RemoveEmulatorDialog({ target, open, pending, onOpenChange, onConfirm }: RemoveEmulatorDialogProps) {
  const { t } = useLingui();
  const count = target.gameCount;
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      tone="warning"
      width={500}
      icon={<DsIcon name="alert" size={22} />}
      title={target.kind === "emulator" ? t`Remove ${target.name}?` : t`Remove this game folder?`}
      description={target.kind === "folder" ? target.path : undefined}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            {t`Don’t remove`}
          </Button>
          <Button variant="danger" size="lg" onClick={onConfirm} loading={pending}>
            {t`Remove`}
          </Button>
        </>
      }
    >
      <p className="m-0 text-sm leading-[21px] text-ink-muted">
        {count === 1
          ? t`Its game leaves your library. A game with snapshots stays, as not installed, so its saves are kept.`
          : t`Its ${count} games leave your library. Games with snapshots stay, as not installed, so their saves are kept.`}{" "}
        {t`Nothing is deleted from your disk.`}
      </p>
    </Dialog>
  );
}
