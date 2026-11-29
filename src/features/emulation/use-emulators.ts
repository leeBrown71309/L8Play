import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type { GameSystem } from "@/lib/bindings/GameSystem";
import { queryKeys } from "@/lib/query-keys";
import {
  addEmulator,
  addEmulatorFolder,
  listEmulators,
  listGameSystems,
  listSupportedEmulators,
  removeEmulator,
  removeEmulatorFolder,
  setEmulatorSystem,
} from "@/lib/tauri/commands";

/** The emulators the user added, with their game folders and game counts. */
export function useEmulators() {
  return useQuery({ queryKey: queryKeys.emulators, queryFn: listEmulators });
}

/** The emulators L8Play recognises (fixed for a given version). */
export function useSupportedEmulators() {
  return useQuery({ queryKey: queryKeys.supportedEmulators, queryFn: listSupportedEmulators, staleTime: Infinity });
}

/** Every console with its file types (fixed for a given version). */
export function useGameSystems() {
  return useQuery({ queryKey: queryKeys.gameSystems, queryFn: listGameSystems, staleTime: Infinity });
}

/** An emulator change that refreshes the cards and the library (folders add and remove games). */
function useEmulatorMutation<TArgs, TResult>(mutationFn: (args: TArgs) => Promise<TResult>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn,
    onSettled: () => client.invalidateQueries({ queryKey: queryKeys.games }),
  });
}

export function useAddEmulator() {
  return useEmulatorMutation(addEmulator);
}

export function useRemoveEmulator() {
  return useEmulatorMutation(removeEmulator);
}

export function useAddEmulatorFolder() {
  return useEmulatorMutation(
    ({
      emulatorId,
      folderPath,
      system,
      extensions,
    }: {
      emulatorId: number;
      folderPath: string;
      system: GameSystem | null;
      extensions: string[];
    }) => addEmulatorFolder(emulatorId, folderPath, system, extensions),
  );
}

export function useSetEmulatorSystem() {
  return useEmulatorMutation(({ emulatorId, system }: { emulatorId: number; system: GameSystem }) =>
    setEmulatorSystem(emulatorId, system),
  );
}

export function useRemoveEmulatorFolder() {
  return useEmulatorMutation(removeEmulatorFolder);
}
