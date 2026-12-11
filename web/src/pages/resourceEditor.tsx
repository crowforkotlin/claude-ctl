import { useState, type ReactNode } from "react";
import { Check, Pencil, Trash2 } from "lucide-react";

import { Badge, Banner, Button, CodeEditor, Field, IconButton, Select } from "../components/ui";
import { scopeLabel, sourceStatus, type ConfigPageProps, type Json, type Source } from "../lib/config";

export function isObject(value: unknown): value is Record<string, Json> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function readJson(text: string): Json | undefined {
  try {
    return JSON.parse(text) as Json;
  } catch {
    return undefined;
  }
}

export function ownValue(object: Record<string, Json> | null | undefined, key: string): Json | undefined {
  return object && Object.prototype.hasOwnProperty.call(object, key) ? object[key] : undefined;
}

// Inputs to this splitter are already syntax-checked. Keep raw member values so
// structured edits don't round an unknown option's number through JS.
function splitLevel(text: string, separator: string): string[] {
  if (!text.trim()) return [];
  const parts: string[] = [];
  let start = 0;
  let depth = 0;
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch === "\\") i++;
      else if (ch === '"') quoted = false;
    } else if (ch === '"') quoted = true;
    else if (ch === "{" || ch === "[") depth++;
    else if (ch === "}" || ch === "]") depth--;
    else if (depth === 0 && ch === separator) {
      parts.push(text.slice(start, i).trim());
      start = i + 1;
    }
  }
  parts.push(text.slice(start).trim());
  return parts;
}

export interface EditorObject {
  raw: string;
  fields: Map<string, string>;
}

export function readObject(raw: string): EditorObject | null {
  if (!isObject(readJson(raw))) return null;
  const fields = new Map<string, string>();
  for (const member of splitLevel(raw.trim().slice(1, -1), ",")) {
    const [key, value] = splitLevel(member, ":");
    const name = JSON.parse(key) as string;
    // A single form control can't represent duplicate keys. Leave these to JSON mode.
    if (fields.has(name)) return null;
    fields.set(name, value);
  }
  return { raw, fields };
}

export function arrayItems(raw: string): string[] | null {
  return Array.isArray(readJson(raw)) ? splitLevel(raw.trim().slice(1, -1), ",") : null;
}

export function fieldValue(object: EditorObject | null, key: string): Json | undefined {
  const raw = object?.fields.get(key);
  return raw === undefined ? undefined : readJson(raw);
}

export function stringValue(object: EditorObject | null, key: string): string {
  const value = fieldValue(object, key);
  return typeof value === "string" ? value : "";
}

export function editedObject(object: EditorObject | null, updates: [string, string | undefined][]): string {
  const fields = new Map<string, string>(object ? [...object.fields] : []);
  let changed = false;
  for (const [key, value] of updates) {
    if (fields.get(key) === value) continue;
    changed = true;
    if (value === undefined) fields.delete(key);
    else fields.set(key, value);
  }
  if (!changed && object) return object.raw;
  return fields.size ? `{\n${Array.from(fields, ([key, value]) => `  ${JSON.stringify(key)}: ${value}`).join(",\n")}\n}` : "{}";
}

export function canWrite(source: Source): boolean {
  return source.scope !== "managed" && source.writable && (source.status === "present" || source.status === "missing");
}

export function useResourceSave(save: ConfigPageProps["save"]) {
  const [busy, setBusy] = useState(false);
  const write: ConfigPageProps["save"] = async (sourceId, change) => {
    if (busy) return false;
    setBusy(true);
    try {
      return await save(sourceId, change);
    } finally {
      setBusy(false);
    }
  };
  return { busy, write };
}

export function SourceDetail({ source, zh }: { source: Source; zh: boolean }) {
  return (
    <div className="min-w-0 text-[12px] text-[var(--color-fg-subtle)]">
      <div>{scopeLabel(source.scope, zh)} · {sourceStatus(source, zh)} · {canWrite(source) ? (zh ? "可写" : "Writable") : (zh ? "只读" : "Read-only")}</div>
      <div className="break-all font-mono">{source.path}</div>
    </div>
  );
}

export function SourcePicker({ sources, source, onChange, disabled, zh }: {
  sources: Source[];
  source: Source;
  onChange: (id: string) => void;
  disabled?: boolean;
  zh: boolean;
}) {
  const label = zh ? "配置作用域" : "Configuration scope";
  return (
    <Field label={label}>
      <Select aria-label={label} value={source.id} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        {sources.map((item) => (
          <option key={item.id} value={item.id}>
            {scopeLabel(item.scope, zh)}{item.status === "missing" ? ` · ${sourceStatus(item, zh)}` : ""}
          </option>
        ))}
      </Select>
      <code className="break-all text-[11px] text-[var(--color-fg-subtle)]">{source.path}</code>
    </Field>
  );
}

export function SourceIssues({ sources, zh }: { sources: Source[]; zh: boolean }) {
  return sources.filter((source) => source.status !== "present" && source.status !== "missing").map((source) => (
    <Banner key={source.id} tone="warn">
      <SourceDetail source={source} zh={zh} />
      {source.issue && <div>{source.issue}</div>}
    </Banner>
  ));
}

export function SourceFiles({ sources, zh }: { sources: Source[]; zh: boolean }) {
  if (!sources.length) return null;
  return (
    <details className="text-[12px] text-[var(--color-fg-muted)]">
      <summary className="w-fit cursor-pointer px-1">{zh ? "配置文件" : "Configuration files"}</summary>
      <ul className="mt-2 divide-y divide-[var(--color-border)]">
        {sources.map((source) => <li key={source.id} className="px-1 py-2"><SourceDetail source={source} zh={zh} /></li>)}
      </ul>
    </details>
  );
}

export function ResourceRow({ title, badges, summary, source, status, expanded, disabled, onToggle, onDelete, zh }: {
  title: string;
  badges: ReactNode;
  summary: string;
  source: Source;
  status?: ReactNode;
  expanded: boolean;
  disabled: boolean;
  onToggle: () => void;
  onDelete?: () => void;
  zh: boolean;
}) {
  return (
    <div className="group flex min-h-[44px] items-stretch gap-3 px-1 hover:bg-[var(--color-hover)]">
      <button type="button" aria-expanded={expanded} disabled={disabled} className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-2 text-left" onClick={onToggle}>
        <span className="min-w-0 flex-1">
          <span className="flex items-center gap-2 overflow-hidden text-[13px] font-medium text-[var(--color-fg)]">
            <span className="truncate" title={title}>{title}</span>
            {badges}
          </span>
          <span className="block truncate font-mono text-[12px] text-[var(--color-fg-subtle)]">{summary}</span>
        </span>
        <span className="flex shrink-0 items-center gap-2">
          <Badge>{scopeLabel(source.scope, zh)}</Badge>
          {status}
          {!canWrite(source) && <Badge>{zh ? "只读" : "Read-only"}</Badge>}
        </span>
      </button>
      {onDelete && (
        <div className="flex shrink-0 items-center gap-0.5 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100">
          <IconButton label={zh ? "编辑" : "Edit"} disabled={disabled} onClick={onToggle} aria-expanded={expanded}><Pencil size={14} /></IconButton>
          <IconButton label={zh ? "删除" : "Delete"} disabled={disabled} onClick={onDelete}><Trash2 size={14} /></IconButton>
        </div>
      )}
    </div>
  );
}

export function MaskedEntry({ source, path, masked, reveal, disabled, zh, children }: {
  source: Source;
  path: string[];
  masked: Json | undefined;
  reveal: ConfigPageProps["reveal"];
  disabled?: boolean;
  zh: boolean;
  children: (raw: string) => ReactNode;
}) {
  const [raw, setRaw] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);
  if (raw !== null) return <>{children(raw)}</>;
  const preview = JSON.stringify(masked, null, 2) ?? "—";
  const rows = Math.min(6, Math.max(2, preview.split("\n").length));
  return (
    <div className="flex flex-col gap-4">
      <SourceDetail source={source} zh={zh} />
      <Field label={zh ? "预览（已隐藏敏感值）" : "Preview (sensitive values hidden)"}>
        <CodeEditor value={preview} onChange={() => {}} rows={rows} readOnly />
      </Field>
      {failed && <Banner tone="warn">{zh ? "无法读取此条目。请刷新后重试。" : "Could not read this entry. Refresh and try again."}</Banner>}
      {canWrite(source) && (
        <div className="flex justify-end">
          <Button size="sm" disabled={disabled || loading} onClick={async () => {
            setLoading(true);
            setFailed(false);
            try {
              const text = await reveal(source.id, path);
              if (text === null) setFailed(true);
              else setRaw(text);
            } catch {
              setFailed(true);
            } finally {
              setLoading(false);
            }
          }}>
            {zh ? "显示敏感值以编辑" : "Reveal sensitive values to edit"}
          </Button>
        </div>
      )}
    </div>
  );
}

export function EditorActions({ close, submit, disabled, busy, zh }: {
  close: () => void;
  submit: () => void;
  disabled: boolean;
  busy: boolean;
  zh: boolean;
}) {
  return (
    <div className="flex items-center justify-end gap-2">
      <Button onClick={close} disabled={busy}>{zh ? "取消" : "Cancel"}</Button>
      <Button variant="primary" onClick={submit} disabled={disabled || busy}>
        <Check size={14} />
        {zh ? "保存" : "Save"}
      </Button>
    </div>
  );
}
