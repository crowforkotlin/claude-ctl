const usesCommand = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);

export const MOD_LABEL = usesCommand ? "⌘" : "Ctrl";

export function isShortcut(event: KeyboardEvent): boolean {
  return !event.defaultPrevented && !event.isComposing && !event.repeat && !event.altKey && !event.shiftKey && (
    usesCommand ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
  );
}
