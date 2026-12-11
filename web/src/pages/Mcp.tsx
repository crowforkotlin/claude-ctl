import { useState } from "react";
import { Plus, RotateCcw } from "lucide-react";

import { PageContainer } from "../components/shell/PageContainer";
import { Badge, Banner, Button, Checkbox, CodeEditor, Collapse, Dialog, EmptyState, Field, Input, Select } from "../components/ui";
import { PageError } from "../components/ui/PageState";
import { type ConfigPageProps, type McpRow, type Source } from "../lib/config";
import {
  canWrite, editedObject, fieldValue, isObject, MaskedEntry, ownValue, readJson, readObject,
  ResourceRow, SourceDetail, SourceFiles, SourceIssues, SourcePicker, stringValue,
  EditorActions, useResourceSave, type EditorObject,
} from "./resourceEditor";

const TRANSPORTS = ["stdio", "http", "sse", "ws"];
const STATUS: Record<McpRow["status"], [en: string, zh: string, tone: "neutral" | "ok" | "warn" | "danger"]> = {
  configured: ["Configured", "已配置", "neutral"],
  needsApproval: ["Needs approval", "待批准", "warn"],
  rejected: ["Rejected", "已拒绝", "danger"],
  approved: ["Approved", "已批准", "ok"],
  unknown: ["Approval unknown", "批准状态未知", "neutral"],
  shadowed: ["Shadowed", "已被覆盖", "neutral"],
  managedOnly: ["Managed only", "仅加载托管配置", "warn"],
};

export function Mcp(props: ConfigPageProps) {
  return <McpPage key={props.snapshot.generation} {...props} />;
}

function McpPage({ snapshot, zh, refresh, reveal, save, error }: ConfigPageProps) {
  const [adding, setAdding] = useState(false);
  const [expanded, setExpanded] = useState<string | null>(null);
  const { busy, write } = useResourceSave(save);
  const sources = snapshot.sources.filter((source) => source.kind === "mcp");
  const writable = sources.filter(canWrite);
  const initialSource = writable.find((source) => source.scope === "local") ?? writable[0];
  const byId = new Map(sources.map((source) => [source.id, source]));
  const rows = snapshot.mcp.flatMap((row) => {
    const source = byId.get(row.sourceId);
    return source ? [{ row, source }] : [];
  });
  const closeAdd = () => { if (!busy) setAdding(false); };
  const addLabel = zh ? "新建服务器" : "New server";
  const addButton = (
    <Button variant="primary" size="sm" disabled={!initialSource || busy} onClick={() => setAdding(true)}>
      <Plus size={14} />
      {addLabel}
    </Button>
  );

  return (
    <PageContainer
      title={zh ? "MCP 服务" : "MCP Servers"}
      description={zh ? "连接状态未知 · 此编辑器不会启动或连接服务器" : "Connection status unknown · This editor never starts or connects to servers"}
      actions={
        <>
          <Button variant="ghost" size="sm" disabled={busy} onClick={refresh}>
            <RotateCcw size={14} />
            {zh ? "刷新" : "Refresh"}
          </Button>
          {addButton}
        </>
      }
    >
      {error && !adding && <PageError message={error} onRetry={refresh} />}
      <SourceIssues sources={sources} zh={zh} />
      {snapshot.notices.includes("mcpPolicyPresent") && <Banner tone="warn">{zh
        ? "检测到 MCP 限制设置。下方只显示文件中的配置和项目批准，不判定服务器是否通过这些限制。"
        : "MCP restrictions were found on disk. Rows show configuration and project approval, not whether those restrictions admit the server."}</Banner>}
      {rows.length === 0 ? (
        <EmptyState title={zh ? "没有配置 MCP 服务器" : "No MCP servers configured"} action={addButton} />
      ) : (
        <div className="divide-y divide-[var(--color-border)]">
          {rows.map(({ row, source }) => {
            const path = [row.name];
            const key = JSON.stringify([row.sourceId, row.name]);
            const [en, cn, tone] = STATUS[row.status];
            return (
              <div key={key}>
                <ResourceRow
                  title={row.name}
                  badges={<Badge>{row.transport === "?" ? (zh ? "未知传输" : "Unknown transport") : row.transport}</Badge>}
                  summary={row.summary}
                  source={source}
                  status={<Badge tone={tone}>{zh ? cn : en}</Badge>}
                  expanded={expanded === key}
                  disabled={busy}
                  onToggle={() => setExpanded((cur) => cur === key ? null : key)}
                  onDelete={canWrite(source) ? () => { void write(source.id, { kind: "remove", path }); } : undefined}
                  zh={zh}
                />
                <Collapse open={expanded === key}>
                  <div inert={expanded !== key} className="mb-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] p-4">
                    <MaskedEntry source={source} path={path} masked={ownValue(source.data, row.name)} reveal={reveal} disabled={busy} zh={zh}>
                      {(raw) => (
                        <McpForm name={row.name} raw={raw} source={source} zh={zh} busy={busy} save={write} onClose={() => setExpanded(null)} />
                      )}
                    </MaskedEntry>
                  </div>
                </Collapse>
              </div>
            );
          })}
        </div>
      )}
      <SourceFiles sources={sources} zh={zh} />
      {adding && initialSource && (
        <Dialog open wide title={addLabel} onClose={closeAdd}>
          {error && <div className="mb-4"><Banner tone="warn">{error}</Banner></div>}
          <McpForm source={initialSource} targets={writable} zh={zh} busy={busy} save={write} onClose={() => setAdding(false)} />
        </Dialog>
      )}
    </PageContainer>
  );
}

interface Draft {
  base: EditorObject;
  transport: string;
  command: string;
  args: string;
  url: string;
}

const NEW_ENTRY = '{"type":"stdio"}';

function makeDraft(raw: string): Draft | null {
  const base = readObject(raw);
  const type = fieldValue(base, "type");
  const transport = type === undefined ? "stdio" : type;
  if (!base || typeof transport !== "string" || (!TRANSPORTS.includes(transport) && transport !== "streamable-http")) return null;
  const args = fieldValue(base, "args");
  return {
    base, transport,
    command: stringValue(base, "command"),
    args: args === undefined ? "" : JSON.stringify(args),
    url: stringValue(base, "url"),
  };
}

function entryJson(draft: Draft): string {
  const { base, transport } = draft;
  const oldTransport = fieldValue(base, "type") ?? "stdio";
  const changedTransport = transport !== oldTransport;
  const updates: [string, string | undefined][] = [];
  // An existing stdio entry may deliberately omit type.
  if (changedTransport) updates.push(["type", JSON.stringify(transport)]);
  if (transport === "stdio") {
    if (changedTransport) updates.push(["url", undefined]);
    if (draft.command !== fieldValue(base, "command")) updates.push(["command", JSON.stringify(draft.command)]);
    const args = fieldValue(base, "args");
    if (draft.args !== (args === undefined ? "" : JSON.stringify(args))) updates.push(["args", draft.args.trim() || undefined]);
  } else {
    if (changedTransport) updates.push(["command", undefined], ["args", undefined]);
    if (draft.url !== fieldValue(base, "url")) updates.push(["url", JSON.stringify(draft.url)]);
  }
  return editedObject(base, updates);
}

function McpForm({ name, raw, source, targets, zh, busy, save, onClose }: {
  name?: string;
  raw?: string;
  source: Source;
  targets?: Source[];
  zh: boolean;
  busy: boolean;
  save: ConfigPageProps["save"];
  onClose: () => void;
}) {
  const [serverName, setServerName] = useState(name ?? "");
  const [sourceId, setSourceId] = useState(source.id);
  const [draft, setDraft] = useState(() => makeDraft(raw ?? NEW_ENTRY));
  const [advanced, setAdvanced] = useState(draft === null);
  const [rawText, setRawText] = useState(raw ?? NEW_ENTRY);
  const target = targets?.find((item) => item.id === sourceId) ?? source;
  const editing = name !== undefined;
  const key = name ?? serverName.trim();
  const validName = /^[a-zA-Z0-9_-]+$/.test(key) && !["workspace", "claude-in-chrome", "computer-use"].includes(key);
  const duplicate = !editing && ownValue(target.data, key) !== undefined;
  const invalidNameText = zh ? "使用字母、数字、连字符或下划线，且名称不能是保留名称。" : "Use letters, numbers, hyphens, or underscores. Reserved names are not allowed.";
  const nameError = duplicate ? (zh ? "此作用域内已有同名服务器。" : "This name already exists in this scope.") : key && !validName ? invalidNameText : null;
  const args = draft?.args ?? "";
  const argValue = readJson(args);
  const invalidArgs = args.trim() !== "" && (!Array.isArray(argValue) || !argValue.every((arg) => typeof arg === "string"));
  const jsonError = advanced && !isObject(readJson(rawText)) ? (zh ? "请输入有效的 JSON 对象。" : "Enter a valid JSON object.") : null;
  const invalidDraft = !draft || (draft.transport === "stdio" ? !draft.command.trim() || invalidArgs : !draft.url.trim());
  const blocked = !canWrite(target) || !validName || duplicate || (advanced ? !!jsonError : invalidDraft);
  const parsedDraft = advanced ? makeDraft(rawText) : null;
  const displayedDraft = advanced ? parsedDraft : draft;
  const showStreamableHttp = displayedDraft?.transport === "streamable-http" || fieldValue(draft?.base ?? null, "type") === "streamable-http";

  const switchMode = (next: boolean) => {
    if (next && draft) {
      setRawText(entryJson(draft));
      setAdvanced(true);
    } else if (!next && parsedDraft) {
      setDraft(parsedDraft);
      setAdvanced(false);
    }
  };
  const submit = async () => {
    if (blocked) return;
    const json = advanced ? rawText : draft && entryJson(draft);
    if (json !== null && await save(target.id, { kind: "set", path: [key], json })) onClose();
  };
  const nameLabel = zh ? "名称" : "Name";
  const transportLabel = zh ? "传输方式" : "Transport";
  const argsLabel = zh ? "参数" : "Arguments";
  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-4">
        <Field label={nameLabel} hint={invalidNameText} error={nameError}>
          <Input aria-label={nameLabel} mono value={serverName} onChange={(e) => setServerName(e.target.value)} disabled={editing || busy} />
        </Field>
        <Field label={transportLabel}>
          <Select aria-label={transportLabel} value={displayedDraft?.transport ?? ""} onChange={(e) => draft && setDraft({ ...draft, transport: e.target.value })} disabled={!draft || advanced || busy}>
            {TRANSPORTS.map((type) => <option key={type} value={type}>{type}</option>)}
            {showStreamableHttp && <option value="streamable-http">streamable-http</option>}
          </Select>
        </Field>
      </div>
      {displayedDraft && (displayedDraft.transport === "stdio" ? (
        <div className="grid grid-cols-2 gap-4">
          <Field label={zh ? "命令" : "Command"}>
            <Input mono value={displayedDraft.command} onChange={(e) => setDraft({ ...displayedDraft, command: e.target.value })} disabled={advanced || busy} spellCheck={false} autoComplete="off" />
          </Field>
          <Field label={argsLabel}
            hint={zh ? 'JSON 字符串数组，例如 ["--dir", "my files"]' : 'JSON string array, e.g. ["--dir", "my files"]'}
            error={!advanced && invalidArgs ? (zh ? "请输入 JSON 字符串数组。" : "Enter a JSON array of strings.") : null}>
            <Input mono value={displayedDraft.args} placeholder="[]" onChange={(e) => setDraft({ ...displayedDraft, args: e.target.value })} disabled={advanced || busy} spellCheck={false} autoComplete="off" />
          </Field>
        </div>
      ) : (
        <Field label="URL">
          <Input mono value={displayedDraft.url} onChange={(e) => setDraft({ ...displayedDraft, url: e.target.value })} disabled={advanced || busy} spellCheck={false} autoComplete="off" />
        </Field>
      ))}
      {targets ? <SourcePicker sources={targets} source={target} onChange={setSourceId} disabled={busy} zh={zh} /> : <SourceDetail source={source} zh={zh} />}
      <div className="flex flex-col gap-2">
        <Checkbox checked={advanced} onChange={switchMode} disabled={busy || (advanced && !makeDraft(rawText))}>
          {zh ? "手动编辑条目 JSON" : "Edit entry JSON"}
        </Checkbox>
        {advanced && (
          <Field label={zh ? "服务器条目（含 env、headers 等选项）" : "Server entry (including env, headers, and other options)"} error={jsonError}>
            <CodeEditor value={rawText} onChange={setRawText} rows={10} readOnly={busy} />
          </Field>
        )}
      </div>
      <EditorActions close={onClose} submit={() => void submit()} disabled={blocked} busy={busy} zh={zh} />
    </div>
  );
}
