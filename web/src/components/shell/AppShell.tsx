import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { applyAppearance, loadAppearance, paletteById, reveal, setViewTransitionsEnabled, type Point } from "../../lib/appearance";
import { isShortcut } from "../../lib/chord";
import { LocaleContext, LOCALE_LABEL, loadLocale, strings, type Locale } from "../../lib/i18n";
import { PALETTES } from "../../lib/palettes";
import { preference, remember, type FontPref, type ThemePref } from "../../lib/prefs";
import { topmostDialog } from "../ui";
import { ToastHost } from "../ui/ToastHost";
import { CommandPalette, type Command } from "./CommandPalette";
import { Header } from "./Header";
import { NAV, Sidebar, type PageId } from "./Sidebar";

export type { PageId } from "./Sidebar";

export function AppShell({ page, onNavigate, project, onChooseProject, onRefresh, disabled, children }: {
  page: PageId;
  onNavigate: (page: PageId) => void;
  project: string;
  onChooseProject: () => void;
  onRefresh: () => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  const [appearance, setAppearance] = useState(loadAppearance);
  const { palette, theme, font } = appearance;
  const [locale, setLocaleState] = useState(loadLocale);
  const [collapsed, setCollapsed] = useState(() => preference("sidebar") === "1");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const returnFocus = useRef<HTMLElement | null>(null);
  const t = strings(locale);

  useLayoutEffect(() => {
    applyAppearance(palette, theme, font);
    remember("theme", theme);
    remember("palette", palette);
    remember("font", font);
  }, [palette, theme, font]);

  useLayoutEffect(() => {
    document.documentElement.lang = locale === "zh" ? "zh-CN" : "en";
  }, [locale]);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    void invoke<boolean>("native_view_transitions")
      .then(setViewTransitionsEnabled)
      .catch(() => setViewTransitionsEnabled(true));
  }, []);

  useEffect(() => remember("sidebar", collapsed ? "1" : "0"), [collapsed]);

  const setLocale = (value: Locale) => {
    remember("locale", value);
    setLocaleState(value);
  };

  const setTheme = (value: ThemePref, origin?: Point) => {
    if (value !== theme) {
      reveal(
        () => flushSync(() => setAppearance((current) => ({ ...current, theme: value }))),
        origin,
        // Telegram: to dark the new theme grows outward; to light the old theme shrinks inward.
        value === "dark" ? "expand" : "contract",
      );
    }
  };

  const setPalette = (id: string, origin?: Point) => {
    const value = paletteById(id).id;
    if (value !== palette) {
      reveal(() => flushSync(() => setAppearance((current) => ({ ...current, palette: value }))), origin, "expand");
    }
  };

  const setFont = (value: FontPref) => setAppearance((current) => ({ ...current, font: value }));

  function openPalette() {
    if (paletteOpen || hasModal()) return;
    returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setPaletteOpen(true);
  }

  useLayoutEffect(() => {
    if (!paletteOpen && returnFocus.current) {
      returnFocus.current.focus({ preventScroll: true });
      returnFocus.current = null;
    }
  }, [paletteOpen]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!isShortcut(event)) return;
      const key = event.key.toLowerCase();
      if (key === "k") {
        if (paletteOpen) {
          event.preventDefault();
          setPaletteOpen(false);
        } else if (!hasModal()) {
          event.preventDefault();
          openPalette();
        }
        return;
      }
      if (paletteOpen || hasModal()) return;
      if (key === "b") {
        event.preventDefault();
        setCollapsed((value) => !value);
        return;
      }
      const target = key === "," ? "settings" : /^[1-9]$/.test(key) ? NAV[Number(key) - 1]?.page : undefined;
      if (target) {
        event.preventDefault();
        onNavigate(target);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onNavigate, paletteOpen]);

  const otherLocale = locale === "zh" ? "en" : "zh";
  const commands: Command[] = [
    ...(!disabled ? [
      { id: "choose", label: t.shell.chooseProject, group: t.shell.shortcuts, run: onChooseProject },
      { id: "refresh", label: t.common.refresh, group: t.shell.shortcuts, run: onRefresh },
    ] : []),
    ...NAV.map(({ page: target }) => ({ id: target, label: t.nav[target], group: t.shell.navigate, run: () => onNavigate(target) })),
    { id: "dark", label: `${t.shell.theme}: ${t.shell.themeDark}`, group: t.shell.shortcuts, run: () => setTheme("dark") },
    { id: "light", label: `${t.shell.theme}: ${t.shell.themeLight}`, group: t.shell.shortcuts, run: () => setTheme("light") },
    { id: "language", label: `${t.shell.language}: ${LOCALE_LABEL[otherLocale]}`, group: t.shell.shortcuts, run: () => setLocale(otherLocale) },
    ...PALETTES.map((p) => ({ id: p.id, label: locale === "zh" ? p.zh : p.en, group: t.shell.palette, run: () => setPalette(p.id) })),
  ];

  return (
    <LocaleContext.Provider value={locale}>
      <div className="flex h-full w-full" inert={paletteOpen}>
        <Sidebar page={page} collapsed={collapsed} onToggle={() => setCollapsed((v) => !v)} onNavigate={onNavigate} />
        <div className="flex min-w-0 flex-1 flex-col">
          <Header
            page={page} project={project} onChooseProject={onChooseProject} disabled={disabled}
            onOpenPalette={openPalette}
            palette={palette} onPalette={setPalette} theme={theme} onTheme={setTheme}
            font={font} onFont={setFont} onLocale={setLocale}
          />
          {children}
        </div>
      </div>
      {paletteOpen && <CommandPalette commands={commands} onClose={() => setPaletteOpen(false)} />}
      <ToastHost />
    </LocaleContext.Provider>
  );
}

function hasModal() {
  return topmostDialog() !== null;
}
