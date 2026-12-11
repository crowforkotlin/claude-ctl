import { DEFAULT_PALETTE, PALETTES } from "./palettes";
import { preference, type FontPref, type ThemePref } from "./prefs";

export type Point = { x: number; y: number };
export const FONTS: FontPref[] = ["ChillRoundM", "system"];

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

// Use a transient tint instead of a DOM snapshot; the reference's reveal works in WebKitGTK.
export function reveal(commit: () => void, origin: Point = { x: window.innerWidth - 40, y: 28 }) {
  commit();
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;

  const { x, y } = origin;
  const radius = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y));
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
