import { useState } from "react";
import { Badge, Banner, Button, Card, Field, Input, Select } from "../ui";
import { scopeLabel, type ConfigPageProps, type FieldChange, type Source } from "../../lib/config";
import { contextWindows, formatK, initialCompactTokens, minCompactTokens, tokenSummary, tokensFromJson, tokensFromK } from "../../lib/context";
import { canWriteSettingsFile } from "./SourcePicker";
import { isJsonObject, valueAt } from "./SettingRow";

interface ContextProps extends Pick<ConfigPageProps, "zh" | "save"> {
  source: Source;
}

interface ModelSelection {
  initialModel: string;
  onModelSelect: (name: string) => void;
}

const windowPath = ["env", "CLAUDE_CODE_MAX_CONTEXT_TOKENS"];

export function ContextWindowEditor({ source, zh, save }: ContextProps) {
  const env = valueAt(source.data ?? undefined, ["env"]);
  const stored = valueAt(source.data ?? undefined, windowPath);
  const current = tokensFromJson(stored);
  const original = stored === undefined ? "default" : current === undefined ? "unknown"
    : contextWindows.some((tokens) => tokens === current) ? String(current) : "custom";
  const [choice, setChoice] = useState(original);
  const [custom, setCustom] = useState(current === undefined ? "" : formatK(current));
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const editable = canWriteSettingsFile(source) && (env === undefined || isJsonObject(env));
  const tokens = choice === "default" || choice === "unknown" ? undefined
    : choice === "custom" ? tokensFromK(custom) : Number(choice);
  const changed = choice === "default" ? stored !== undefined
    : choice !== "unknown" && (tokens === undefined || tokens !== current);

  function select(next: string) {
    if (next !== "default" && next !== "custom" && !contextWindows.some((tokens) => String(tokens) === next)) return;
    setChoice(next);
    setError(undefined);
    if (next !== "custom") setCustom(next === "default" ? "" : formatK(Number(next)));
  }

  async function submit() {
    if (!editable || busy || !changed || choice === "unknown") return;
    if (choice !== "default" && tokens === undefined) {
      setError(zh ? "请输入正数 K 值，最多三位小数，且换算后的 tokens 必须是安全整数。" : "Enter a positive K value with up to three decimal places that converts to a safe whole-token count.");
      return;
    }
    // The preview exposes only validated numeric context fields. Never copy env.
    const change: FieldChange = choice === "default" ? { kind: "remove", path: windowPath }
      : { kind: "set", path: windowPath, json: JSON.stringify(String(tokens)) };
    setError(undefined);
    setBusy(true);
    try {
      await save(source.id, change);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="flex flex-col gap-3" aria-label={zh ? "Claude 上下文窗口" : "Claude context window"}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-[13px] font-medium">{zh ? "Claude 上下文窗口" : "Claude context window"}</h2>
        {stored !== undefined && <Badge tone={current === undefined ? "warn" : "ok"}>{zh ? "此文件已设置" : "Set in this file"}</Badge>}
      </div>
      <p className="text-[12px] leading-relaxed text-[var(--color-fg-muted)]">{zh
        ? "设置 Claude Code 用于估算的上下文容量，不会扩大模型或网关实际支持的窗口，也不是单模型容量配置。"
        : "Set the context capacity Claude Code assumes. This does not enlarge the model or gateway’s real window and is not a per-model capacity setting."}</p>
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label={zh ? "上下文窗口" : "Context window"} hint="env.CLAUDE_CODE_MAX_CONTEXT_TOKENS">
          <Select aria-label={zh ? "上下文窗口" : "Context window"} value={choice} disabled={!editable || busy} onChange={(event) => select(event.target.value)}>
            <option value="default">{zh ? "模型默认（未设置）" : "Model default (unset)"}</option>
            {contextWindows.map((tokens) => <option key={tokens} value={String(tokens)}>{tokens === 1_000_000 ? "1M · 1000K" : `${formatK(tokens)}K`}</option>)}
            <option value="custom">{zh ? "自定义" : "Custom"}</option>
            {original === "unknown" && <option value="unknown" disabled>{zh ? "已有值无法解析" : "Unrecognized stored value"}</option>}
          </Select>
        </Field>
        <Field label={zh ? "自定义窗口（K）" : "Custom window (K)"} hint={tokens === undefined
          ? (zh ? "1K = 1000 tokens；最多三位小数。" : "1K = 1000 tokens; up to three decimal places.") : tokenSummary(tokens)}>
          <Input mono inputMode="decimal" maxLength={20} value={choice === "custom" ? custom : tokens === undefined ? "" : formatK(tokens)}
            aria-label={zh ? "自定义上下文窗口（K）" : "Custom context window (K)"} disabled={!editable || busy || choice !== "custom"}
            placeholder="1000" onChange={(event) => { setCustom(event.target.value); setError(undefined); }}
            onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) void submit(); }} />
        </Field>
      </div>
      <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)]">{zh ? "此文件当前值：" : "Current value in this file: "}
        {stored === undefined ? (zh ? "未设置；采用模型默认。" : "Unset; use the model default.")
          : current === undefined ? (zh ? "已设置，但不能解析为窗口大小。可选择新值或移除；原文通过高级 JSON 查看。" : "Set, but not recognized as a window size. Choose a replacement or remove it; inspect the original in Advanced JSON.") : tokenSummary(current)}</p>
      <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)]">{zh
        ? "此变量用于校正网关或自定义模型 ID 的容量。对 CLI 已识别的 Claude 模型，仅设置它不会改变窗口。本应用不会自动关闭压缩来强行应用容量。"
        : "This variable corrects capacity for gateway or custom model IDs. For Claude models recognized by the CLI, setting it alone does not change the window. This app does not disable compaction to force the capacity."}</p>
      {error && <p role="alert" className="text-[11px] text-[var(--color-danger)]">{error}</p>}
      {editable && <div className="flex justify-end"><Button size="sm" variant="primary" disabled={busy || !changed} onClick={() => void submit()}>
        {zh ? "保存上下文窗口" : "Save context window"}
      </Button></div>}
    </section>
  );
}

const legacyCompactPath = ["env", "CLAUDE_CODE_AUTO_COMPACT_WINDOW"];
type CompactMode = "default" | "full" | "custom" | "inherit" | "unknown";

function compactMode(stored: unknown, full: number | undefined, inherited: boolean): CompactMode {
  if (stored === undefined) return inherited ? "inherit" : "default";
  if (stored === "auto") return "default";
  if (typeof stored !== "number" || !Number.isSafeInteger(stored) || stored < minCompactTokens) return "unknown";
  return stored === full ? "full" : "custom";
}

function compactModelNames(source: Source): string[] {
  const models = valueAt(source.data ?? undefined, ["modelSettings"]);
  return isJsonObject(models) ? Object.keys(models).filter((name) => name.trim() && !name.includes("\0") && name.length <= 16_384) : [];
}

function modelCompactCount(source: Source): number {
  const models = valueAt(source.data ?? undefined, ["modelSettings"]);
  return compactModelNames(source).filter((name) => valueAt(models, [name, "autoCompactWindow"]) !== undefined).length;
}

function LongConversationEditor({ source, zh, save, initialModel, onModelSelect }: ContextProps & ModelSelection) {
  const data = source.data ?? undefined;
  const models = valueAt(data, ["modelSettings"]);
  const names = compactModelNames(source);
  const general = valueAt(data, ["autoCompactWindow"]);
  const full = tokensFromJson(valueAt(data, windowPath), minCompactTokens);
  const legacy = valueAt(data, legacyCompactPath);
  const [target, setTarget] = useState(() => names.includes(initialModel) ? initialModel : "");
  const path = target ? ["modelSettings", target, "autoCompactWindow"] : ["autoCompactWindow"];
  const stored = valueAt(data, path);
  const [mode, setMode] = useState<CompactMode>(() => target && !isJsonObject(valueAt(models, [target])) ? "unknown"
    : compactMode(stored, full, !!target && stored === undefined && general !== undefined));
  const [custom, setCustom] = useState(() => formatK(tokensFromJson(stored, minCompactTokens) ?? tokensFromJson(general, minCompactTokens) ?? initialCompactTokens));
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const env = valueAt(data, ["env"]);
  const model = target ? valueAt(models, [target]) : undefined;
  const invalidModel = !!target && (!isJsonObject(models) || !isJsonObject(model));
  const editable = canWriteSettingsFile(source) && (env === undefined || isJsonObject(env)) && !invalidModel;
  const customTokens = tokensFromK(custom, minCompactTokens);
  const tokens = mode === "full" ? full : mode === "custom" ? customTokens : undefined;

  function selectTarget(next: string) {
    if (next && !names.includes(next)) return;
    const value = next ? valueAt(models, [next, "autoCompactWindow"]) : general;
    setTarget(next);
    onModelSelect(next);
    setMode(next && !isJsonObject(valueAt(models, [next])) ? "unknown" : compactMode(value, full, !!next && value === undefined && general !== undefined));
    setCustom(formatK(tokensFromJson(value, minCompactTokens) ?? tokensFromJson(general, minCompactTokens) ?? initialCompactTokens));
    setError(undefined);
  }

  function changes(): FieldChange[] | undefined {
    if (mode === "unknown" || mode === "inherit") return [];
    const edits: FieldChange[] = [];
    if (mode === "default") {
      if (!target && stored !== undefined) edits.push({ kind: "remove", path });
      // `auto` explicitly chooses this model's default, instead of inheriting a
      // numeric top-level threshold. Do not materialize an unnecessary entry.
      if (target && stored !== "auto" && (stored !== undefined || general !== undefined)) {
        edits.push({ kind: "set", path, json: '"auto"' });
      }
    } else {
      if (tokens === undefined) return undefined;
      if (stored !== tokens) edits.push({ kind: "set", path, json: String(tokens) });
    }
    // The legacy variable takes precedence over file thresholds. Its removal is
    // explicit in the helper and in the same confirmation as the selected edit.
    if (legacy !== undefined) edits.push({ kind: "remove", path: legacyCompactPath });
    return edits;
  }

  const planned = changes();
  const changed = planned === undefined || planned.length > 0;

  async function submit() {
    if (!editable || busy || !changed || mode === "unknown" || mode === "inherit") return;
    const edits = changes();
    if (!edits) {
      setError(mode === "full"
        ? (zh ? "先在上方声明至少 100K 的上下文窗口；本应用不会猜测模型容量。" : "First declare a context window of at least 100K above; this app does not guess model capacity.")
        : (zh ? "压缩阈值至少为 100K，最多三位小数，且换算后的 tokens 必须是安全整数。" : "Use at least 100K with up to three decimal places that converts to a safe whole-token count."));
      return;
    }
    if (!edits.length) return;
    setError(undefined);
    setBusy(true);
    try {
      await save(source.id, { kind: "batch", changes: edits });
    } finally {
      setBusy(false);
    }
  }

  const current = typeof stored === "number" ? tokensFromJson(stored, minCompactTokens) : undefined;
  const legacyTokens = tokensFromJson(legacy, minCompactTokens);
  const count = modelCompactCount(source);

  return (
    <section className="flex flex-col gap-3 border-t border-[var(--color-border)] pt-4" aria-label={zh ? "长对话" : "Long conversations"}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-[13px] font-medium">{zh ? "长对话" : "Long conversations"}</h2>
        {stored !== undefined && <Badge tone={stored === "auto" || current !== undefined ? "ok" : "warn"}>{zh ? "此文件已设置" : "Set in this file"}</Badge>}
      </div>
      <p className="text-[12px] leading-relaxed text-[var(--color-fg-muted)]">{zh
        ? "压缩窗口与上下文容量分别配置。选择通用项或文件中已有的模型，只修改所选阈值，保留其他模型设置。"
        : "Compaction windows and context capacity are separate. Choose the fallback or an existing model; only the selected threshold changes, preserving other model settings."}</p>
      <Field label={zh ? "阈值写入位置" : "Threshold destination"}>
        <Select value={target} aria-label={zh ? "阈值写入位置" : "Threshold destination"} disabled={busy} onChange={(event) => selectTarget(event.target.value)}>
          <option value="">{zh ? "通用设置 · autoCompactWindow" : "Fallback · autoCompactWindow"}</option>
          {names.map((name) => {
            const value = valueAt(models, [name, "autoCompactWindow"]);
            const number = typeof value === "number" ? tokensFromJson(value, minCompactTokens) : undefined;
            const note = !isJsonObject(valueAt(models, [name])) ? (zh ? "条目格式无效" : "invalid entry")
              : value === "auto" ? "auto" : number !== undefined ? `${formatK(number)}K`
                : value === undefined ? (zh ? "未设置" : "unset") : (zh ? "无法解析" : "unrecognized");
            return <option key={name} value={name}>{`${name} · ${note}`}</option>;
          })}
        </Select>
      </Field>
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label={zh ? "长对话模式" : "Long-conversation mode"}>
          <Select value={mode} aria-label={zh ? "长对话模式" : "Long-conversation mode"} disabled={!editable || busy} onChange={(event) => {
            const next = event.target.value;
            if (next === "default" || next === "custom" || (next === "full" && full !== undefined)) { setMode(next); setError(undefined); }
          }}>
            <option value="custom">{customTokens === undefined
              ? (zh ? "指定阈值时压缩" : "Compact at a custom threshold")
              : `${formatK(customTokens)}K ${zh ? "时压缩" : "compaction"}`}</option>
            <option value="default">{zh ? "默认窗口" : "Default window"}</option>
            <option value="full" disabled={full === undefined}>{full === undefined
              ? (zh ? "完整窗口（先声明容量）" : "Full window (declare capacity first)")
              : `${zh ? "完整窗口" : "Full window"} · ${formatK(full)}K`}</option>
            {mode === "inherit" && <option value="inherit" disabled>{zh ? "继承通用设置" : "Inherited fallback"}</option>}
            {mode === "unknown" && <option value="unknown" disabled>{zh ? "已有值无法解析" : "Unrecognized stored value"}</option>}
          </Select>
        </Field>
        <Field label={zh ? "压缩窗口（K）" : "Compaction window (K)"} hint={tokens === undefined
          ? (zh ? "1K = 1000 tokens；自定义值至少 100K。" : "1K = 1000 tokens; custom values must be at least 100K.") : tokenSummary(tokens)}>
          <Input mono inputMode="decimal" maxLength={20} value={mode === "custom" ? custom : mode === "full" && full !== undefined ? formatK(full) : ""}
            aria-label={zh ? "压缩窗口（K）" : "Compaction window (K)"} disabled={!editable || busy || mode !== "custom"}
            placeholder="272" onChange={(event) => { setCustom(event.target.value); setError(undefined); }}
            onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) void submit(); }} />
        </Field>
      </div>
      <code className="text-[11px] [overflow-wrap:anywhere] text-[var(--color-fg-subtle)]">{path.join(" › ")}</code>
      <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)]">{zh ? "此位置当前值：" : "Current value at this path: "}
        {stored === "auto" ? (zh ? "auto；使用该模型的默认窗口。" : "auto; use this model’s default window.")
          : current !== undefined ? tokenSummary(current)
            : stored !== undefined ? (zh ? "不能解析；原文通过高级 JSON 查看。" : "Unrecognized; inspect the original in Advanced JSON.")
              : target && general !== undefined ? (zh ? "未设置；可能使用此文件的通用阈值。" : "Unset; the fallback threshold in this file may apply.")
                : (zh ? "未设置；由 Claude Code 选择默认窗口。" : "Unset; Claude Code chooses its default window.")}</p>
      <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)]">{mode === "full" ? (zh
        ? "完整窗口按上方声明的容量写入数值阈值；CLI 仍受模型窗口限制并预留输出空间。空闲压缩仍可能提前发生，本次不修改 idleCompaction。"
        : "Full window writes a numeric threshold from the capacity declared above; the CLI still caps it to the model’s window and reserves output space. Idle compaction may still occur earlier; idleCompaction is unchanged.") : mode === "default" ? (zh
        ? target ? "默认窗口写入此模型的 auto，不移除其他模型设置。" : "默认窗口移除此文件的通用阈值，不移除单模型阈值。"
        : target ? "Default window saves auto for this model, preserving other model settings." : "Default window removes this file’s fallback threshold, preserving per-model thresholds.") : (zh
        ? "自定义阈值以 tokens 保存。启动参数、其他文件和环境变量仍可能覆盖它。"
        : "Custom thresholds are saved as tokens. Launch flags, other files, and environment variables can still override them.")}</p>
      {invalidModel && <Banner tone="warn">{zh
        ? "此模型的设置不是 JSON 对象，不能逐项写入。请在高级 JSON 中修正后再编辑。"
        : "This model’s settings are not a JSON object and cannot be edited by field. Correct them in Advanced JSON first."}</Banner>}
      {!target && count > 0 && <Banner tone="warn">{zh
        ? `此文件有 ${count} 个单模型压缩阈值，可能优先于通用阈值。可在「阈值写入位置」中逐个查看和编辑。`
        : `This file has ${count} per-model compaction thresholds that may take precedence over the fallback. View and edit them using Threshold destination.`}</Banner>}
      {legacy !== undefined && <Banner tone="warn">{zh
        ? `此文件还有 env.CLAUDE_CODE_AUTO_COMPACT_WINDOW${legacyTokens === undefined ? "" : `（${formatK(legacyTokens)}K）`}。保存任一可选模式会在同一次确认中移除此覆盖，可能影响使用此文件的其他模型。`
        : `This file also has env.CLAUDE_CODE_AUTO_COMPACT_WINDOW${legacyTokens === undefined ? "" : ` (${formatK(legacyTokens)}K)`}. Saving any selectable mode removes this override in the same confirmation, which may affect other models using this file.`}</Banner>}
      {valueAt(data, ["env", "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"]) !== undefined && <Banner tone="warn">{zh
        ? "此文件有 CLAUDE_AUTOCOMPACT_PCT_OVERRIDE 百分比设置，会影响压缩时机；本次保存保留它。"
        : "This file has a CLAUDE_AUTOCOMPACT_PCT_OVERRIDE percentage setting affecting compaction timing; this save preserves it."}</Banner>}
      {(valueAt(data, ["autoCompactEnabled"]) === false || valueAt(data, ["env", "DISABLE_AUTO_COMPACT"]) === "1" || valueAt(data, ["env", "DISABLE_COMPACT"]) === "1") && <Banner tone="warn">{zh
        ? "此文件关闭了自动压缩或全部压缩。窗口保存不会重新开启压缩；请另行检查对应开关。"
        : "This file disables automatic or all compaction. Saving a window does not re-enable it; review the corresponding switch separately."}</Banner>}
      {valueAt(data, ["env", "CLAUDE_CODE_DISABLE_1M_CONTEXT"]) === "1" && <Banner tone="warn">{zh
        ? "此文件设置了 CLAUDE_CODE_DISABLE_1M_CONTEXT=1，可能限制实际窗口。保存会保留该限制。"
        : "This file sets CLAUDE_CODE_DISABLE_1M_CONTEXT=1, which may restrict the actual window. This save preserves that limit."}</Banner>}
      {valueAt(data, ["env", "CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT"]) !== undefined && <Banner tone="warn">{zh
        ? "此文件还配置了未知模型的窗口检查开关，本次保存保留它；不能据此确认会话何时压缩。"
        : "This file also configures window enforcement for unknown models. This save preserves it and cannot establish when a session will compact."}</Banner>}
      {error && <p role="alert" className="text-[11px] text-[var(--color-danger)]">{error}</p>}
      {editable && <div className="flex justify-end"><Button size="sm" variant="primary" disabled={busy || !changed} onClick={() => void submit()}>
        {zh ? "保存长对话设置" : "Save long-conversation settings"}
      </Button></div>}
    </section>
  );
}

export function contextMatches(query: string): boolean {
  const term = query.trim().toLowerCase();
  return !term || [
    "上下文与长对话", "上下文容量", "压缩阈值", "单模型压缩", "阈值写入位置", "默认窗口", "完整窗口", "magpie", "context window", "long conversations", "compaction", "full window", "default window",
    "autoCompactWindow", "modelSettings.autoCompactWindow", "autoCompactEnabled", "env.CLAUDE_CODE_MAX_CONTEXT_TOKENS", "env.CLAUDE_CODE_AUTO_COMPACT_WINDOW",
    "env.CLAUDE_AUTOCOMPACT_PCT_OVERRIDE", "env.DISABLE_AUTO_COMPACT", "env.DISABLE_COMPACT", "env.CLAUDE_CODE_DISABLE_1M_CONTEXT", "env.CLAUDE_CODE_DISABLE_UNKNOWN_MODEL_WINDOW_ENFORCEMENT",
  ].some((text) => text.toLowerCase().includes(term));
}

export function ContextSettings({ source, sources, zh, save, initialModel, onModelSelect }: ContextProps & ModelSelection & { sources: Source[] }) {
  const data = source.data ?? undefined;
  const env = valueAt(data, ["env"]);
  const unreadable = source.status !== "present" && source.status !== "missing";
  const invalidEnv = env !== undefined && !isJsonObject(env);
  const otherSources = sources.filter((other) => other.id !== source.id && (
    valueAt(other.data ?? undefined, windowPath) !== undefined || valueAt(other.data ?? undefined, ["autoCompactWindow"]) !== undefined || modelCompactCount(other) > 0
  ));

  return (
    <Card title={zh ? "上下文与长对话" : "Context and long conversations"}>
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-2">
          <Badge>{scopeLabel(source.scope, zh)}</Badge>
          {!canWriteSettingsFile(source) && <Badge>{zh ? "只读" : "Read-only"}</Badge>}
          <span className="text-[11px] text-[var(--color-fg-subtle)]">{zh ? "读取原生配置，兼容 Magpie 已应用的值。" : "Read native settings, including values applied by Magpie."}</span>
        </div>
        {unreadable ? <Banner tone="warn">{zh ? "无法读取此文件的当前值。重新加载或修正文件后再编辑。" : "Current values could not be read. Reload or correct the file before editing."}</Banner> : invalidEnv ? (
          <Banner tone="warn">{zh ? "此文件的 env 不是 JSON 对象。请在高级 JSON 中修正后再编辑上下文设置。" : "The env field is not a JSON object. Correct it in Advanced JSON before editing context settings."}</Banner>
        ) : <>
          <ContextWindowEditor {...{ source, zh, save }} />
          <LongConversationEditor {...{ source, zh, save, initialModel, onModelSelect }} />
        </>}
        <p className="text-[11px] leading-relaxed text-[var(--color-fg-subtle)]">{zh
          ? "Magpie 的默认／完整模式依赖其模型目录和预算；原生文件只保留已生成的数值，没有可读取的模式标记。本页不重算 Magpie 的预算，也不从最外层字段缺失推断单模型未配置。修改后由 Claude Code 决定会话何时采用。"
          : "Magpie’s default/full modes depend on its model catalog and budgets. Native files retain the generated values without a readable mode flag. This page does not recalculate Magpie budgets or infer missing per-model settings from an absent fallback. Claude Code decides when sessions adopt edits."}</p>
        {otherSources.length > 0 && <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--color-fg-subtle)]">
          <span>{zh ? "其他文件也有窗口或单模型阈值：" : "Other files also configure windows or per-model thresholds:"}</span>
          {otherSources.map((other) => <span key={other.id} title={other.path}><Badge>{scopeLabel(other.scope, zh)}</Badge></span>)}
        </div>}
      </div>
    </Card>
  );
}
