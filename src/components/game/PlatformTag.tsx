import { useLingui } from "@lingui/react/macro";

import { GAME_SYSTEM_NAMES } from "@/components/game/game-systems";
import { PLATFORM_GLYPH_PATHS } from "@/components/game/platform-glyphs";
import type { GameSummary } from "@/lib/bindings/GameSummary";
import type { GameSystem } from "@/lib/bindings/GameSystem";
import type { Platform } from "@/lib/bindings/Platform";
import { cn } from "@/lib/cn";

/** Platform names for tooltips and screen readers. */
export function usePlatformNames(): Record<string, string> {
  const { t } = useLingui();
  return {
    steam: "Steam",
    epic: "Epic Games",
    xbox: "Xbox",
    gog: "GOG",
    ea: "EA app",
    ubisoft: "Ubisoft Connect",
    battlenet: "Battle.net",
    standalone: t`Standalone`,
    emulated: t`Emulated`,
  };
}

/** A game's platform as people say it: the console of an emulated game ("PlayStation Portable"). */
export function useGamePlatformName(): (game: Pick<GameSummary, "platform" | "system">) => string {
  const { t } = useLingui();
  const names = usePlatformNames();
  return (game) => {
    if (game.platform !== "emulated" || !game.system) return names[game.platform] ?? game.platform;
    return game.system === "other" ? t`Another console` : GAME_SYSTEM_NAMES[game.system].full;
  };
}

interface PlatformIconProps {
  platform: Platform;
  size?: number;
  className?: string;
}

/** The store's official mark (monochrome); a computer for standalone games, a gamepad for emulated ones. */
export function PlatformIcon({ platform, size = 20, className }: PlatformIconProps) {
  const names = usePlatformNames();
  const name = names[platform] ?? platform;
  const path = PLATFORM_GLYPH_PATHS[platform];
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      role="img"
      aria-label={name}
      className={cn("l8-icon", className)}
    >
      <title>{name}</title>
      {path ? (
        <path d={path} fill="currentColor" />
      ) : platform === "emulated" ? (
        <g fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round">
          <path d="M7.5 7h9a4.5 4.5 0 0 1 4.4 3.6l.9 4.8a2.6 2.6 0 0 1-4.6 2.1L15.5 15h-7l-1.7 2.5a2.6 2.6 0 0 1-4.6-2.1l.9-4.8A4.5 4.5 0 0 1 7.5 7z" />
          <path d="M8 10v3M6.5 11.5h3M15.5 11h.01M17.5 12.5h.01" />
        </g>
      ) : (
        <g fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round">
          <rect x="3" y="4.5" width="18" height="12" rx="2.5" />
          <path d="M9 20h6M12 16.5V20" />
        </g>
      )}
    </svg>
  );
}

interface PlatformTagProps {
  platform: Platform;
  /** The console of an emulated game: shown as its short name ("PSP") instead of a mark. */
  system?: GameSystem | null;
  /** `stage` sits on artwork. */
  tone?: "plain" | "stage";
  className?: string;
}

/** Platform as a round-ended tag holding the store's mark (the name is its tooltip). */
export function PlatformTag({ platform, system = null, tone = "plain", className }: PlatformTagProps) {
  const { t } = useLingui();
  const platformName = useGamePlatformName();
  if (platform === "emulated" && system) {
    const name = platformName({ platform, system });
    return (
      <span className={cn("l8-ptag", `l8-ptag-${tone}`, "h-[28px] px-2.5", className)} title={name}>
        <span className="sr-only">{name}</span>
        <span aria-hidden="true">{system === "other" ? t`Other` : GAME_SYSTEM_NAMES[system].short}</span>
      </span>
    );
  }
  return (
    <span className={cn("l8-ptag", `l8-ptag-${tone}`, "h-[28px] w-[34px] justify-center px-0", className)}>
      <PlatformIcon platform={platform} size={18} />
    </span>
  );
}
