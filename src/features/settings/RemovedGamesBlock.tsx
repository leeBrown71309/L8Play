import { useLingui } from "@lingui/react/macro";

import { notify } from "@/components/feedback/toast-store";
import { PlatformTag } from "@/components/game/PlatformTag";
import { Button } from "@/components/ui/button";
import { useHiddenGames, useRestoreGame } from "@/features/library/use-library";
import { SettingGroup } from "@/features/settings/setting-blocks";
import { AppError } from "@/lib/tauri/errors";

/** Games the user removed but whose history was kept: each can be put back in the library. */
export function RemovedGamesBlock() {
  const { t } = useLingui();
  const hidden = useHiddenGames();
  const restore = useRestoreGame();
  const games = hidden.data ?? [];
  if (games.length === 0) return null;

  const putBack = (gameId: number, title: string) =>
    restore.mutate(gameId, {
      onSuccess: () => notify({ tone: "success", title: t`${title} is back in your library` }),
      onError: (error) =>
        notify({
          tone: "danger",
          title: t`${title} could not be put back`,
          body: error instanceof AppError ? error.message : undefined,
        }),
    });

  return (
    <SettingGroup title={t`Removed games`}>
      <p className="st-store-intro">
        {t`These games were removed from your library. Scans don’t add them back; their saves and snapshots are kept.`}
      </p>
      {games.map((game) => (
        <div key={game.id} className="st-row" role="group" aria-label={game.title}>
          <PlatformTag platform={game.platform} />
          <div className="grow">
            <div className="t">{game.title}</div>
          </div>
          <div className="controls">
            <Button
              size="sm"
              icon="restore"
              loading={restore.isPending && restore.variables === game.id}
              onClick={() => putBack(game.id, game.title)}
            >
              {t`Put back`}
            </Button>
          </div>
        </div>
      ))}
    </SettingGroup>
  );
}
