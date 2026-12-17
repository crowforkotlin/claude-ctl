import { DEFAULT_PALETTE, PALETTES } from "./palettes";
import { preference, type FontPref, type ThemePref } from "./prefs";

export type Point = { x: number; y: number };
export type RevealDirection = "expand" | "contract";
export const FONTS: FontPref[] = ["ChillRoundM", "system"];

/** Part of the radius the soft edge fades over, matching Telegram's ThemeRevealView. */
const SOFT_EDGE = 0.4;
let revealSequence = 0;

// WebKitGTK hangs in startViewTransition when its DMA-BUF renderer is disabled;
// inside Tauri we start disabled and enable it once the backend confirms it is safe.
let viewTransitionsEnabled = typeof window === "undefined" || !("__TAURI_INTERNALS__" in window);

export function setViewTransitionsEnabled(enabled: boolean) {
  viewTransitionsEnabled = enabled;
}

export function paletteById(id: string | null) {
  return PALETTES.find((p) => p.id === id) ?? PALETTES.find((p) => p.id === DEFAULT_PALETTE)!;
}

export function loadAppearance() {
  return {
    palette: paletteById(preference("palette")).id,
    theme: preference("theme") === "dark" ? "dark" : "light",
    font: preference("font") === "system" ? "system" : "ChillRoundM",
  } as const;
}

export function applyAppearance(palette: string, theme: ThemePref, font: FontPref) {
  const root = document.documentElement;
  root.dataset.palette = palette;
  root.dataset.tone = theme;
  root.dataset.theme = theme;
  root.dataset.font = font;
}

/**
 * Telegram's day/night reveal: the outgoing frame is replaced by the incoming
 * one through a soft-edged circle that grows from (or shrinks into) the press
 * point. View Transitions provides the real old/new snapshots; the mask and
 * animation live in app.css (`data-vt` on the root).
 *
 * `expand`: the new theme grows from the point (going dark, picking a palette).
 * `contract`: the old theme shrinks into the point (going light).
 */
export function reveal(
  commit: () => void,
  origin: Point = { x: window.innerWidth - 40, y: 28 },
  direction: RevealDirection = "expand",
) {
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    commit();
    return;
  }

  const { x, y } = origin;
  const radius = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y));
  const root = document.documentElement;

  if (viewTransitionsEnabled && typeof document.startViewTransition === "function" && document.visibilityState !== "hidden") {
    const sequence = ++revealSequence;
    // Includes the feather so the opaque part reaches the far corner at the end.
    root.style.setProperty("--vt-x", `${x}px`);
    root.style.setProperty("--vt-y", `${y}px`);
    root.style.setProperty("--vt-cover", `${radius / (1 - SOFT_EDGE)}px`);

    let timer = 0;
    const cleanup = () => {
      if (sequence !== revealSequence) return;
      window.clearTimeout(timer);
      delete root.dataset.vt;
      root.style.removeProperty("--vt-x");
      root.style.removeProperty("--vt-y");
      root.style.removeProperty("--vt-cover");
    };
    try {
      const transition = document.startViewTransition(() => {
        root.dataset.vt = direction;
        commit();
      });
      transition.finished.catch(() => {}).finally(cleanup);
      // Belt and braces: a transition that never finishes must not leave the
      // root marked as animating.
      timer = window.setTimeout(cleanup, 1500);
      return;
    } catch {
      cleanup();
      commit();
      return;
    }
  }

  // Fallback when View Transitions is unavailable or unsafe (software-rendered
  // WebKitGTK): a neutral disc grows from the press point and fades over the
  // palette that was already swapped.
  commit();
  const disc = document.createElement("div");
  disc.className = "theme-disc";
  disc.setAttribute("aria-hidden", "true");
  disc.style.setProperty("--disc-x", `${x}px`);
  disc.style.setProperty("--disc-y", `${y}px`);
  disc.style.setProperty("--disc-r", `${radius}px`);
  disc.addEventListener("animationend", () => disc.remove(), { once: true });
  window.setTimeout(() => disc.remove(), 1200);
  document.body.appendChild(disc);
}
