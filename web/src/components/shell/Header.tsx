import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Check, ChevronDown, FolderOpen, Globe, Moon, Palette as PaletteIcon, Search, Sun } from "lucide-react";
import { FONTS, paletteById, type Point } from "../../lib/appearance";
import { MOD_LABEL, shortcutLabel } from "../../lib/chord";
import { cn } from "../../lib/cn";
import { LOCALES, LOCALE_LABEL, useLocale, type Locale } from "../../lib/i18n";
import { PALETTES } from "../../lib/palettes";
import type { FontPref, ThemePref } from "../../lib/prefs";
import { Button, IconButton, Kbd } from "../ui";
import type { PageId } from "./Sidebar";

type HeaderProps = {
  page: PageId;
  project: string;
  onChooseProject: () => void;
  disabled?: boolean;
  onOpenPalette: () => void;
  palette: string;
  onPalette: (id: string, origin?: Point) => void;
  theme: ThemePref;
  onTheme: (theme: ThemePref, origin?: Point) => void;
  font: FontPref;
  onFont: (font: FontPref) => void;
  onLocale: (locale: Locale) => void;
};

function clickPoint(e: React.MouseEvent<HTMLButtonElement>): Point | undefined {
  if (e.detail > 0) return { x: e.clientX, y: e.clientY };
  const rect = e.currentTarget.getBoundingClientRect();
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
}

export function Header({
  page, project, onChooseProject, disabled, onOpenPalette,
  palette, onPalette, theme, onTheme, font, onFont, onLocale,
}: HeaderProps) {
  const { locale, t } = useLocale();
  const [menu, setMenu] = useState<"locale" | "palette" | null>(null);
  const localeRef = useRef<HTMLDivElement>(null);
  const paletteRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    const ref = menu === "locale" ? localeRef : paletteRef;
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) setMenu(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || !ref.current?.contains(document.activeElement)) return;
      e.preventDefault();
      setMenu(null);
      ref.current.querySelector("button")?.focus();
    };
    window.addEventListener("pointerdown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  const active = paletteById(palette);
  const themeLabel = `${t.shell.theme}: ${theme === "dark" ? t.shell.themeDark : t.shell.themeLight}`;
  const paletteLabel = `${t.shell.palette}: ${locale === "zh" ? active.zh : active.en}`;
  const projectLabel = project ? `${t.shell.chooseProject}: ${project}` : t.shell.chooseProject;

  return (
    <header className="relative z-40 flex h-[56px] shrink-0 items-center gap-2 bg-[var(--color-bg)] px-4">
      <span className="max-w-[28%] shrink-0 truncate text-[13px] font-medium text-[var(--color-fg-muted)]">{t.nav[page]}</span>
      <Button
        size="sm" variant="default" disabled={disabled} onClick={onChooseProject}
        title={projectLabel} aria-label={projectLabel}
        className="h-9 max-w-[360px] min-w-10 justify-start gap-2 border-[var(--color-border)] px-2.5 text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)]"
      >
        <FolderOpen size={15} className="shrink-0" />
        <span className="min-w-0 truncate font-mono">{project || t.shell.project}</span>
      </Button>

      <div className="ml-auto flex shrink-0 items-center gap-1.5">
        <Button
          size="sm" onClick={() => { setMenu(null); onOpenPalette(); }}
          aria-label={t.shell.commandPalette} aria-keyshortcuts={MOD_LABEL === "Ctrl" ? "Control+k" : "Meta+k"}
          className="h-9 gap-2 border-[var(--color-border)] pl-3 pr-2 text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)] hover:text-[var(--color-fg)]"
        >
          <Search size={14} />
          <span className="hidden text-[var(--color-fg-subtle)] lg:inline">{t.shell.commandPaletteHint}</span>
          <Kbd>{shortcutLabel("K")}</Kbd>
        </Button>

        <div className="relative" ref={localeRef}>
          <IconButton
            label={`${t.shell.language}: ${LOCALE_LABEL[locale]}`}
            onClick={() => setMenu((v) => v === "locale" ? null : "locale")}
            active={menu === "locale"} aria-expanded={menu === "locale"}
            className="h-9 w-9 border border-[var(--color-border)] hover:bg-[var(--color-hover)] hover:text-[var(--color-fg)]"
          >
            <Globe size={16} />
          </IconButton>
          {menu === "locale" && (
            <div className="dialog-in glass-strong absolute right-0 top-11 z-50 min-w-[180px] rounded-[var(--radius-lg)] p-2">
              {LOCALES.map((l) => (
                <Button
                  key={l} variant="ghost" aria-pressed={locale === l}
                  onClick={() => { onLocale(l); setMenu(null); localeRef.current?.querySelector("button")?.focus(); }}
                  className={cn(
                    "flex h-auto w-full justify-start gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left text-[13px] font-normal",
                    l === locale
                      ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
                      : "text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)]",
                  )}
                >
                  <span className="flex h-4 w-4 items-center justify-center">{l === locale && <Check size={14} />}</span>
                  {LOCALE_LABEL[l]}
                </Button>
              ))}
            </div>
          )}
        </div>

        <div className="relative" ref={paletteRef}>
          <Button
            size="sm" title={paletteLabel} aria-label={paletteLabel} aria-expanded={menu === "palette"}
            onClick={() => setMenu((v) => v === "palette" ? null : "palette")}
            className={cn(
              "h-9 gap-1.5 border-[var(--color-border)] px-2.5 text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)]",
              menu === "palette" && "bg-[var(--color-accent-soft)] text-[var(--m3-on-primary-container)]",
            )}
          >
            <span className="flex gap-0.5">
              {[active.light.primary, active.light.tertiary, active.dark.primary].map((color, i) => (
                <span
                  key={i}
                  className="h-3.5 w-3.5 rounded-full transition-[background-color] duration-[var(--dur-medium)] ease-[var(--ease-emphasized)]"
                  style={{ background: color }}
                />
              ))}
            </span>
            <ChevronDown size={13} />
          </Button>
          {menu === "palette" && (
            <div className="dialog-in glass-strong absolute right-0 top-11 z-50 max-h-[calc(100dvh-60px)] w-[248px] overflow-y-auto rounded-[var(--radius-lg)] p-2">
              <div className="flex items-center gap-1.5 px-2 py-1.5 text-[11px] uppercase tracking-wide text-[var(--color-fg-subtle)]">
                <PaletteIcon size={12} />
                {t.shell.palette}
              </div>
              {PALETTES.map((p, i) => (
                <Button
                  key={p.id} variant="ghost" aria-pressed={p.id === palette}
                  onClick={(e) => {
                    const origin = clickPoint(e);
                    // Close the menu before the reveal snapshots the outgoing frame.
                    flushSync(() => setMenu(null));
                    onPalette(p.id, origin);
                    paletteRef.current?.querySelector("button")?.focus();
                  }}
                  className={cn(
                    "list-in flex h-auto w-full justify-start gap-2.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[13px] font-normal",
                    p.id === palette
                      ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
                      : "text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)]",
                  )}
                  style={{ ["--list-index" as string]: i }}
                >
                  <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-[var(--color-surface-2)]">
                    <span className="h-4 w-4 rounded-full" style={{ background: p.light.primary }} />
                  </span>
                  <span className="min-w-0 flex-1 truncate">{locale === "zh" ? p.zh : p.en}</span>
                  {p.id === palette && <Check size={14} />}
                </Button>
              ))}
              <div className="mt-1 border-t border-[var(--color-border)] px-2 py-1.5 text-[11px] uppercase tracking-wide text-[var(--color-fg-subtle)]">
                {t.shell.font}
              </div>
              {FONTS.map((f) => (
                <Button
                  key={f} variant="ghost" aria-pressed={f === font}
                  className={cn(
                    "flex h-8 w-full justify-start gap-2 rounded-[var(--radius-sm)] px-2 text-left text-[13px] font-normal",
                    f === font
                      ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
                      : "text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)]",
                  )}
                  onClick={() => { onFont(f); setMenu(null); paletteRef.current?.querySelector("button")?.focus(); }}
                >
                  <span className="flex h-4 w-4 items-center justify-center">{f === font && <Check size={14} />}</span>
                  {f === "system" ? t.shell.systemFont : "ChillRoundM"}
                </Button>
              ))}
            </div>
          )}
        </div>

        <IconButton
          label={themeLabel}
          className="h-9 w-9 border border-[var(--color-border)] hover:bg-[var(--color-hover)] hover:text-[var(--color-fg)]"
          onClick={(e) => onTheme(theme === "dark" ? "light" : "dark", clickPoint(e))}
        >
          {([["light", Sun], ["dark", Moon]] as const).map(([key, Glyph]) => (
            <span
              key={key} aria-hidden="true"
              className={cn(
                "absolute flex transition-[opacity,transform] duration-[var(--dur-medium)] ease-[var(--ease-emphasized)]",
                theme === key ? "scale-100 opacity-100" : "scale-75 opacity-0",
              )}
            >
              <Glyph size={16} />
            </span>
          ))}
        </IconButton>
      </div>
    </header>
  );
}
