import { useId, useMemo, useState } from "react";

import { DsIcon } from "@/components/ds/ds-icon";
import { TextField } from "@/components/ds/form-fields";
import { cn } from "@/lib/cn";

export interface AutocompleteOption<T extends string> {
  id: T;
  label: string;
  /** Short form shown on the right (and matched too), e.g. "PSP". */
  hint?: string;
  /** Other words that find it ("Nintendo" for "Game Boy"). */
  keywords?: readonly string[];
}

interface AutocompleteProps<T extends string> {
  label: string;
  value: T | null;
  options: readonly AutocompleteOption<T>[];
  onChange: (value: T) => void;
  placeholder?: string;
  emptyText: string;
  autoFocus?: boolean;
}

/** Lower case, without accents, so "megacd" or "mega-cd" finds "Mega-CD". */
function fold(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

/** Every typed word must start a word of the option (its label, short form or keywords). */
function matches<T extends string>(option: AutocompleteOption<T>, query: string): boolean {
  const words = fold([option.label, option.hint ?? "", ...(option.keywords ?? [])].join(" ")).split(" ");
  const joined = words.join("");
  return fold(query)
    .split(" ")
    .filter((part) => part !== "")
    .every((part) => words.some((word) => word.startsWith(part)) || joined.includes(part));
}

/**
 * A text field that filters a list as you type, with the matches listed right below it (inside the page or
 * dialog, so nothing gets clipped). Arrow keys move through the matches, Enter picks one.
 */
export function Autocomplete<T extends string>({
  label,
  value,
  options,
  onChange,
  placeholder,
  emptyText,
  autoFocus = false,
}: AutocompleteProps<T>) {
  const listId = useId();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const shown = useMemo(() => options.filter((option) => matches(option, query)), [options, query]);
  const activeIndex = Math.min(active, Math.max(shown.length - 1, 0));

  const pick = (option: AutocompleteOption<T> | undefined) => {
    if (option) onChange(option.id);
  };

  return (
    <div className="l8-ac">
      <TextField
        label={label}
        icon="search"
        value={query}
        placeholder={placeholder}
        autoFocus={autoFocus}
        autoComplete="off"
        spellCheck={false}
        role="combobox"
        aria-expanded
        aria-controls={listId}
        aria-activedescendant={shown[activeIndex] ? `${listId}-${shown[activeIndex].id}` : undefined}
        onChange={(event) => {
          setQuery(event.target.value);
          setActive(0);
        }}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setActive(Math.min(activeIndex + 1, shown.length - 1));
          } else if (event.key === "ArrowUp") {
            event.preventDefault();
            setActive(Math.max(activeIndex - 1, 0));
          } else if (event.key === "Enter") {
            event.preventDefault();
            pick(shown[activeIndex]);
          }
        }}
      />
      <div id={listId} role="listbox" aria-label={label} className="l8-ac-list">
        {shown.length === 0 ? <div className="l8-ac-empty">{emptyText}</div> : null}
        {shown.map((option, index) => {
          const selected = option.id === value;
          return (
            <div
              key={option.id}
              id={`${listId}-${option.id}`}
              role="option"
              aria-selected={selected}
              className={cn("l8-menu-item", index === activeIndex && "is-hover", selected && "is-on")}
              onMouseEnter={() => setActive(index)}
              onClick={() => pick(option)}
            >
              <span className="l8-menu-label">{option.label}</span>
              {option.hint ? <span className="l8-menu-hint">{option.hint}</span> : null}
              {selected ? <DsIcon name="check" size={16} /> : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}
