import { useLingui } from "@lingui/react/macro";
import { useNavigate } from "react-router";

import { ROUTES } from "@/app/routes";
import { DsIcon } from "@/components/ds/ds-icon";
import { notify } from "@/components/feedback/toast-store";
import { Button } from "@/components/ui/button";
import { Dialog, Kbd } from "@/components/ui/dialog";
import { useRemoveGame } from "@/features/library/use-library";
import type { GameSummary } from "@/lib/bindings/GameSummary";
import { AppError } from "@/lib/tauri/errors";

interface RemoveGameDialogProps {
  game: GameSummary;
  /** Snapshot rows of the game: a game with saves is only hidden, never deleted. */
  snapshotCount: number;
  running: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

/**
 * Confirms taking a game out of the library and says what happens to it. The backend decides; the
 * text mirrors its rule: a game added by hand with no snapshot is deleted, any other game is hidden.
 */
export function RemoveGameDialog({ game, snapshotCount, running, open, onOpenChange }: RemoveGameDialogProps) {
  const { t } = useLingui();
  const navigate = useNavigate();
  const remove = useRemoveGame();
  const willDelete = game.platform === "standalone" && snapshotCount === 0;

  const confirm = () =>
    remove.mutate(game.id, {
      onSuccess: (removal) => {
        onOpenChange(false);
        notify({
          tone: "neutral",
          title: t`${game.title} was removed from your library`,
          body:
            removal === "hidden"
              ? t`Its saves and snapshots are kept. Settings › Game libraries can put it back.`
              : t`You can add it again at any time.`,
        });
        void navigate(ROUTES.games);
      },
      onError: (error) =>
        notify({
          tone: "danger",
          title: t`${game.title} was not removed`,
          body: error instanceof AppError ? error.message : undefined,
        }),
    });

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      tone="danger"
      width={520}
      icon={<DsIcon name="trash" size={22} />}
      title={t`Remove ${game.title} from your library?`}
      hint={
        <>
          <Kbd>Esc</Kbd> {t`cancel`}
        </>
      }
      actions={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            {t`Keep it`}
          </Button>
          <Button
            variant="danger"
            size="lg"
            icon="trash"
            onClick={confirm}
            loading={remove.isPending}
            disabled={running}
            title={running ? t`Close the game first` : undefined}
          >
            {t`Remove`}
          </Button>
        </>
      }
    >
      <p className="m-0 text-sm leading-[21px] text-ink-muted">
        {willDelete
          ? t`The game disappears from L8Play. Nothing is deleted from your PC: its files and saves stay where they are.`
          : t`The game disappears from L8Play and later scans won’t add it back. Its files, saves and snapshots are kept, and Settings › Game libraries can put it back.`}
      </p>
      {running ? (
        <p className="m-0 text-[13px] leading-[19px] text-ink-muted">{t`The game is running: close it first.`}</p>
      ) : null}
    </Dialog>
  );
}
