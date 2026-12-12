import { useState, type FormEvent } from "react";
import { Check, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import { PageContainer } from "../components/shell/PageContainer";
import { canWriteSettingsFile, ScopeGuide, SourcePicker, SourceSummary } from "../components/config/SourcePicker";
import { isJsonObject, MASK, SettingRow, valueAt } from "../components/config/SettingRow";
import { Badge, Banner, Button, Card, Dialog, EmptyState, Field, IconButton, Input, SearchInput, Select } from "../components/ui";
import { scopeLabel, sourceStatus, type ConfigPageProps, type PermissionRow, type Source } from "../lib/config";

const decisions = ["deny", "ask", "allow"] as const;
type Decision = PermissionRow["decision"];
const decisionLabel = (decision: Decision, zh: boolean) => zh
  ? { deny: "拒绝", ask: "询问", allow: "允许" }[decision]
  : { deny: "Deny", ask: "Ask", allow: "Allow" }[decision];

function statusInfo(status: PermissionRow["status"], zh: boolean) {
  switch (status) {
    case "included": return { label: zh ? "计入磁盘预览" : "Included in disk preview", tone: "ok" } as const;
    case "needsTrust": return { label: zh ? "需要工作区信任" : "Needs workspace trust", tone: "warn" } as const;
    case "managedOnly": return { label: zh ? "被仅限托管规则的策略排除" : "Excluded by managed-only policy", tone: "warn" } as const;
    case "unknown": return { label: zh ? "适用情况未知" : "Applicability unknown", tone: "neutral" } as const;
  }
}

function ruleIsValid(text: string) {
  const raw = text.trim();
  const boundary = raw.indexOf("(");
  const tool = boundary === -1 ? raw : raw.slice(0, boundary);
  return !!tool && !/[^A-Za-z0-9_*-]/.test(tool) && !/[\0\r\n]/.test(raw)
    && (boundary === -1 || raw.endsWith(")"));
}

function ruleError(text: string, zh: boolean): string | undefined {
  if (text.includes(MASK)) return zh
    ? "请替换预览中的隐藏占位符。"
    : "Replace the masked placeholder from the preview.";
  if (!ruleIsValid(text)) return zh
    ? "请输入工具名或带括号的匹配规则，例如 Read 或 Read(./docs/**)。"
    : "Enter a tool name or a pattern in parentheses, such as Read or Read(./docs/**).";
}

type EditorProps = Pick<ConfigPageProps, "zh" | "save" | "reveal">;

export function Permissions({ snapshot, zh, refresh, save, reveal }: ConfigPageProps) {
  const [selected, setSelected] = useState("");
  const [query, setQuery] = useState("");
  const [adding, setAdding] = useState(false);
  const [expanded, setExpanded] = useState<string>();
  const sources = snapshot.sources.filter((source) => source.kind === "settings");
  const source = sources.find((item) => item.id === selected);
  const byId = new Map(sources.map((item) => [item.id, item]));
  const writable = source ? (canWriteSettingsFile(source) ? [source] : []) : sources.filter(canWriteSettingsFile);
  const scoped = snapshot.permissions.filter((row) => !source || row.sourceId === source.id);
  const term = query.trim().toLowerCase();
  const filtered = scoped.filter((row) => row.rule.toLowerCase().includes(term));
  const settings = snapshot.definitions.filter((definition) => definition.page === "permissions" && definition.kind !== "rules");
  const issues = (source ? [source] : sources).filter((item) => item.issue);
  const editorKey = JSON.stringify([snapshot.generation, source?.id]);
  const openAdd = () => { setExpanded(undefined); setAdding(true); };

  return (
    <PageContainer
      title={zh ? "权限" : "Permissions"}
      description={zh
        ? "查看各文件中的工具权限规则。这里只预览磁盘配置，不代表运行中的会话会如何判定。"
        : "Review tool permission rules by file. This disk preview does not predict how a running session will decide."}
      actions={
        <>
          <Button variant="ghost" size="sm" onClick={refresh}><RotateCcw size={14} />{zh ? "刷新" : "Refresh"}</Button>
          <Button variant="primary" size="sm" disabled={writable.length === 0} onClick={openAdd}>
            <Plus size={14} />{zh ? "添加规则" : "Add rule"}
          </Button>
        </>
      }
    >
      <ScopeGuide zh={zh} />
      <div className="flex flex-col gap-6 lg:flex-row">
        <SourcePicker sources={sources} selected={source?.id ?? ""} zh={zh} allLabel={zh ? "所有范围" : "All scopes"}
          onSelect={(id) => { setSelected(id); setExpanded(undefined); setAdding(false); }} />
        <div className="flex min-w-0 flex-1 flex-col gap-4">
          {(source || issues.length > 0) && (
            <div className="section-enter flex flex-col gap-3" key={JSON.stringify([source?.id, source?.path, source?.status, source?.writable, issues.map((item) => [item.id, item.issue])])}>
              {source && <SourceSummary source={source} zh={zh} explainScope />}
              {issues.map((item) => <Banner tone="warn" key={item.id}>
                {!source && <div className="font-mono [overflow-wrap:anywhere]">{item.path}</div>}
                {item.issue}
              </Banner>)}
            </div>
          )}
          <Banner>{zh
            ? "规则按拒绝 → 询问 → 允许的顺序判定。此预览不包含启动参数、会话规则或未读取的组织策略。"
            : "Rules are checked in this order: Deny → Ask → Allow. Launch flags, session rules, and unseen organization policy are not part of this preview."}</Banner>
          <SearchInput value={query} onChange={setQuery} className="max-w-[360px]" placeholder={zh ? "搜索规则预览" : "Search rule previews"} />

          {filtered.length === 0 ? (
            <EmptyState
              title={term ? (zh ? "没有匹配的规则" : "No matching rules") : (zh ? "此范围没有权限规则" : "No permission rules in this scope")}
              desc={writable.length === 0 && !term ? (zh ? "当前范围没有可写文件。" : "There are no writable files in this scope.") : undefined}
              action={!term && writable.length > 0 && <Button variant="primary" size="sm" onClick={openAdd}><Plus size={14} />{zh ? "添加规则" : "Add rule"}</Button>}
            />
          ) : (
            <div className="flex flex-col gap-5">
              {decisions.map((decision) => {
                const rows = filtered.filter((row) => row.decision === decision);
                if (!rows.length) return null;
                return (
                  <section key={decision} className="flex flex-col gap-2">
                    <h2 className="px-1 text-[12px] font-medium uppercase tracking-[0.08em] text-[var(--color-fg-subtle)]">
                      {decisionLabel(decision, zh)} <span className="ml-1 tabular-nums">{rows.length}</span>
                    </h2>
                    <div className="divide-y divide-[var(--color-border)]">
                      {rows.map((row) => {
                        const key = JSON.stringify([snapshot.generation, row.sourceId, row.decision, row.index]);
                        return <RuleRow key={key} {...{ row, zh, save, reveal }} source={byId.get(row.sourceId)}
                          expanded={expanded === key} onToggle={() => setExpanded(expanded === key ? undefined : key)} />;
                      })}
                    </div>
                  </section>
                );
              })}
            </div>
          )}

          {!source && sources.length > 0 && settings.length > 0 && (
            <p className="px-1 text-[12px] text-[var(--color-fg-subtle)]">{zh
              ? "选择具体范围可查看默认权限模式及其他权限设置。"
              : "Select a scope to view its default permission mode and other permission settings."}</p>
          )}
          {source && settings.length > 0 && (
            <div key={editorKey}>
              <Card flush title={zh ? "其他权限设置" : "Other permission settings"}>
                {settings.map((definition, index) => (
                  <SettingRow key={definition.key} {...{ source, sources, zh, reveal, save, definition, index }}
                    preview={snapshot.settings.find((item) => item.key === definition.key)} />
                ))}
              </Card>
            </div>
          )}
        </div>
      </div>
      {adding && <AddRule key={editorKey} sources={writable} presetSource={source?.id} {...{ zh, save }} onClose={() => setAdding(false)} />}
    </PageContainer>
  );
}

function RuleRow({ row, source, expanded, onToggle, zh, save, reveal }: EditorProps & {
  row: PermissionRow;
  source: Source | undefined;
  expanded: boolean;
  onToggle: () => void;
}) {
  const [removing, setRemoving] = useState(false);
  const status = statusInfo(row.status, zh);
  const writable = !!source && canWriteSettingsFile(source);
  const masked = row.rule.includes(MASK);
  const path = ["permissions", row.decision, String(row.index)];

  async function remove() {
    if (!source || !writable || removing) return;
    setRemoving(true);
    try {
      await save(source.id, { kind: "remove", path });
    } finally {
      setRemoving(false);
    }
  }

  return (
    <div className="group">
      <div className="flex min-h-[44px] items-center gap-3 px-1 py-2 hover:bg-[var(--color-hover)]">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[13px] text-[var(--color-fg)]">
            <code className="min-w-0 font-mono [overflow-wrap:anywhere]">{row.rule}</code>
            <Badge>{source ? scopeLabel(source.scope, zh) : row.sourceId}</Badge>
            <Badge tone={status.tone}>{status.label}</Badge>
            {!writable && <Badge>{zh ? "只读" : "Read-only"}</Badge>}
          </div>
          <div className="mt-0.5 font-mono text-[11px] [overflow-wrap:anywhere] text-[var(--color-fg-subtle)]">{source?.path}</div>
        </div>
        <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100">
          {writable && (
            <>
              <IconButton className="h-8 w-8" label={zh ? "编辑规则" : "Edit rule"} disabled={removing} onClick={onToggle} aria-expanded={expanded}>
                <Pencil size={14} />
              </IconButton>
              <IconButton className="h-8 w-8" label={zh ? "删除规则" : "Delete rule"} disabled={removing}
                onClick={() => void remove()}><Trash2 size={14} /></IconButton>
            </>
          )}
        </div>
      </div>
      {expanded && source && writable && <RuleEditor {...{ row, source, zh, save, reveal, masked, path }} onClose={onToggle} />}
    </div>
  );
}

function RuleEditor({ row, source, masked, path, zh, save, reveal, onClose }: EditorProps & {
  row: PermissionRow;
  source: Source;
  masked: boolean;
  path: string[];
  onClose: () => void;
}) {
  const [original, setOriginal] = useState<string>();
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  async function showRule() {
    setError(undefined);
    setBusy(true);
    try {
      const raw = await reveal(source.id, path);
      const value: unknown = raw === null ? undefined : JSON.parse(raw);
      if (typeof value !== "string") setError(zh ? "此条目不是字符串。" : "This entry is not a string.");
      else { setOriginal(value); setText(value); }
    } catch {
      setError(zh ? "无法显示规则。" : "Could not reveal this rule.");
    } finally {
      setBusy(false);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (editorDisabled) return;
    const validationError = ruleError(text, zh);
    if (validationError) { setError(validationError); return; }
    setError(undefined);
    setBusy(true);
    try {
      if (await save(source.id, { kind: "set", path, json: JSON.stringify(text.trim()) })) onClose();
    } finally {
      setBusy(false);
    }
  }

  const editorDisabled = busy || !text.trim() || text.trim() === original?.trim();
  return (
    <form onSubmit={(e) => void submit(e)} className="mb-3 flex flex-col gap-2 rounded-[var(--radius-lg)] border border-[var(--color-border)] p-4">
      <div className="font-mono text-[11px] text-[var(--color-fg-subtle)]">permissions.{row.decision}[{row.index}]</div>
      {original === undefined && (
        <div className="flex flex-wrap items-center gap-2 text-[12px] text-[var(--color-fg-subtle)]">
          {masked && <span>{zh ? "原始规则可能包含敏感信息。" : "The stored rule may contain sensitive information."}</span>}
          <Button size="sm" variant="tonal" disabled={busy} onClick={() => void showRule()}>
            {masked ? (zh ? "显示规则" : "Reveal rule") : (zh ? "载入当前规则" : "Load current rule")}
          </Button>
        </div>
      )}
      <Field label={zh ? "规则" : "Rule"} hint={original === undefined
        ? (zh ? "载入当前规则，或直接输入替换规则。" : "Load the current rule or type a replacement.") : undefined} error={error}>
        <Input mono spellCheck={false} autoComplete="off" readOnly={busy} aria-invalid={!!error} value={text}
          onChange={(e) => { setText(e.target.value); setError(undefined); }} />
      </Field>
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" disabled={busy} onClick={onClose}>{zh ? "取消" : "Cancel"}</Button>
        <Button size="sm" type="submit" variant="primary" disabled={editorDisabled}><Check size={14} />{zh ? "保存" : "Save"}</Button>
      </div>
    </form>
  );
}

function AddRule({ sources, presetSource, zh, save, onClose }: Omit<EditorProps, "reveal"> & {
  sources: Source[];
  presetSource?: string;
  onClose: () => void;
}) {
  const [id, setId] = useState(presetSource ?? (sources.length === 1 ? sources[0].id : ""));
  const [decision, setDecision] = useState<Decision>("ask");
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const source = sources.find((item) => item.id === id);
  const permissions = valueAt(source?.data ?? undefined, ["permissions"]);
  const rules = valueAt(permissions, [decision]);
  const malformed = (permissions !== undefined && !isJsonObject(permissions)) || (rules !== undefined && !Array.isArray(rules));
  const disabled = busy || !source || malformed || !text.trim();

  async function submit() {
    if (disabled || !source) return;
    const validationError = ruleError(text, zh);
    if (validationError) { setError(validationError); return; }
    setError(undefined);
    setBusy(true);
    try {
      if (await save(source.id, { kind: "append", path: ["permissions", decision], json: JSON.stringify(text.trim()) })) onClose();
    } finally {
      setBusy(false);
    }
  }

  // Suspend this dialog while App shows its path confirmation. Keeping the form
  // state here restores the same draft if confirmation is canceled or fails.
  return (
    <Dialog open={!busy} title={zh ? "添加权限规则" : "Add permission rule"} onClose={onClose} footer={
      <>
        <Button variant="ghost" onClick={onClose}>{zh ? "取消" : "Cancel"}</Button>
        <Button variant="primary" disabled={disabled} onClick={() => void submit()}><Check size={14} />{zh ? "保存" : "Save"}</Button>
      </>
    }>
      <form className="flex flex-col gap-3 pb-2" onSubmit={(e) => { e.preventDefault(); void submit(); }}>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label={zh ? "写入范围" : "Destination scope"}>
            <Select aria-label={zh ? "写入范围" : "Destination scope"} value={id} onChange={(e) => { setId(e.target.value); setError(undefined); }}>
              <option value="" disabled>{zh ? "选择范围" : "Choose scope"}</option>
              {sources.map((item) => <option value={item.id} key={item.id}>{scopeLabel(item.scope, zh)}</option>)}
            </Select>
          </Field>
          <Field label={zh ? "规则类型" : "Decision"}>
            <Select aria-label={zh ? "规则类型" : "Decision"} value={decision} onChange={(e) => {
              const next = decisions.find((item) => item === e.target.value);
              if (next) { setDecision(next); setError(undefined); }
            }}>
              {decisions.map((item) => <option value={item} key={item}>{decisionLabel(item, zh)}</option>)}
            </Select>
          </Field>
        </div>
        {source && <p className="font-mono text-[11px] [overflow-wrap:anywhere] text-[var(--color-fg-subtle)]">{source.path} · {sourceStatus(source, zh)}</p>}
        {malformed && <Banner tone="warn">{zh
          ? "此文件的权限结构无效。请先在设置的高级 JSON 中修正。"
          : "This file’s permission structure is invalid. Correct it in Settings → Advanced JSON first."}</Banner>}
        <Field label={zh ? "规则" : "Rule"} error={error}>
          <Input mono placeholder="Read(./docs/**)" spellCheck={false} autoComplete="off" aria-invalid={!!error} value={text}
            onChange={(e) => { setText(e.target.value); setError(undefined); }}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); void submit(); } }} />
        </Field>
      </form>
    </Dialog>
  );
}
