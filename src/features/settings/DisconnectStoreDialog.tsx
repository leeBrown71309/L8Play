import { useLingui } from "@lingui/react/macro";

import { DsIcon } from "@/components/ds/ds-icon";
import { notify } from "@/components/feedback/toast-store";
import { Button } from "@/components/ui/button";
import { Dialog, Kbd } from "@/components/ui/dialog";
import { useDisconnectStore } from "@/features/settings/use-store-accounts";
import type { StoreAccountInfo } from "@/lib/bindings/StoreAccountInfo";
import { AppError } from "@/lib/tauri/errors";

interface DisconnectStoreDialogProps {
  info: StoreAccountInfo;
  storeName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

/**
 * Confirms disconnecting a store account: one stray click would otherwise mean signing in again on the
 * store's page. Says what is kept (the listed games) and what stops (new purchases are no longer added).
 */
export function DisconnectStoreDialog({ info, storeName, open, onOpenChange }: DisconnectStoreDialogProps) {
  const { t } = useLingui();
  const disconnect = useDisconnectStore();
  const viaGalaxy = info.mode === "galaxy";
  const account = info.accountName;

  const confirm = () =>
    disconnect.mutate(info.store, {
      onSuccess: () => {
        onOpenChange(false);
        notify({ tone: "neutral", title: t`Account disconnected`, body: t`The games it listed stay in your library.` });
      },
      onError: (error) =>
        notify({
          tone: "danger",
          title: t`The account could not be disconnected`,
          body: error instanceof AppError ? error.message : undefined,
        }),
    });

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      tone="warning"
      width={500}
      icon={<DsIcon name="alert" size={22} />}
      title={t`Disconnect ${storeName}?`}
      description={account ? t`Signed in as ${account}` : undefined}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            {t`Stay connected`}
          </Button>
          <Button variant="danger" size="lg" onClick={confirm} loading={disconnect.isPending}>
            {t`Disconnect`}
          </Button>
        </>
      }
    >
      <p className="m-0 text-sm leading-[21px] text-ink-muted">
        {viaGalaxy
          ? t`L8Play stops reading your GOG library from GOG Galaxy. The games already listed stay in your library, but new purchases are no longer added.`
          : t`L8Play forgets this sign-in. The games already listed stay in your library, but new purchases are no longer added until you sign in again on ${storeName}’s page.`}
      </p>
    </Dialog>
  );
}
