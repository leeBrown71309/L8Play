import { useLingui } from "@lingui/react/macro";
import { useId, useState } from "react";
import type { ReactNode } from "react";

import { StatusBadge } from "@/components/ds/status-badge";
import { notify } from "@/components/feedback/toast-store";
import { PlatformIcon, usePlatformNames } from "@/components/game/PlatformTag";
import { Button } from "@/components/ui/button";
import { DisconnectStoreDialog } from "@/features/settings/DisconnectStoreDialog";
import { SettingGroup } from "@/features/settings/setting-blocks";
import { StoreSignInDialog } from "@/features/settings/StoreSignInDialog";
import { useConnectGogGalaxy, useStoreAccounts } from "@/features/settings/use-store-accounts";
import type { Platform } from "@/lib/bindings/Platform";
import type { StoreAccountInfo } from "@/lib/bindings/StoreAccountInfo";
import type { StoreId } from "@/lib/bindings/StoreId";
import { formatRelative } from "@/lib/format";
import { AppError } from "@/lib/tauri/errors";

type CardStore = Extract<Platform, "steam" | "epic" | "xbox" | "gog">;

interface StoreCardProps {
  store: CardStore;
  name: string;
  description: string;
  status: ReactNode;
  /** A line under the description: account, last read, or why it failed. */
  detail?: string | undefined;
  /** The detail reports a problem (warning tint). */
  detailIsProblem?: boolean;
  controls: ReactNode;
}

/** One store row: mark and name, its status, what connecting does, and its actions. */
function StoreCard({ store, name, description, status, detail, detailIsProblem = false, controls }: StoreCardProps) {
  return (
    <div className="st-row st-store" role="group" aria-label={name}>
      <span className="st-store-mark">
        <PlatformIcon platform={store} size={28} />
      </span>
      <div className="grow">
        <div className="t st-store-title">
          {name}
          {status}
        </div>
        <div className="d">{description}</div>
        {detail ? <div className={detailIsProblem ? "d st-note" : "d"}>{detail}</div> : null}
      </div>
      <div className="controls">{controls}</div>
    </div>
  );
}

/** Badge and detail line of a connected (or failing) Epic / GOG account. */
function useAccountText() {
  const { t, i18n } = useLingui();
  return {
    status(info: StoreAccountInfo | undefined): ReactNode {
      if (!info || info.connection === "not_connected") {
        return (
          <StatusBadge status="offline" size="sm">
            {t`Not connected`}
          </StatusBadge>
        );
      }
      if (info.connection === "needs_reauth") {
        return (
          <StatusBadge status="unprotected" size="sm">
            {t`Sign in again`}
          </StatusBadge>
        );
      }
      return (
        <StatusBadge status="created" size="sm">
          {info.mode === "galaxy" ? t`Through GOG Galaxy` : t`Connected`}
        </StatusBadge>
      );
    },
    detail(info: StoreAccountInfo | undefined): string | undefined {
      if (!info || info.connection === "not_connected") return undefined;
      if (info.connection === "needs_reauth") return t`The store no longer accepts the saved sign-in.`;
      const who = info.accountName ? t`Signed in as ${info.accountName}.` : "";
      if (info.lastError) return `${who} ${t`The last read failed: ${info.lastError}`}`.trim();
      if (info.lastSyncAt && info.lastSyncCount !== null) {
        const count = info.lastSyncCount;
        const when = formatRelative(info.lastSyncAt, i18n.locale);
        return `${who} ${t`${count} games listed ${when}.`}`.trim();
      }
      return who || undefined;
    },
    isProblem(info: StoreAccountInfo | undefined): boolean {
      return info?.connection === "needs_reauth" || Boolean(info?.lastError);
    },
  };
}

/** Connect / sign in again / disconnect buttons of an Epic or GOG card. */
function AccountControls({
  store,
  info,
  extra,
}: {
  store: StoreId;
  info: StoreAccountInfo | undefined;
  extra?: ReactNode;
}) {
  const { t } = useLingui();
  const names = usePlatformNames();
  const [signingIn, setSigningIn] = useState(false);
  const [confirmingDisconnect, setConfirmingDisconnect] = useState(false);
  const connected = info !== undefined && info.connection !== "not_connected";
  const storeName = names[store] ?? store;

  return (
    <>
      {extra}
      {connected ? (
        <Button size="sm" variant="ghost" onClick={() => setConfirmingDisconnect(true)}>
          {t`Disconnect`}
        </Button>
      ) : null}
      {!connected || info.connection === "needs_reauth" ? (
        <Button size="sm" variant="primary" onClick={() => setSigningIn(true)}>
          {connected ? t`Sign in again` : t`Connect`}
        </Button>
      ) : null}
      <StoreSignInDialog store={store} storeName={storeName} open={signingIn} onOpenChange={setSigningIn} />
      {connected ? (
        <DisconnectStoreDialog
          info={info}
          storeName={storeName}
          open={confirmingDisconnect}
          onOpenChange={setConfirmingDisconnect}
        />
      ) : null}
    </>
  );
}

/** "Use GOG Galaxy": read GOG's owned games from the local Galaxy database, without signing in. */
function GalaxyButton({ info }: { info: StoreAccountInfo | undefined }) {
  const { t } = useLingui();
  const galaxy = useConnectGogGalaxy();
  if (!info?.galaxyAvailable || info.mode === "galaxy") return null;
  return (
    <Button
      size="sm"
      loading={galaxy.isPending}
      title={t`Reads the games of the account signed in to GOG Galaxy on this PC. No sign-in needed.`}
      onClick={() =>
        galaxy.mutate(undefined, {
          onSuccess: (result) =>
            notify({
              tone: result.lastError ? "warning" : "success",
              title: t`GOG library linked through GOG Galaxy`,
              body: result.lastError ?? t`${result.lastSyncCount ?? 0} games listed.`,
            }),
          onError: (error) =>
            notify({
              tone: "danger",
              title: t`GOG Galaxy could not be read`,
              body: error instanceof AppError ? error.message : undefined,
            }),
        })
      }
    >
      {t`Use GOG Galaxy`}
    </Button>
  );
}

/**
 * Store accounts: Steam (through its API key, set up above), Epic Games and GOG (sign-in on the store's
 * own page, or GOG Galaxy on this PC). Xbox is not available yet.
 */
export function StoreAccountsBlock({ onSetUpSteam }: { onSetUpSteam: () => void }) {
  const { t } = useLingui();
  const names = usePlatformNames();
  const text = useAccountText();
  const soonId = useId();
  const accounts = useStoreAccounts().data ?? [];
  const epic = accounts.find((account) => account.store === "epic");
  const gog = accounts.find((account) => account.store === "gog");

  return (
    <SettingGroup title={t`Store accounts`}>
      <p className="st-store-intro">
        {t`Connect a store to list every game you own, installed or not, and open its install page from L8Play. Sign-in always happens on the store’s own page: L8Play never sees or stores your password.`}
      </p>
      <StoreCard
        store="steam"
        name={names.steam ?? "Steam"}
        description={t`Lists your whole Steam library. Works today with your Steam Web API key or public profile (see above).`}
        status={
          <StatusBadge status="info" size="sm">
            {t`Available with an API key`}
          </StatusBadge>
        }
        controls={
          <Button size="sm" onClick={onSetUpSteam}>
            {t`Set up`}
          </Button>
        }
      />
      <StoreCard
        store="epic"
        name={names.epic ?? "Epic Games"}
        description={t`Lists the games in your Epic library and opens the Epic Games Launcher to install them.`}
        status={text.status(epic)}
        detail={text.detail(epic)}
        detailIsProblem={text.isProblem(epic)}
        controls={<AccountControls store="epic" info={epic} />}
      />
      <StoreCard
        store="gog"
        name={names.gog ?? "GOG"}
        description={
          gog?.galaxyAvailable
            ? t`Lists your GOG library, from GOG Galaxy on this PC or by signing in, and opens GOG Galaxy to install games.`
            : t`Lists your GOG library and opens GOG Galaxy to install games.`
        }
        status={text.status(gog)}
        detail={text.detail(gog)}
        detailIsProblem={text.isProblem(gog)}
        controls={<AccountControls store="gog" info={gog} extra={<GalaxyButton info={gog} />} />}
      />
      <StoreCard
        store="xbox"
        name={t`Xbox (Microsoft account)`}
        description={t`Lists your Xbox and Microsoft Store games and opens the Xbox app to install them.`}
        status={
          <StatusBadge status="offline" size="sm">
            {t`Not connected`}
          </StatusBadge>
        }
        controls={
          <>
            <StatusBadge status="info" size="sm" className="st-soon">
              <span id={soonId}>{t`Coming soon`}</span>
            </StatusBadge>
            <Button size="sm" variant="primary" disabled aria-describedby={soonId}>
              {t`Connect`}
            </Button>
          </>
        }
      />
      <p className="st-store-foot">
        {t`Free: no paid service is involved. Epic and GOG are read the way their own launchers do it: this is not an official API and may stop working if the stores change it. Your games are read again at each library scan.`}
      </p>
    </SettingGroup>
  );
}
