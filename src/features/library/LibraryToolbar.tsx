import { useLingui } from "@lingui/react/macro";
import { useEffect, useRef } from "react";

import { DsIcon } from "@/components/ds/ds-icon";
import { Dropdown, SearchField } from "@/components/ds/form-fields";
import { usePlatformNames } from "@/components/game/PlatformTag";
import { Segmented } from "@/components/ui/segmented";
import { countByInstall } from "@/features/library/filter-games";
import { useLibraryView, type InstallFilter, type LibrarySort } from "@/features/library/library-view-store";
import type { GameSummary } from "@/lib/bindings/GameSummary";
import type { Platform } from "@/lib/bindings/Platform";

/** Platforms in the store order of the design; those with no game are not offered. */
const PLATFORM_ORDER: readonly Platform[] = ["steam", "epic", "xbox", "gog", "standalone", "emulated"];

/** "Show" choices: an installation state, or the favourites. */
type Category = InstallFilter | "favorites";

/** Search, platform and category selects, sort and grid/list switch. */
export function LibraryToolbar({ games }: { games: readonly GameSummary[] }) {
  const { t } = useLingui();
  const names = usePlatformNames();
  const view = useLibraryView();
  const root = useRef<HTMLDivElement>(null);
  const setView = view.setView;

  // "/" jumps to the filter; Ctrl+G and Ctrl+L switch between grid and list.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const typing = event.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName);
      if (event.key === "/" && !typing && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        root.current?.querySelector("input")?.focus();
      } else if (event.ctrlKey && event.key.toLowerCase() === "g") {
        event.preventDefault();
        setView("grid");
      } else if (event.ctrlKey && event.key.toLowerCase() === "l") {
        event.preventDefault();
        setView("list");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setView]);

  const platformOptions = [
    { id: "all" as const, label: t`All platforms (${games.length})` },
    ...PLATFORM_ORDER.map((platform) => ({
      id: platform,
      name: platform === "epic" ? "Epic Games" : (names[platform] ?? platform),
      count: games.filter((game) => game.platform === platform).length,
    }))
      // Platforms with no game are not offered (unless it is the active filter).
      .filter((option) => option.count > 0 || view.platform === option.id)
      .map((option) => ({ id: option.id, label: `${option.name} (${option.count})` })),
  ];
  const installCounts = countByInstall(games, view);
  const favoriteCount = games.filter((game) => game.favorite).length;
  const category: Category = view.favoritesOnly ? "favorites" : view.install;
  const categoryOptions: { id: Category; label: string }[] = [
    { id: "all", label: t`All games (${installCounts.all})` },
    { id: "installed", label: t`Installed (${installCounts.installed})` },
    { id: "not-installed", label: t`Not installed (${installCounts["not-installed"]})` },
    // Only offered once some saves have been imported (or while it is the active filter).
    ...(installCounts["saves-only"] > 0 || view.install === "saves-only"
      ? [{ id: "saves-only" as const, label: t`Saves only (${installCounts["saves-only"]})` }]
      : []),
    { id: "favorites", label: t`Favourites (${favoriteCount})` },
  ];
  const chooseCategory = (next: Category) =>
    view.setFilters(
      next === "favorites" ? { install: "all", favoritesOnly: true } : { install: next, favoritesOnly: false },
    );
  const sorts: { id: LibrarySort; label: string }[] = [
    { id: "recent", label: t`Recently played` },
    { id: "title", label: t`Title A–Z` },
    { id: "playtime", label: t`Playtime` },
    { id: "size", label: t`Install size` },
    { id: "added", label: t`Date added` },
  ];

  return (
    <div ref={root} className="mb-[22px] flex flex-wrap items-center gap-2">
      <SearchField
        placeholder={t`Filter by title`}
        width={240}
        shortcut={["/"]}
        value={view.search}
        onChange={(event) => view.setFilters({ search: event.target.value })}
      />
      <Dropdown<Platform | "all">
        prefix={t`Platform`}
        label={t`Platform`}
        value={view.platform}
        options={platformOptions}
        onChange={(platform) => view.setFilters({ platform })}
      />
      <Dropdown<Category>
        prefix={t`Show`}
        label={t`Show`}
        value={category}
        options={categoryOptions}
        onChange={chooseCategory}
      />
      <div className="ml-auto flex items-center gap-2">
        <Dropdown
          prefix={t`Sort`}
          label={t`Sort`}
          value={view.sort}
          options={sorts}
          onChange={(sort) => view.setFilters({ sort })}
        />
        <Segmented<"grid" | "list">
          label={t`View`}
          value={view.view}
          onChange={view.setView}
          options={[
            { value: "grid", label: t`Grid view (Ctrl+G)`, icon: <DsIcon name="grid" size={18} /> },
            { value: "list", label: t`List view (Ctrl+L)`, icon: <DsIcon name="list" size={18} /> },
          ]}
        />
      </div>
    </div>
  );
}
