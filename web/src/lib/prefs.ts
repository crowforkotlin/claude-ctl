export type Preference = "theme" | "palette" | "font" | "locale" | "sidebar" | "providerScope";
export type ThemePref = "dark" | "light";
export type FontPref = "ChillRoundM" | "system";

const key = (name: Preference) => `claude-ctl.${name}`;

export function preference(name: Preference): string | null {
  try {
    return localStorage.getItem(key(name));
  } catch {
    return null;
  }
}

export function remember(name: Preference, value: string) {
  try {
    localStorage.setItem(key(name), value);
  } catch {
    // Appearance still works when storage is unavailable.
  }
}
