const usesCommand = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);

export const MOD_LABEL = usesCommand ? "⌘" : "Ctrl";

/** Display label for a modified shortcut, e.g. `Ctrl+K` on Linux/Windows and `⌘K` on macOS. */
export function shortcutLabel(key: string): string {
  return usesCommand ? `⌘${key}` : `Ctrl+${key}`;
}

export function isShortcut(event: KeyboardEvent): boolean {
  return !event.defaultPrevented && !event.isComposing && !event.repeat && !event.altKey && !event.shiftKey && (
    usesCommand ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
  );
}
