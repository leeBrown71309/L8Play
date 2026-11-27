import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type { StoreAccountInfo } from "@/lib/bindings/StoreAccountInfo";
import type { StoreId } from "@/lib/bindings/StoreId";
import { queryKeys } from "@/lib/query-keys";
import {
  cancelEpicSignIn,
  connectGogGalaxy,
  connectStoreAccount,
  connectStoreWithCode,
  disconnectStoreAccount,
  finishEpicSignIn,
  getStoreAccounts,
  openEpicSignInPage,
  openStoreSignInPage,
  startEpicSignIn,
} from "@/lib/tauri/commands";

/** The Epic and GOG cards: connection, account name and the last library read. */
export function useStoreAccounts() {
  return useQuery({ queryKey: queryKeys.storeAccounts, queryFn: getStoreAccounts });
}

/** A store action that refreshes the cards and the library (a connection lists new games). */
function useStoreMutation<TArgs, TResult>(mutationFn: (args: TArgs) => Promise<TResult>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn,
    onSettled: () => client.invalidateQueries({ queryKey: queryKeys.games }),
  });
}

/** Opens the store's sign-in window; resolves to `null` when the user closed it without signing in. */
export function useConnectStore() {
  return useStoreMutation<StoreId, StoreAccountInfo | null>(connectStoreAccount);
}

/** Opens the store's sign-in page in the user's own browser. */
export function useOpenSignInPage() {
  return useMutation({ mutationFn: (store: StoreId) => openStoreSignInPage(store) });
}

/** Finishes a browser sign-in with what the user pasted from the store's last page. */
export function useConnectWithCode() {
  return useStoreMutation<{ store: StoreId; pasted: string }, StoreAccountInfo>(({ store, pasted }) =>
    connectStoreWithCode(store, pasted),
  );
}

export function useConnectGogGalaxy() {
  return useStoreMutation<undefined, StoreAccountInfo>(() => connectGogGalaxy());
}

export function useDisconnectStore() {
  return useStoreMutation<StoreId, StoreAccountInfo>(disconnectStoreAccount);
}

/**
 * Epic sign-in without copying anything: `start` opens Epic's page with the code filled in, `finish`
 * waits until the user confirms there (or `cancel` is called), then connects the account.
 */
export function useEpicDeviceSignIn() {
  const start = useMutation({ mutationFn: startEpicSignIn });
  const finish = useStoreMutation<undefined, StoreAccountInfo | null>(() => finishEpicSignIn());
  return {
    start,
    finish,
    reopenPage: () => openEpicSignInPage(),
    cancel: () => cancelEpicSignIn(),
  };
}
