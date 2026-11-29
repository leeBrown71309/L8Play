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
      {games.length === 0 && !hidden.isPending ? (
        <div className="st-row">
          <div className="grow">
            <div className="t">{t`The trash is empty`}</div>
            <div className="d">{t`A game you remove from your library lands here, so you can put it back.`}</div>
          </div>
        </div>
      ) : null}
      {games.map((game) => (
        <div key={game.id} className="st-row" role="group" aria-label={game.title}>
          <PlatformTag platform={game.platform} system={game.system} />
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
