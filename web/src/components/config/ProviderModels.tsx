import { useLayoutEffect, useRef, useState } from "react";
import { ChevronDown, Plus, Trash2 } from "lucide-react";
import { Badge, Button, Collapse, Field, IconButton, Input, Select, Switch } from "../ui";
import { cn } from "../../lib/cn";
import type { DiscoveredModel, ModelList, ProviderModel } from "../../lib/config";
import { ModelIdInput, type ModelSuggestions } from "./ModelIdInput";

export interface ModelDraft {
  key: number;
  id: string;
  label: string;
  behavesAs: string;
  effortLevel: string;
  autoCompactWindow: string;
  maxInputTokens: string;
  maxOutputTokens: string;
}

const MODEL_LIMIT = 100;
const modelIdPattern = /^[A-Za-z0-9_.:/+@\[\]#~-]{1,256}$/;
const canonicalPattern = /^claude-(opus|sonnet|haiku|fable|mythos)-[0-9]{1,2}(?:-[0-9]{1,2})?$/;
const asText = (value: string | number | undefined) => value === undefined ? "" : String(value);

export function modelDraft(model: ProviderModel, key: number): ModelDraft {
  return {
    key, id: model.id, label: model.label ?? "", behavesAs: model.behavesAs ?? "", effortLevel: model.effortLevel ?? "",
    autoCompactWindow: asText(model.autoCompactWindow), maxInputTokens: asText(model.maxInputTokens),
    maxOutputTokens: asText(model.maxOutputTokens),
  };
}

function tokenCount(text: string, minimum: number) {
  const number = Number(text);
  return /^\d+$/.test(text) && Number.isSafeInteger(number) && number >= minimum ? number : undefined;
}

function settingsKey(model: ModelDraft) {
  const key = model.behavesAs.trim() || model.id.trim().replace(/\[1m\]$/, "");
  return canonicalPattern.test(key) ? key : undefined;
}

export function encodeModels(rows: ModelDraft[], effortChoices: string[], zh: boolean): { models: ProviderModel[] } | { error: string } {
  const models: ProviderModel[] = [];
  const ids = new Set<string>();
  const settingsKeys = new Set<string>();
  for (const row of rows) {
    const id = row.id.trim();
    const index = models.length + 1;
    if (!modelIdPattern.test(id) || ids.has(id)) {
      return { error: zh ? `第 ${index} 个模型的 ID 为空、不合法或重复。` : `Model ${index} has a missing, invalid, or duplicate ID.` };
    }
    ids.add(id);
    const key = settingsKey(row);
    const compact = row.autoCompactWindow.trim();
    const input = row.maxInputTokens.trim();
    const output = row.maxOutputTokens.trim();
    const autoCompactWindow = compact === "auto" ? "auto" : tokenCount(compact, 100_000);
    const maxInputTokens = tokenCount(input, 1);
    const maxOutputTokens = tokenCount(output, 1);
    if (row.behavesAs.trim() && !key) return { error: zh ? `第 ${index} 个模型：请填写规范的 Claude 模型 ID。` : `Model ${index}: enter a canonical Claude model ID.` };
    if (row.effortLevel || compact) {
      if (!key) return { error: zh ? `第 ${index} 个模型：设置推理强度或压缩阈值前，请填写对应的 Claude 模型 ID。` : `Model ${index}: map to a Claude model before setting effort or compaction.` };
      if (settingsKeys.has(key)) return { error: zh ? "使用同一规范 ID 的条目只能有一个配置强度或压缩阈值。" : "Only one row per canonical ID can configure effort or compaction." };
      settingsKeys.add(key);
    }
    if ((row.effortLevel && !effortChoices.includes(row.effortLevel)) || (compact && autoCompactWindow === undefined)) {
      return { error: zh ? `第 ${index} 个模型：请选择有效的推理强度；压缩阈值填 auto 或至少 100000 的整数。` : `Model ${index}: choose a valid effort; use auto or an integer of at least 100000 for compaction.` };
    }
    if ((input && maxInputTokens === undefined) || (output && maxOutputTokens === undefined)) {
      return { error: zh ? `第 ${index} 个模型：容量备注须为正整数。` : `Model ${index}: capacity notes must be positive whole numbers.` };
    }
    models.push({
      id, label: row.label.trim() || undefined, behavesAs: row.behavesAs.trim() || undefined,
      effortLevel: row.effortLevel || undefined, autoCompactWindow, maxInputTokens, maxOutputTokens,
    });
  }
  return { models };
}

type Discover = (current: () => boolean) => Promise<ModelList | undefined>;
interface Discovery {
  key: string;
  live: boolean;
  interested?: number;
  state: ModelSuggestions;
}
const idle: ModelSuggestions = { kind: "idle" };

// All model ID fields share one sanitized list for the current connection. The
// interest check prevents a late local address read starting an unwanted GET.
function useModelSuggestions(key: string, canDiscover: boolean, discover: Discover, describe: (error: unknown) => string) {
  const session = useRef<Discovery>({ key, live: true, state: idle });
  const [visible, setVisible] = useState<{ key: string; row?: number; state: ModelSuggestions }>();
  useLayoutEffect(() => {
    const next: Discovery = { key, live: true, state: idle };
    session.current = next;
    setVisible(undefined);
    return () => { next.live = false; };
  }, [key]);

  function publish(current: Discovery) {
    if (current.live) setVisible({ key: current.key, row: current.interested, state: current.state });
  }

  async function open(row: number) {
    const current = session.current;
    if (!current.live || current.key !== key) return;
    const alreadyOpen = current.interested === row;
    current.interested = row;
    if (alreadyOpen) return;
    if (!canDiscover || current.state.kind === "ready" || current.state.kind === "loading") {
      publish(current);
      return;
    }
    current.state = { kind: "loading" };
    publish(current);
    try {
      const result = await discover(() => current.live && current.interested !== undefined);
      if (!current.live) return;
      current.state = result && current.interested !== undefined ? { kind: "ready", result } : idle;
    } catch (error) {
      if (!current.live) return;
      current.state = current.interested === undefined ? idle : { kind: "error", message: describe(error) };
    }
    publish(current);
  }

  function close(row: number) {
    const current = session.current;
    if (current.key === key && current.interested === row) {
      current.interested = undefined;
      publish(current);
    }
  }

  return { open, close, row: visible?.key === key ? visible.row : undefined, state: visible?.key === key ? visible.state : idle };
}

export function ProviderModels({ rows, defaultKey, setRows, setDefaultKey, effortChoices, forceMaxEffort, setForceMaxEffort, canDiscover, discover,
  discoveryKey, describe, disabled, zh }: {
  rows: ModelDraft[];
  defaultKey: number | undefined;
  setRows: (rows: ModelDraft[]) => void;
  setDefaultKey: (key: number | undefined) => void;
  effortChoices: string[];
  forceMaxEffort: boolean;
  setForceMaxEffort: (on: boolean) => void;
  canDiscover: boolean;
  discover: Discover;
  discoveryKey: string;
  describe: (error: unknown) => string;
  disabled: boolean;
  zh: boolean;
}) {
  const nextKey = useRef(rows.length);
  const [expanded, setExpanded] = useState<number>();
  const suggestions = useModelSuggestions(discoveryKey, canDiscover, discover, describe);
  const full = rows.length >= MODEL_LIMIT;

  function add() {
    if (disabled || full) return;
    if (suggestions.row !== undefined) suggestions.close(suggestions.row);
    const key = nextKey.current++;
    setRows([...rows, modelDraft({ id: "" }, key)]);
    setExpanded(key);
  }

  return (
    <section className="flex min-w-0 flex-col gap-3 border-t border-[var(--color-border)] pt-4" aria-label={zh ? "模型" : "Models"}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-[14px] font-medium">{zh ? "模型" : "Models"} <span className="text-[12px] tabular-nums text-[var(--color-fg-subtle)]">{rows.length}</span></h2>
        <div className="flex max-w-full flex-wrap items-center gap-2">
          {rows.length > 0 && <Select aria-label={zh ? "默认模型" : "Default model"} value={defaultKey === undefined ? "" : String(defaultKey)} disabled={disabled} className="w-[260px] max-w-full"
            onChange={(event) => setDefaultKey(event.target.value === "" ? undefined : Number(event.target.value))}>
            <option value="">{zh ? "不设置默认模型" : "Do not set a default model"}</option>
            {rows.map((row) => <option key={row.key} value={String(row.key)}>
              {`${zh ? "默认" : "Default"} · ${row.label.trim() || row.id.trim() || (zh ? "未填写 ID" : "No ID yet")}`}
            </option>)}
          </Select>}
          <Button size="sm" variant="tonal" disabled={disabled || full} onClick={add}><Plus size={14} />{zh ? "添加模型" : "Add model"}</Button>
        </div>
      </div>
      <p className="text-[12px] text-[var(--color-fg-subtle)]">{zh
        ? "点开模型 ID 输入框只请求网关的模型列表，不发送输入内容或提示词。结果可筛选，也可输入列表外的 ID。"
        : "Opening a model ID field requests only the gateway’s model list, without sending your input or prompts. Filter the results or enter an unlisted ID."}</p>
      {full && <p className="text-[12px] text-[var(--color-fg-subtle)]">{zh ? "每个档案最多 100 个模型。" : "A profile can hold up to 100 models."}</p>}
      {rows.length > 0 && <div className="divide-y divide-[var(--color-border)]">
        {rows.map((row) => {
          const open = expanded === row.key;
          const update = (fields: Partial<Omit<ModelDraft, "key">>) => setRows(rows.map((item) => item.key === row.key ? { ...item, ...fields } : item));
          const pick = (candidate: DiscoveredModel) => update({
            id: candidate.id,
            label: row.label || (candidate.displayName !== candidate.id ? candidate.displayName ?? "" : ""),
            maxInputTokens: row.maxInputTokens || asText(candidate.maxInputTokens),
            maxOutputTokens: row.maxOutputTokens || asText(candidate.maxOutputTokens),
          });
          const capacity = [row.maxInputTokens && `${zh ? "输入" : "Input"} ${row.maxInputTokens}`, row.maxOutputTokens && `${zh ? "输出" : "Output"} ${row.maxOutputTokens}`].filter(Boolean).join(" · ");
          return (
            <div key={row.key}>
              <div className="flex min-w-0 items-center gap-2 px-1">
                <Button variant="ghost" size="sm" aria-expanded={open} disabled={disabled} onClick={() => {
                  if (suggestions.row !== undefined) suggestions.close(suggestions.row);
                  setExpanded(open ? undefined : row.key);
                }} className="h-auto min-h-[44px] min-w-0 flex-1 justify-start gap-2 px-2 py-2 text-left">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate" title={row.id}>{row.label.trim() ? <>{row.label.trim()} <code className="font-mono text-[11px] text-[var(--color-fg-subtle)]">{row.id}</code></>
                      : <code className="font-mono">{row.id.trim() || (zh ? "新模型" : "New model")}</code>}</span>
                    {(row.effortLevel || capacity) && <span className="block truncate text-[11px] font-normal text-[var(--color-fg-subtle)]">
                      {[row.effortLevel, capacity].filter(Boolean).join(" · ")}
                    </span>}
                  </span>
                  {row.key === defaultKey && <Badge tone="accent">{zh ? "默认" : "Default"}</Badge>}
                  <ChevronDown size={14} className={cn("shrink-0 transition-transform motion-reduce:transition-none", open && "rotate-180")} />
                </Button>
                <IconButton label={`${zh ? "从草稿移除" : "Remove from draft"} ${row.id || (zh ? "新模型" : "new model")}`} disabled={disabled} onClick={() => {
                  suggestions.close(row.key);
                  setRows(rows.filter((item) => item.key !== row.key));
                  if (defaultKey === row.key) setDefaultKey(undefined);
                  if (open) setExpanded(undefined);
                }}><Trash2 size={14} /></IconButton>
              </div>
              <Collapse open={open}>
                <div inert={!open} className="grid gap-3 px-3 pb-3 pt-1 sm:grid-cols-2">
                  <Field label={zh ? "模型 ID" : "Model ID"}>
                    <ModelIdInput value={row.id} open={open && suggestions.row === row.key} suggestions={suggestions.state}
                      canDiscover={canDiscover} taken={new Set(rows.filter((item) => item.key !== row.key).map((item) => item.id.trim()))}
                      onOpen={() => void suggestions.open(row.key)} onClose={() => suggestions.close(row.key)}
                      onChange={(id) => update({ id })} onPick={pick} disabled={disabled || !open} zh={zh} />
                  </Field>
                  <Field label={zh ? "显示名称（可选）" : "Display name (optional)"}>
                    <Input value={row.label} maxLength={100} disabled={disabled} onChange={(e) => update({ label: e.target.value })} />
                  </Field>
                  <Field label={zh ? "对应的 Claude 模型（可选）" : "Claude capability mapping (optional)"}>
                    <Input mono value={row.behavesAs} maxLength={256} disabled={disabled} spellCheck={false} autoComplete="off"
                      placeholder="claude-sonnet-5-5" onChange={(e) => update({ behavesAs: e.target.value })} />
                  </Field>
                  <Field label={zh ? "保存的推理强度" : "Saved effort"} hint={zh
                    ? "单模型默认最高为 xhigh。max 是会话覆盖，在下方设置。"
                    : "The highest saved per-model default is xhigh. Set a max session override below."}>
                    <Select value={row.effortLevel} disabled={disabled} aria-label={zh ? "保存的推理强度" : "Saved effort"} className="w-full"
                      onChange={(e) => update({ effortLevel: e.target.value })}>
                      <option value="">{zh ? "未设置" : "Not set"}</option>
                      {effortChoices.map((level) => <option key={level} value={level}>{level}</option>)}
                    </Select>
                  </Field>
                  <Field label={zh ? "自动压缩阈值" : "Automatic compaction threshold"} hint={zh ? "auto 或至少 100000 tokens；不是上下文容量。" : "Use auto or at least 100000 tokens; this is not context capacity."}>
                    <Input mono value={row.autoCompactWindow} maxLength={16} disabled={disabled} placeholder="auto" onChange={(e) => update({ autoCompactWindow: e.target.value })} />
                  </Field>
                  <Field label={zh ? "上下文容量备注（tokens）" : "Input capacity note (tokens)"} hint={zh
                    ? "仅保存在档案中，不设置模型窗口。Claude 上下文窗口请到「设置」页修改。"
                    : "Stored only in the profile, not used to set the model window. Configure Claude’s context window on the Settings page."}>
                    <Input mono inputMode="numeric" maxLength={16} value={row.maxInputTokens} disabled={disabled} onChange={(e) => update({ maxInputTokens: e.target.value })} />
                  </Field>
                  <Field label={zh ? "最大输出备注（tokens）" : "Output capacity note (tokens)"} hint={zh
                    ? "仅保存在档案中，不设置 Claude Code 或网关的输出上限。"
                    : "Stored only in the profile; it does not set Claude Code or gateway output limits."}>
                    <Input mono inputMode="numeric" maxLength={16} value={row.maxOutputTokens} disabled={disabled} onChange={(e) => update({ maxOutputTokens: e.target.value })} />
                  </Field>
                  <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)] sm:col-span-2">{zh
                    ? "用户级应用会写模型列表和推理／压缩设置。未知网关别名需指定 CLI 认识的 Claude 模型。容量来自网关声明或输入，仅存档案，不改变上游限制。"
                    : "User-scope apply writes the model list and effort/compaction settings. Map unknown gateway aliases to a model the CLI recognizes. Capacity notes come from the gateway or your input and never change upstream limits."}</p>
                </div>
              </Collapse>
            </div>
          );
        })}
      </div>}
      <div className="flex items-start justify-between gap-4 rounded-[var(--radius-md)] border border-[var(--color-border)] px-3 py-2.5">
        <div>
          <p className="text-[13px] font-medium">{zh ? "会话推理强度：max" : "Session effort: max"}</p>
          <p className="mt-1 text-[12px] text-[var(--color-fg-subtle)]">{zh
            ? "仅在应用到用户级时写入。会覆盖该设置作用范围内各模型保存的强度，也可能影响其他项目；仍受模型和组织上限限制。"
            : "Written only on user-scope apply. It overrides saved effort for models in those sessions, potentially in other projects, subject to model and organization limits."}</p>
        </div>
        <Switch label={zh ? "会话推理强度：max" : "Session effort: max"} checked={forceMaxEffort} disabled={disabled} onChange={setForceMaxEffort} />
      </div>
    </section>
  );
}
