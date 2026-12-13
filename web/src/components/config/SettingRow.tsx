import { useState, type ReactNode } from "react";
import { RotateCcw } from "lucide-react";
import { Badge, Button, Field, IconButton, Input, Select, Switch, Textarea } from "../ui";
import { cn } from "../../lib/cn";
import { scopeLabel, type Change, type ConfigPageProps, type Definition, type Json, type SettingPreview, type Source } from "../../lib/config";
import { canWriteSettingsFile } from "./SourcePicker";

export const MASK = "••••••";

export function isJsonObject(value: unknown): value is Record<string, Json> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function valueAt(value: Json | undefined, path: string[]): Json | undefined {
  for (const key of path) {
    if (!isJsonObject(value) || !Object.prototype.hasOwnProperty.call(value, key)) return undefined;
    value = value[key];
  }
  return value;
}

const summary = (value: Json, zh: boolean): string => {
  if (typeof value === "boolean") return value ? (zh ? "开启" : "On") : (zh ? "关闭" : "Off");
  if (isJsonObject(value)) return zh ? "对象" : "Object";
  if (Array.isArray(value) && !value.every((entry) => typeof entry === "string")) {
    return zh ? `${value.length} 项` : `${value.length} items`;
  }
  const text = Array.isArray(value) ? JSON.stringify(value) : String(value);
  return text.length > 100 ? `${text.slice(0, 100)}…` : text;
};

function integerValid(text: string, minimum: number) {
  const trimmed = text.trim();
  const value = Number(trimmed);
  return /^(?:0|[1-9][0-9]*)$/.test(trimmed) && Number.isSafeInteger(value) && value >= minimum;
}

export interface SettingControl {
  value: Json | undefined;
  editable: boolean;
  busy: boolean;
  submit: (change: Change) => Promise<void>;
}

interface RowProps extends Pick<ConfigPageProps, "zh" | "save" | "reveal"> {
  source: Source;
  sources: Source[];
  definition: Definition;
  preview?: SettingPreview;
  index: number;
  animate?: boolean;
  children?: ReactNode;
  control?: (state: SettingControl) => ReactNode;
}

export function SettingRow({ source, sources, definition, preview, index, animate = true, zh, save, reveal, children, control }: RowProps) {
  const path = definition.key.split(".");
  const value = valueAt(source.data ?? undefined, path);
  const configured = value !== undefined;
  const scope = source.scope === "legacyLocal" ? "local" : source.scope;
  const inScope = definition.scopes.includes(scope);
  const writable = canWriteSettingsFile(source);
  const editable = writable && inScope;
  const label = zh ? definition.zhLabel : definition.label;
  const description = zh ? definition.zhDescription : definition.description;
  const minimum = definition.minimum ?? 1;
  const integerError = zh
    ? `请输入 ${minimum} 到 ${Number.MAX_SAFE_INTEGER} 之间的整数。`
    : `Enter a whole number from ${minimum} to ${Number.MAX_SAFE_INTEGER}.`;
  const choices = definition.key === "permissions.defaultMode" && (scope === "project" || scope === "local")
    ? definition.choices.filter((choice) => choice !== "auto" && choice !== "bypassPermissions")
    : definition.choices;
  const isAttribution = definition.kind === "attribution";
  const isObjectSetting = definition.kind === "object" || definition.kind === "hooks" || isAttribution;
  const isCompound = isObjectSetting || definition.kind === "strings" || definition.kind === "rules";
  const jsonControl = isCompound || value === MASK || isJsonObject(value) || Array.isArray(value) || value === null;
  const [text, setText] = useState(() => !jsonControl && (typeof value === "string" || typeof value === "number") ? String(value) : "");
  const [json, setJson] = useState<{ text: string; original: string }>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  async function submit(change: Change) {
    setError(undefined);
    setBusy(true);
    try {
      if (await save(source.id, change)) setJson(undefined);
    } finally {
      setBusy(false);
    }
  }

  async function openJson() {
    setError(undefined);
    setBusy(true);
    try {
      // Source.data is a preview, including for lists. Never seed a patch from it.
      const initial = definition.key === "spinnerVerbs" ? '{\n  "mode": "append",\n  "verbs": []\n}' : isObjectSetting ? "{}" : "[]";
      const raw = configured ? await reveal(source.id, path) : initial;
      if (raw === null) {
        setError(zh ? "没有可显示的值。请重新加载。" : "There is no value to reveal. Reload the file.");
      } else {
        setJson({ text: raw, original: raw });
      }
    } catch {
      setError(zh ? "无法读取此值。" : "Could not read this value.");
    } finally {
      setBusy(false);
    }
  }

  function saveText() {
    if (definition.kind === "integer" ? !integerValid(text, minimum) : !text.trim()) {
      setError(definition.kind === "integer" ? integerError
        : (zh ? "请输入值，或移除此设置。" : "Enter a value or remove this setting."));
      return;
    }
    void submit({ kind: "set", path, json: definition.kind === "integer" ? text.trim() : JSON.stringify(text) });
  }

  function saveJson(raw: string) {
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch {
      setError(zh ? "请输入有效的 JSON。" : "Enter valid JSON.");
      return;
    }
    const valid = isAttribution
      ? parsed === false || (isJsonObject(parsed)
        && (parsed.commit === undefined || typeof parsed.commit === "string")
        && (parsed.pr === undefined || typeof parsed.pr === "string")
        && (parsed.sessionUrl === undefined || typeof parsed.sessionUrl === "boolean"))
      : definition.kind === "strings" || definition.kind === "rules"
        ? Array.isArray(parsed) && parsed.every((item) => typeof item === "string")
        : isObjectSetting
          ? isJsonObject(parsed) && (definition.key !== "env" || Object.values(parsed).every((item) => typeof item === "string"))
          : definition.kind === "boolean" ? typeof parsed === "boolean"
            : definition.kind === "integer" ? integerValid(raw, minimum)
              : typeof parsed === "string" && !!parsed.trim() && (definition.kind !== "enum" || choices.includes(parsed));
    if (!valid) {
      setError(definition.kind === "integer" ? integerError
        : (zh ? "JSON 值不符合该设置的类型或选项。" : "The JSON value does not match this setting’s type or choices."));
      return;
    }
    // Parse for validation only: reserializing would round unfamiliar numbers.
    void submit({ kind: "set", path, json: raw });
  }

  const originFiles = preview?.origins.map((id) => sources.find((item) => item.id === id)).filter((item) => item !== undefined) ?? [];
  const simpleText = typeof value === "string" || typeof value === "number" ? String(value) : "";
  const textChanged = text !== simpleText;

  return (
    <div
      style={animate ? { ["--list-index" as string]: Math.min(index, 12) } : undefined}
      className={cn("group border-b border-[var(--color-border)] px-4 py-3.5 last:border-b-0 transition-colors duration-[var(--dur-short)] hover:bg-[color-mix(in_srgb,var(--color-fg)_4%,transparent)]", animate && "list-in")}
    >
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[13px] font-medium text-[var(--color-fg)]">{label}</span>
            {configured && <Badge tone="ok">{zh ? "此文件已设置" : "Set in this file"}</Badge>}
            {!inScope && <Badge>{zh ? "此范围不适用" : "Not supported here"}</Badge>}
          </div>
          <div className="mt-0.5 font-mono text-[11px] [overflow-wrap:anywhere] text-[var(--color-fg-subtle)]">{definition.key}</div>
          <div className="mt-1 text-[12px] leading-relaxed text-[var(--color-fg-muted)]">{description}</div>
          {preview && (preview.value !== undefined || originFiles.length > 0 || preview.uncertain) && (
            <div className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-[var(--color-fg-subtle)]">
              <span>{zh ? "磁盘预览：" : "On disk:"}</span>
              {preview.value !== undefined && <code className="[overflow-wrap:anywhere]">{summary(preview.value, zh)}</code>}
              {originFiles.map((item) => <span key={item.id} title={item.path}><Badge>{scopeLabel(item.scope, zh)}</Badge></span>)}
              {preview.uncertain && <Badge tone="warn">{zh ? "预览不完整" : "Incomplete preview"}</Badge>}
            </div>
          )}
        </div>

        <div className="flex max-w-full shrink-0 flex-wrap items-center gap-2 sm:max-w-[55%]">
          {control && (value === undefined || typeof value === "string") ? control({ value, editable, busy, submit }) : jsonControl ? (
            !json && (editable ? (
              <Button size="sm" variant="tonal" disabled={busy} onClick={() => void openJson()}>
                {configured ? (zh ? "显示 JSON" : "Reveal JSON") : (zh ? "设置 JSON" : "Set JSON")}
              </Button>
            ) : configured && !isAttribution && (
              <Badge>{value === null ? "null" : (zh ? "值已隐藏" : "Value hidden")}</Badge>
            ))
          ) : definition.kind === "boolean" && typeof value === "boolean" ? (
            <>
              <span className="text-[12px] text-[var(--color-fg-subtle)]">{summary(value, zh)}</span>
              <Switch label={label} checked={value} disabled={!editable || busy} onChange={(v) => void submit({ kind: "set", path, json: String(v) })} />
            </>
          ) : definition.kind === "boolean" ? (
            <Select aria-label={label} className="w-[144px]" value="" disabled={!editable || busy} onChange={(e) => {
              if (e.target.value === "true" || e.target.value === "false") void submit({ kind: "set", path, json: e.target.value });
            }}>
              <option value="" disabled>{zh ? "未设置" : "Not set"}</option>
              <option value="true">{zh ? "开启" : "On"}</option>
              <option value="false">{zh ? "关闭" : "Off"}</option>
            </Select>
          ) : definition.kind === "enum" ? (
            <Select aria-label={label} className="w-[170px]" value={typeof value === "string" ? value : ""} disabled={!editable || busy} onChange={(e) => {
              if (e.target.value === "" && definition.key === "env.CLAUDE_CODE_EFFORT_LEVEL" && configured) {
                void submit({ kind: "remove", path });
              } else if (choices.includes(e.target.value)) void submit({ kind: "set", path, json: JSON.stringify(e.target.value) });
            }}>
              <option value="" disabled={definition.key !== "env.CLAUDE_CODE_EFFORT_LEVEL"}>{definition.key === "env.CLAUDE_CODE_EFFORT_LEVEL"
                ? (zh ? "不覆盖（移除变量）" : "No override (remove variable)") : (zh ? "未设置" : "Not set")}</option>
              {typeof value === "string" && value !== "" && !choices.includes(value) && <option value={value} disabled>{value}</option>}
              {choices.map((choice) => <option key={choice} value={choice}>{definition.key === "env.CLAUDE_CODE_EFFORT_LEVEL" && (choice === "auto" || choice === "unset")
                ? `${zh ? "API 默认" : "API default"} (${choice})` : choice}</option>)}
            </Select>
          ) : (
            <div className="flex max-w-full items-center gap-2">
              <Input mono aria-label={label} className="w-[184px]" disabled={!editable || busy} autoComplete="off" spellCheck={false}
                inputMode={definition.kind === "integer" ? "numeric" : undefined}
                placeholder={zh ? "未设置" : "Not set"} value={text}
                onChange={(e) => { setText(e.target.value); setError(undefined); }}
                onKeyDown={(e) => { if (e.key === "Enter" && textChanged && !e.nativeEvent.isComposing) saveText(); }} />
              {editable && textChanged && <Button variant="primary" size="sm" disabled={busy} onClick={saveText}>{zh ? "保存" : "Save"}</Button>}
            </div>
          )}
          {configured && writable && (
            <IconButton label={zh ? `移除 ${definition.key}` : `Remove ${definition.key}`} disabled={busy}
              className="h-8 w-8 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100"
              onClick={() => void submit({ kind: "remove", path })}>
              <RotateCcw size={15} strokeWidth={2.2} />
            </IconButton>
          )}
        </div>
      </div>

      {isAttribution && !json && <AttributionFields {...{ value, editable, busy, zh, submit }} />}
      {json && (
        <div className="mt-3 flex flex-col gap-2 rounded-[var(--radius-md)] border border-[var(--color-border)] p-3">
          {isAttribution && value === false && (
            <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
              ? '此文件用 false 关闭全部三项。改成对象时，若要继续隐藏全部三项，请保留 commit: ""、pr: "" 和 sessionUrl: false。'
              : 'This file uses false to hide all three. To keep them hidden when replacing it with an object, keep commit: "", pr: "", and sessionUrl: false.'}</p>
          )}
          {configured && <p className="text-[11px] text-[var(--color-fg-subtle)]">{zh ? "此值可能包含敏感信息。隐藏会丢弃未保存的修改。" : "This value may contain secrets. Hiding discards unsaved changes."}</p>}
          <Textarea aria-label={definition.key} className="font-mono" spellCheck={false} autoComplete="off" rows={4}
            value={json.text} readOnly={!editable || busy} onChange={(e) => {
              setJson({ ...json, text: e.target.value });
              setError(undefined);
            }} />
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => { setJson(undefined); setError(undefined); }}>
              {configured ? (zh ? "隐藏" : "Hide") : (zh ? "取消" : "Cancel")}
            </Button>
            {editable && <Button size="sm" variant="primary" disabled={busy || (configured && json.text === json.original)}
              onClick={() => saveJson(json.text)}>{zh ? "保存" : "Save"}</Button>}
          </div>
        </div>
      )}
      {error && <p role="alert" className="mt-2 text-[11px] text-[var(--color-danger)]">{error}</p>}
      {children}
    </div>
  );
}

const attributionFields = [
  ["commit", "提交署名", "Commit attribution"],
  ["pr", "PR 署名", "PR attribution"],
  ["sessionUrl", "云端会话链接", "Cloud session link"],
] as const;

function AttributionFields({ value, editable, busy, zh, submit }: {
  value: Json | undefined;
  editable: boolean;
  busy: boolean;
  zh: boolean;
  submit: (change: Change) => Promise<void>;
}) {
  if (value === false) {
    const label = zh ? "此文件已关闭全部三项。" : "This file hides all three.";
    return <p className="mt-2 text-[12px] text-[var(--color-fg-muted)]">{label}{editable && (zh
      ? "可通过 JSON 改为分别设置。"
      : " Use JSON to set each part separately.")}</p>;
  }
  if (value !== undefined && !isJsonObject(value)) {
    return <p className="mt-2 text-[12px] text-[var(--color-fg-muted)]">{zh
      ? "此值不是可逐项编辑的署名设置。"
      : "This value cannot be edited part by part."}</p>;
  }

  return (
    <div className="mt-3 flex flex-col gap-2">
      <div className="grid gap-2 sm:grid-cols-3">
        {attributionFields.map(([key, cnLabel, enLabel]) => {
          const stored = valueAt(value, [key]);
          const link = key === "sessionUrl";
          const current = stored === undefined ? "unset"
            : stored === (link ? false : "") ? "off"
              : link && stored === true ? "on" : "masked";
          const label = zh ? cnLabel : enLabel;
          return (
            <Field key={key} label={label}>
              <Select aria-label={label} className="w-full" value={current} disabled={!editable || busy || current === "masked"}
                onChange={(event) => {
                  const next = event.target.value;
                  if (next === current) return;
                  const path = ["attribution", key];
                  if (next === "unset" && stored !== undefined) void submit({ kind: "remove", path });
                  else if (next === "off" || (link && next === "on")) {
                    void submit({ kind: "set", path, json: link ? String(next === "on") : '""' });
                  }
                }}>
                <option value="unset">{zh ? "未设置" : "Not set"}</option>
                <option value="off">{zh ? "不添加" : "Omit"}</option>
                {link && <option value="on">{zh ? "添加" : "Include"}</option>}
                {current === "masked" && <option value="masked" disabled>{zh ? "已设置 · 原值隐藏" : "Set · value hidden"}</option>}
              </Select>
            </Field>
          );
        })}
      </div>
      <p className="text-[11px] text-[var(--color-fg-subtle)]">{editable ? (zh
        ? "只显示此文件的值。选「未设置」可移除该项；自定义文本请通过 JSON 编辑。"
        : "These are values in this file only. Choose Not set to remove a field. Edit custom text via JSON.") : (zh
        ? "此处只显示该文件的值。"
        : "These are values in this file only.")}</p>
    </div>
  );
}
