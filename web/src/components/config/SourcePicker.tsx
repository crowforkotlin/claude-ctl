import { useId, useState } from "react";
import { ChevronDown } from "lucide-react";
import { Badge, Button, Collapse } from "../ui";
import { cn } from "../../lib/cn";
import { scopeLabel, sourceStatus, type Scope, type Source } from "../../lib/config";

const scopeHints: Record<Scope, readonly [string, string]> = {
  user: ["你的通用设置，适用于使用同一 Claude 配置目录的项目。", "Your defaults for projects that use this Claude configuration directory."],
  project: ["当前启动目录的共享设置。提交这个文件后，团队成员也能使用；不要在这里放凭据。", "Shared settings for the launch directory. Commit the file to share it with teammates; keep credentials out."],
  local: ["只供你在这个项目中使用，通常位于 Git 主检出目录。请确保这个文件不被 Git 跟踪。", "Personal overrides for this project, usually in the main Git checkout. Keep the file out of Git."],
  legacyLocal: ["旧版留在启动目录的本地设置，仍参与磁盘预览，但此处不写入。", "Older local settings from the launch directory. Included in the disk preview, but not editable here."],
  managed: ["由组织管理员下发。应用只显示可读取的磁盘文件，不允许修改。", "Set by your organization. This app shows accessible policy files and does not edit them."],
};

const describedScopes = [
  ["user", "~/.claude/settings.json"],
  ["project", ".claude/settings.json"],
  ["local", ".claude/settings.local.json"],
  ["managed", "managed-settings.json"],
] as const;

export function ScopeGuide({ zh }: { zh: boolean }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <div>
      <Button size="sm" variant="ghost" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <ChevronDown size={14} className={cn("transition-transform motion-reduce:transition-none", open && "rotate-180")} />
        {zh ? "这些配置范围有什么区别？" : "What do the configuration scopes mean?"}
      </Button>
      <div id={id}>
        <Collapse open={open}>
          <div inert={!open} className="mt-2 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-4 text-[12px] leading-relaxed text-[var(--color-fg-muted)]">
            <dl className="grid gap-3 sm:grid-cols-2">
              {describedScopes.map(([scope, path]) => (
                <div key={scope} className="min-w-0">
                  <dt className="font-medium text-[var(--color-fg)]">{scopeLabel(scope, zh)}</dt>
                  <dd><code className="font-mono [overflow-wrap:anywhere]">{path}</code> · {scopeHints[scope][zh ? 0 : 1]}</dd>
                </div>
              ))}
            </dl>
            <p className="mt-3 border-t border-[var(--color-border)] pt-3">{zh
              ? "普通值的优先级从高到低：组织托管 → --settings → 项目本地 → 项目共享 → 用户。权限列表等有单独的合并规则。使用 CLAUDE_CONFIG_DIR 或 Git worktree 时，以下方显示的实际路径为准。"
              : "For ordinary values, highest to lowest: Managed → --settings → Local → Project → User. Permission lists and some other settings merge differently. See the actual path below when using CLAUDE_CONFIG_DIR or a Git worktree."}</p>
          </div>
        </Collapse>
      </div>
    </div>
  );
}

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

export function SourceSummary({ source, zh, explainScope = false }: { source: Source; zh: boolean; explainScope?: boolean }) {
  return (
    <div className="min-w-0">
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-[13px] font-medium text-[var(--color-fg)]">{scopeLabel(source.scope, zh)}</span>
        <Badge tone={source.status === "present" ? "ok" : source.status === "missing" ? "neutral" : "warn"}>
          {sourceStatus(source, zh)}
        </Badge>
        {!canWriteSettingsFile(source) && <Badge tone="neutral">{zh ? "只读" : "Read-only"}</Badge>}
      </div>
      <div className="mt-1 font-mono text-[12px] break-all text-[var(--color-fg-subtle)]">{source.path}</div>
      {explainScope && <p className="mt-1 text-[12px] leading-relaxed text-[var(--color-fg-muted)]">{scopeHints[source.scope][zh ? 0 : 1]}</p>}
    </div>
  );
}
