import { useLingui } from "@lingui/react/macro";

import { PageHeader } from "@/components/ds/page-blocks";
import { useHiddenGames } from "@/features/library/use-library";
import { RemovedGamesBlock } from "@/features/trash/RemovedGamesBlock";
import "@/features/settings/settings-page.css";

/** The trash: games removed from the library whose history was kept, each one can be put back. */
export function TrashPage() {
  const { t } = useLingui();
  const count = useHiddenGames().data?.length ?? 0;
  return (
    <>
      <PageHeader
        title={t`Trash`}
        count={count}
        subtitle={t`Games removed from your library. Scans don’t add them back; their saves and snapshots are kept until you put them back.`}
      />
      <div className="st-page">
        <RemovedGamesBlock />
      </div>
    </>
  );
}
