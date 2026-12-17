import { useEffect, useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { cn } from "../../lib/cn";
import { useLocale } from "../../lib/i18n";
import { Button, Input, Kbd } from "../ui";

export type Command = { id: string; label: string; group: string; run: () => void };

export function CommandPalette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const { t } = useLocale();
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const listId = useId();
  const activeRef = useRef<HTMLButtonElement>(null);
  const q = query.trim().toLowerCase();
  const results = q ? commands.filter((a) => a.label.toLowerCase().includes(q)) : commands;
  const active = Math.min(cursor, Math.max(0, results.length - 1));

  const run = (index: number) => {
    const item = results[index];
    if (!item) return;
    // Commit the closed palette first so a reveal command does not capture the dialog.
    flushSync(onClose);
    item.run();
  };

  useEffect(() => {
    activeRef.current?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <div
      className="scrim-in fixed inset-0 z-50 flex items-start justify-center bg-[var(--color-overlay)] px-4 pt-[12vh]"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        role="dialog" aria-modal="true" aria-label={t.shell.commandPalette}
        className="glass-strong dialog-in flex max-h-[70vh] w-full max-w-[560px] flex-col overflow-hidden rounded-[var(--radius-xl)]"
      >
        <div className="border-b border-[var(--color-border)] p-3">
          <Input
            autoFocus role="combobox" aria-label={t.shell.commandPalette}
            aria-controls={listId} aria-expanded="true"
            aria-activedescendant={results.length ? `${listId}-${active}` : undefined}
            placeholder={t.shell.searchPlaceholder}
            value={query}
            onChange={(e) => { setQuery(e.target.value); setCursor(0); }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setCursor(Math.min(active + 1, Math.max(0, results.length - 1)));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setCursor(Math.max(active - 1, 0));
              } else if (e.key === "Enter") {
                e.preventDefault();
                run(active);
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                onClose();
              } else if (e.key === "Tab") {
                e.preventDefault();
              }
            }}
          />
        </div>
        {results.length === 0 && (
          <div role="status" className="px-3 py-6 text-center text-[12px] text-[var(--color-fg-subtle)]">{t.shell.noResults}</div>
        )}
        <div id={listId} role="listbox" aria-label={t.shell.commandPalette} className="min-h-0 flex-1 overflow-y-auto p-1.5">
          {results.map((item, i) => (
            <div key={item.id} role="presentation" ref={i === active ? (el) => { activeRef.current = el?.querySelector("button") ?? null; } : undefined}>
              <Button
                id={`${listId}-${i}`} variant="ghost" role="option" tabIndex={-1} aria-selected={i === active}
                onMouseDown={(e) => e.preventDefault()}
                onMouseEnter={() => setCursor(i)}
                onClick={() => run(i)}
                className={cn(
                  "flex h-[34px] w-full justify-start gap-3 rounded-[var(--radius-md)] px-3 text-left text-[13px] font-normal",
                  i === active
                    ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
                    : "text-[var(--color-fg-muted)]",
                )}
              >
                <span className="min-w-0 flex-1 truncate">{item.label}</span>
                <span className="shrink-0 text-[11px] text-[var(--color-fg-subtle)]">{item.group}</span>
              </Button>
            </div>
          ))}
        </div>
        <div className="flex items-center gap-1.5 border-t border-[var(--color-border)] px-3 py-2 text-[11px] text-[var(--color-fg-subtle)]">
          <Kbd>↑</Kbd><Kbd>↓</Kbd><span>{t.shell.paletteMove}</span>
          <Kbd>Enter</Kbd><span>{t.shell.paletteRun}</span>
          <Kbd>Esc</Kbd><span>{t.shell.paletteClose}</span>
        </div>
      </div>
    </div>
  );
}
