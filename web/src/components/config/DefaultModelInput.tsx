import { useLayoutEffect, useRef, useState } from "react";
import { Button, Spinner } from "../ui";
import { api, describeError, scopeLabel, type DiscoveredModel, type ModelList, type Source, type SourceModels } from "../../lib/config";
import { MASK, type SettingControl } from "./SettingRow";
import { ModelIdInput, type ModelSuggestions } from "./ModelIdInput";

interface Session {
  live: boolean;
  open: boolean;
  busy: boolean;
  done: boolean;
  info?: SourceModels;
  list?: ModelList;
}

const untaken = new Set<string>();

function mergeModels(local: ModelList, remote?: ModelList): ModelList {
  const models = new Map<string, DiscoveredModel>();
  for (const model of local.models) models.set(model.id, model);
  for (const model of remote?.models ?? []) models.set(model.id, { ...models.get(model.id), ...model });
  return { models: [...models.values()].slice(0, 1000), partial: local.partial || !!remote?.partial || models.size > 1000 };
}

const messages: Record<string, string> = {
  modelDiscovery: "原生网关配置不完整或存在冲突；请检查地址、认证、路由开关及组织策略。已有条目仍可选择。",
  providerAddress: "原生网关地址无效：使用 HTTPS 或回环 IP 的 HTTP，不含凭据、查询或片段，基础地址不要以 /v1 结尾。",
  providerCredential: "原生认证值无效：应为非空值，不含空格或控制字符，且不超过 8192 字节。",
  gatewayAuth: "网关拒绝了模型列表请求。可继续选择已有条目或手填 ID。",
  gatewayTimeout: "模型列表请求超时。可继续选择已有条目或手填 ID，重新打开可重试。",
  gatewayNetwork: "无法连接网关或读取模型列表。可继续使用已有条目或手填 ID。",
  gatewayRedirect: "网关重定向了模型列表请求，本应用不跟随重定向。",
  gatewayUnsupportedRoute: "网关不支持 GET /v1/models。可选择已有条目或手填 ID。",
  gatewayTooLarge: "模型列表超过 1 MiB，未载入。可继续使用已有条目或手填 ID。",
  gatewayMalformed: "网关没有返回有效的模型列表。可继续使用已有条目或手填 ID。",
};

export function DefaultModelInput({ value, editable, busy, submit, source, sources, generation, zh }: SettingControl & {
  source: Source;
  sources: Source[];
  generation: number;
  zh: boolean;
}) {
  const initial = typeof value === "string" && value !== MASK ? value : "";
  const [text, setText] = useState(initial);
  const [original, setOriginal] = useState(initial);
  const [open, setOpen] = useState(false);
  const [suggestions, setSuggestions] = useState<ModelSuggestions>({ kind: "idle" });
  const [loading, setLoading] = useState(false);
  const [issue, setIssue] = useState<string>();
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState("");
  const [info, setInfo] = useState<SourceModels>();
  const dirty = useRef(false);
  const session = useRef<Session>({ live: true, open: false, busy: false, done: false });
  useLayoutEffect(() => {
    const current: Session = { live: true, open: false, busy: false, done: false };
    session.current = current;
    return () => { current.live = false; };
  }, [generation, source.id, source.path]);

  function explain(err: unknown) {
    const failure = describeError(err, zh);
    const message = zh ? messages[failure.code] ?? failure.message : failure.message;
    return message + (failure.path ? ` · ${failure.path}` : "");
  }

  function close() {
    session.current.open = false;
    setOpen(false);
  }

  async function show() {
    if (!editable || busy) return;
    const current = session.current;
    if (!current.live) return;
    current.open = true;
    setOpen(true);
    if (current.busy) return;
    if (current.done && current.list) {
      setSuggestions({ kind: "ready", result: current.list });
      return;
    }
    current.busy = true;
    setLoading(true);
    setIssue(undefined);
    setNotice("");
    if (!current.info) setSuggestions({ kind: "loading" });
    try {
      const native = current.info ?? await api.sourceModels(generation, source.id);
      if (!current.live) return;
      current.info = native;
      const local = mergeModels(native);
      current.list = local;
      setInfo(native);
      if (native.currentModel !== null) {
        setOriginal(native.currentModel);
        if (!dirty.current) setText(native.currentModel);
      }
      setSuggestions({ kind: "ready", result: local });
      if (!native.canDiscover) {
        current.done = true;
        if (native.issue) setIssue(explain(native.issue));
        return;
      }
      // Closing before the local read completes must not start a later request.
      if (!current.open) return;
      const remote = await api.discoverSourceModels(generation, source.id);
      if (!current.live) return;
      current.list = mergeModels(native, remote);
      current.done = true;
      setSuggestions({ kind: "ready", result: current.list });
      if (remote.models.length === 0) setNotice(zh ? "网关未返回可选模型，保留已有条目和内置别名。" : "The gateway returned no choices; configured entries and built-in aliases are retained.");
    } catch (err) {
      if (!current.live) return;
      const message = explain(err);
      setIssue(message);
      if (current.list) setSuggestions({ kind: "ready", result: current.list });
      else setSuggestions({ kind: "error", message });
    } finally {
      current.busy = false;
      if (current.live) setLoading(false);
    }
  }

  async function save() {
    const model = text.trim();
    if (!editable || busy) return;
    if (!model) {
      setError(zh ? "请输入模型 ID 或选择一个条目；清空设置请使用移除按钮。" : "Enter or choose a model ID; use Remove to clear the setting.");
      return;
    }
    setError(undefined);
    close();
    await submit({ kind: "set", path: ["model"], json: JSON.stringify(model) });
  }

  const connection = sources.find((item) => item.id === info?.connectionSourceId);
  const changed = dirty.current && !!text.trim() && text.trim() !== original;

  return (
    <div className="flex w-[260px] max-w-full flex-col gap-2">
      <ModelIdInput value={text} open={open} suggestions={suggestions} canDiscover={info?.canDiscover ?? false} taken={untaken}
        disabled={!editable || busy} zh={zh} onOpen={() => void show()} onClose={close}
        hint={zh ? "已有条目和内置别名可选；聚焦时仅向可确定的原生网关请求列表，输入只在本机筛选。" : "Choose configured entries or built-in aliases. Focus requests a list only from a resolved native gateway; input is filtered locally."}
        onChange={(next) => { dirty.current = true; setText(next); setError(undefined); }}
        onPick={(model) => { dirty.current = true; setText(model.id); setError(undefined); }} />
      <div className="min-h-5 text-[11px] leading-relaxed [overflow-wrap:anywhere] text-[var(--color-fg-subtle)]">
        {loading ? <span role="status" className="flex items-center gap-1.5"><Spinner />{zh ? "正在读取模型列表…" : "Reading model choices…"}</span>
          : issue ? <span role="status">{issue}</span>
            : notice || (connection ? (zh ? `网关来自${scopeLabel(connection.scope, true)}范围的原生配置。` : `Gateway from native ${scopeLabel(connection.scope, false)} settings.`)
              : value === MASK && !original ? (zh ? "当前原值已隐藏，可选择新的模型替换。" : "The original value is hidden; choose a replacement.") : "")}
      </div>
      {error && <p role="alert" className="text-[11px] text-[var(--color-danger)]">{error}</p>}
      {editable && changed && <div className="flex justify-end"><Button size="sm" variant="primary" disabled={busy} onClick={() => void save()}>{zh ? "保存模型" : "Save model"}</Button></div>}
    </div>
  );
}
