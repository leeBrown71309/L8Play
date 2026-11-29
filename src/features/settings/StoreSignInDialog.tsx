import { useLingui } from "@lingui/react/macro";
import { useState } from "react";

import { DsIcon } from "@/components/ds/ds-icon";
import { TextField } from "@/components/ds/form-fields";
import { Banner } from "@/components/ds/page-blocks";
import { notify } from "@/components/feedback/toast-store";
import { Button } from "@/components/ui/button";
import { Dialog, Kbd } from "@/components/ui/dialog";
import {
  useConnectStore,
  useConnectWithCode,
  useEpicDeviceSignIn,
  useOpenSignInPage,
} from "@/features/settings/use-store-accounts";
import type { StoreAccountInfo } from "@/lib/bindings/StoreAccountInfo";
import type { StoreId } from "@/lib/bindings/StoreId";
import { AppError } from "@/lib/tauri/errors";

interface StoreSignInDialogProps {
  store: StoreId;
  storeName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

const LINK_BUTTON =
  "cursor-pointer border-0 bg-transparent p-0 text-[13px] text-[var(--l8-link)] underline " +
  "disabled:cursor-default disabled:no-underline";

/** Toast for a fresh connection, then the caller closes the dialog. */
function useConnectedNotice() {
  const { t } = useLingui();
  return (result: StoreAccountInfo) =>
    notify({
      tone: result.lastError ? "warning" : "success",
      title: t`Account connected`,
      body: result.lastError
        ? t`Your games could not be listed yet. L8Play tries again at the next scan.`
        : t`${result.lastSyncCount ?? 0} games listed. Those not installed show as “Not installed”.`,
    });
}

/**
 * Connects an Epic or GOG account. Epic needs nothing copied: the user confirms on Epic's own page and
 * L8Play connects by itself. GOG (and Epic as a fallback) uses the browser, then a pasted code.
 */
export function StoreSignInDialog(props: StoreSignInDialogProps) {
  const [pasteMode, setPasteMode] = useState(false);
  const onOpenChange = (open: boolean) => {
    if (!open) setPasteMode(false);
    props.onOpenChange(open);
  };
  if (props.store === "epic" && !pasteMode) {
    return <EpicSignInDialog {...props} onOpenChange={onOpenChange} onUseCode={() => setPasteMode(true)} />;
  }
  return <PasteSignInDialog {...props} onOpenChange={onOpenChange} />;
}

/** Epic: opens epicgames.com/activate with the code filled in, then waits for the user to confirm. */
function EpicSignInDialog({
  storeName,
  open,
  onOpenChange,
  onUseCode,
}: StoreSignInDialogProps & { onUseCode: () => void }) {
  const { t } = useLingui();
  const epic = useEpicDeviceSignIn();
  const announce = useConnectedNotice();
  const [userCode, setUserCode] = useState<string | null>(null);
  const [error, setError] = useState<string | undefined>(undefined);
  const waiting = userCode !== null && epic.finish.isPending;

  const describe = (failure: unknown) =>
    failure instanceof AppError ? failure.message : t`The account could not be connected`;

  const begin = () => {
    setError(undefined);
    epic.start.mutate(undefined, {
      onSuccess: (session) => {
        setUserCode(session.userCode);
        epic.finish.mutate(undefined, {
          onSuccess: (result) => {
            if (!result) return;
            announce(result);
            close();
          },
          onError: (failure) => {
            setUserCode(null);
            setError(describe(failure));
          },
        });
      },
      onError: (failure) => setError(describe(failure)),
    });
  };

  const close = () => {
    if (epic.finish.isPending) void epic.cancel();
    setUserCode(null);
    setError(undefined);
    onOpenChange(false);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => (next ? onOpenChange(true) : close())}
      tone="flare"
      width={540}
      icon={<DsIcon name="lock" size={22} />}
      title={t`Connect ${storeName}`}
      description={t`You sign in on ${storeName}’s own page: L8Play never sees your password.`}
      dismissOnOutsideClick={false}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={close}>
            {t`Cancel`}
          </Button>
          <Button
            variant="primary"
            size="lg"
            icon="external"
            onClick={begin}
            loading={epic.start.isPending || waiting}
            disabled={waiting}
          >
            {waiting ? t`Waiting for Epic Games…` : t`Open Epic Games`}
          </Button>
        </>
      }
    >
      {waiting ? (
        <div className="flex flex-col gap-3 text-sm leading-[21px] text-ink-muted">
          <p className="m-0">
            {t`Epic Games opened in your browser. Sign in any way you like (email, Google, Steam, console…), then confirm. L8Play connects by itself as soon as you do.`}
          </p>
          <p className="m-0">
            {t`Code shown on Epic’s page:`}{" "}
            <strong className="font-mono text-[15px] tracking-[0.12em] text-ink">{userCode}</strong>
          </p>
          <p className="m-0 text-[13px]">
            <button type="button" className={LINK_BUTTON} onClick={() => void epic.reopenPage()}>
              {t`Open the page again`}
            </button>
          </p>
        </div>
      ) : (
        <p className="m-0 text-sm leading-[21px] text-ink-muted">
          {t`L8Play opens Epic Games in your browser. Sign in any way you like (email, Google, Steam, console…) and confirm: nothing to copy.`}
        </p>
      )}
      {error ? <Banner tone="danger" title={error} /> : null}
      <p className="m-0 text-[13px] leading-[19px] text-ink-muted">
        <button type="button" className={LINK_BUTTON} onClick={onUseCode} disabled={waiting}>
          {t`Problem? Paste a code instead`}
        </button>
      </p>
    </Dialog>
  );
}

/** Browser sign-in, then the user pastes what the store's last page shows (GOG, or Epic as a fallback). */
function PasteSignInDialog({ store, storeName, open, onOpenChange }: StoreSignInDialogProps) {
  const { t } = useLingui();
  const openPage = useOpenSignInPage();
  const withCode = useConnectWithCode();
  const inWindow = useConnectStore();
  const announce = useConnectedNotice();
  const [pasted, setPasted] = useState("");
  const [error, setError] = useState<string | undefined>(undefined);

  const close = () => {
    setPasted("");
    setError(undefined);
    onOpenChange(false);
  };

  const connected = (result: StoreAccountInfo) => {
    announce(result);
    close();
  };
  const failed = (failure: unknown) =>
    setError(failure instanceof AppError ? failure.message : t`The account could not be connected`);

  const submit = () => {
    setError(undefined);
    withCode.mutate({ store, pasted }, { onSuccess: connected, onError: failed });
  };
  const signInHere = () => {
    setError(undefined);
    inWindow.mutate(store, { onSuccess: (result) => (result ? connected(result) : undefined), onError: failed });
  };

  const copyHint =
    store === "epic"
      ? t`Epic then shows a short page of text. Copy the value after “authorizationCode” (or the whole page) and paste it here. The code expires after a few minutes.`
      : t`GOG then shows an almost empty page. Copy its whole address from the browser’s address bar and paste it here.`;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => (next ? onOpenChange(true) : close())}
      tone="flare"
      width={560}
      icon={<DsIcon name="lock" size={22} />}
      title={t`Connect ${storeName}`}
      description={t`You sign in on ${storeName}’s own page: L8Play never sees your password.`}
      dismissOnOutsideClick={false}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={close}>
            {t`Cancel`}
          </Button>
          <Button
            variant="primary"
            size="lg"
            onClick={submit}
            loading={withCode.isPending}
            disabled={pasted.trim() === ""}
          >
            {t`Connect`}
          </Button>
        </>
      }
    >
      <ol className="m-0 flex list-decimal flex-col gap-3 pl-5 text-sm leading-[21px] text-ink-muted">
        <li>
          <div>{t`Open the sign-in page in your browser and sign in any way you like: email, Google, Steam, Apple, console…`}</div>
          <Button
            size="sm"
            icon="external"
            className="mt-2"
            loading={openPage.isPending}
            onClick={() =>
              openPage.mutate(store, {
                onError: (failure) =>
                  setError(failure instanceof AppError ? failure.message : t`The browser could not be opened`),
              })
            }
          >
            {t`Open the sign-in page`}
          </Button>
        </li>
        <li>{copyHint}</li>
      </ol>
      <TextField
        label={store === "epic" ? t`Code or page text` : t`Page address`}
        value={pasted}
        onChange={(event) => setPasted(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && pasted.trim() !== "") submit();
        }}
        placeholder={store === "epic" ? "authorizationCode…" : "https://embed.gog.com/on_login_success?…"}
        error={error}
        mono
        autoComplete="off"
        spellCheck={false}
      />
      {store === "gog" ? (
        <p className="m-0 text-[13px] leading-[19px] text-ink-muted">
          {t`Signing in with an email and a password only?`}{" "}
          <button type="button" className={LINK_BUTTON} onClick={signInHere} disabled={inWindow.isPending}>
            {inWindow.isPending
              ? t`Finish signing in in the window that opened.`
              : t`Sign in in a L8Play window instead`}
          </button>
        </p>
      ) : null}
    </Dialog>
  );
}
