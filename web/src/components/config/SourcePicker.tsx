import { Badge } from "../ui";
import { cn } from "../../lib/cn";
import { scopeLabel, sourceStatus, type Source } from "../../lib/config";

export function canWriteSettingsFile(source: Source) {
  return source.scope !== "managed" && source.scope !== "legacyLocal" && source.writable
    && (source.status === "present" || source.status === "missing");
}

export function SourcePicker({
  sources,
  selected,
  onSelect,
  zh,
  allLabel,
}: {
  sources: Source[];
  selected: string;
  onSelect: (id: string) => void;
  zh: boolean;
  allLabel?: string;
}) {
  const options = sources.map((source) => {
    const label = scopeLabel(source.scope, zh);
    const repeated = sources.some((other) => other.id !== source.id && other.scope === source.scope);
    return { id: source.id, label, detail: repeated ? source.path.split(/[\\/]/).pop() : undefined, path: source.path };
  });
  if (allLabel) options.unshift({ id: "", label: allLabel, detail: undefined, path: "" });

  return (
    <nav
      aria-label={zh ? "配置作用域" : "Configuration scope"}
      className="flex shrink-0 flex-row gap-1 overflow-x-auto lg:w-[200px] lg:flex-col lg:overflow-visible"
    >
      {options.map(({ id, label, detail, path }) => (
        <button
          key={id}
          type="button"
          title={path || undefined}
          aria-pressed={id === selected}
          onClick={() => onSelect(id)}
          className={cn(
            "flex h-10 min-w-0 shrink-0 flex-col justify-center rounded-full px-4 text-left text-[13px] font-medium transition-colors duration-[var(--dur-short)]",
            id === selected
              ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
              : "text-[var(--color-fg-muted)] hover:bg-[var(--color-hover)] hover:text-[var(--color-fg)]",
          )}
        >
          <span className="truncate">{label}</span>
          {detail && <span className="truncate font-mono text-[10px] opacity-75">{detail}</span>}
        </button>
      ))}
    </nav>
  );
}

export function SourceSummary({ source, zh }: { source: Source; zh: boolean }) {
  return (
    <div className="min-w-0">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-[13px] font-medium text-[var(--color-fg)]">{scopeLabel(source.scope, zh)}</span>
        <Badge tone={source.status === "present" || source.status === "missing" ? "neutral" : "warn"}>
          {sourceStatus(source, zh)}
        </Badge>
        {!canWriteSettingsFile(source) && <Badge tone="neutral">{zh ? "只读" : "Read-only"}</Badge>}
      </div>
      <div className="mt-1 font-mono text-[12px] break-all text-[var(--color-fg-subtle)]">{source.path}</div>
    </div>
  );
}
