import { useState } from "react";
import { RotateCcw } from "lucide-react";
import { PageContainer } from "../components/shell/PageContainer";
import { canWriteSettingsFile, ScopeGuide, SourcePicker, SourceSummary } from "../components/config/SourcePicker";
import { isJsonObject, SettingRow, valueAt } from "../components/config/SettingRow";
import { ContextSettings, contextMatches } from "../components/config/ContextSettings";
import { DefaultModelInput } from "../components/config/DefaultModelInput";
import { Banner, Button, Card, CodeEditor, EmptyState, Field, Input, SearchInput, Segmented, Select } from "../components/ui";
import { type ConfigPageProps, type Definition, type Source } from "../lib/config";

type Mode = "structured" | "json";

export function Settings({ snapshot, zh, refresh, save, reveal }: ConfigPageProps) {
  const [selected, setSelected] = useState("");
  const [mode, setMode] = useState<Mode>("structured");
  const [query, setQuery] = useState("");
  const [contextModel, setContextModel] = useState({ path: "", name: "" });
  // The backend supplies settings files in precedence order, lowest first.
  const sources = snapshot.sources.filter((source) => source.kind === "settings");
  const source = sources.find((item) => item.id === selected) ?? sources[0];
  const definitions = snapshot.definitions.filter((item) => item.page === "settings" || (source?.scope === "managed" && item.page === "policy"));
  const matchesDefinition = (item: Definition) => {
    const term = query.trim().toLowerCase();
    const fields = [item.key, item.label, item.zhLabel, item.description, item.zhDescription];
    if (item.key === "modelSettings") fields.push("modelSettings.effortLevel", "单模型推理强度");
    return fields.some((field) => field.toLowerCase().includes(term));
  };
  const showContext = contextMatches(query) || definitions.some((item) => item.key === "autoCompactWindow" && matchesDefinition(item));
  const filtered = definitions.filter((item) => item.key !== "autoCompactWindow" && matchesDefinition(item));
  const effortChoices = definitions.find((item) => item.key === "effortLevel")?.choices ?? [];

  return (
    <PageContainer
      title={zh ? "设置" : "Settings"}
      description={zh
        ? "按文件查看和编辑 Claude Code 设置。磁盘预览不包含启动参数、进程环境变量的覆盖值或远程策略。"
        : "View and edit Claude Code settings by file. The disk preview excludes launch flags, process environment overrides, and remote policy."}
      actions={<Button variant="tonal" size="sm" onClick={refresh}><RotateCcw size={15} strokeWidth={2.2} />{zh ? "刷新" : "Refresh"}</Button>}
    >
      {source ? (
        <div className="flex flex-col gap-4">
          <ScopeGuide zh={zh} />
          <div className="flex flex-col gap-6 lg:flex-row">
            <SourcePicker sources={sources} selected={source.id} onSelect={setSelected} zh={zh} />
            <div className="flex min-w-0 flex-1 flex-col gap-4">
              <div className="section-enter flex flex-col gap-3" key={JSON.stringify([source.id, source.path, source.status, source.issue, source.writable])}>
                <SourceSummary source={source} zh={zh} explainScope />
                {source.issue && <Banner tone="warn">{source.issue}</Banner>}
              </div>
              <div className="flex flex-wrap items-center justify-between gap-3">
                <Segmented<Mode> value={mode} onChange={setMode} options={[
                  { value: "structured", label: zh ? "常用设置" : "Structured settings" },
                  { value: "json", label: zh ? "高级 JSON" : "Advanced JSON" },
                ]} />
                {mode === "structured" && <SearchInput value={query} onChange={setQuery} className="section-enter w-[280px] max-w-full"
                  placeholder={zh ? "搜索设置" : "Search settings"} />}
              </div>
              <div className="section-enter" key={JSON.stringify([source.id, source.path, mode])}>
                <div key={snapshot.generation}>
                  {mode === "json" ? <AdvancedJson source={source} zh={zh} save={save} reveal={reveal} /> : !showContext && filtered.length === 0 ? (
                    <EmptyState title={zh ? "没有匹配的设置" : "No matching settings"}
                      desc={zh ? "可按设置名称、JSON 键名或说明搜索。" : "Search by setting name, JSON key, or description."} />
                  ) : (
                    <div className="flex flex-col gap-4">
                      {showContext && <ContextSettings {...{ source, sources, zh, save }}
                        initialModel={contextModel.path === source.path ? contextModel.name : ""}
                        onModelSelect={(name) => setContextModel({ path: source.path, name })} />}
                      {filtered.length > 0 && <Card flush>
                        {filtered.map((definition, index) => (
                          <SettingRow key={definition.key} {...{ definition, index, source, sources, zh, reveal, save }} animate={false}
                            preview={snapshot.settings.find((item) => item.key === definition.key)}
                            control={definition.key === "model" ? (state) => <DefaultModelInput {...state} {...{ source, sources, zh }} generation={snapshot.generation} /> : undefined}>
                            {definition.key === "modelSettings" && effortChoices.length > 0 && (
                              <ModelEffortEditor {...{ source, definition, zh, reveal, save }} choices={effortChoices} />
                            )}
                          </SettingRow>
                        ))}
                      </Card>}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : <EmptyState title={zh ? "没有设置文件" : "No settings files"} />}
    </PageContainer>
  );
}

interface FileEditorProps extends Pick<ConfigPageProps, "zh" | "save" | "reveal"> {
  source: Source;
}

function AdvancedJson({ source, zh, save, reveal }: FileEditorProps) {
  const [draft, setDraft] = useState<{ text: string; original: string }>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const writable = canWriteSettingsFile(source);
  const exists = source.status === "present";
  const creatable = source.status === "missing" && writable;
  const editorText = draft?.text ?? (source.data ? JSON.stringify(source.data, null, 2) : "{}");

  async function open() {
    setError(undefined);
    setBusy(true);
    try {
      // The store uses "{}\n" as its no-op baseline for a missing file.
      const raw = exists ? await reveal(source.id, []) : "{\n}\n";
      if (raw === null) setError(zh ? "无法读取文件。请重新加载。" : "The file could not be read. Reload before editing.");
      else setDraft({ text: raw, original: raw });
    } catch {
      setError(zh ? "无法显示文件内容。" : "Could not reveal the file contents.");
    } finally {
      setBusy(false);
    }
  }

  async function submit(raw: string) {
    try {
      if (!isJsonObject(JSON.parse(raw))) {
        setError(zh ? "设置文件必须是 JSON 对象。" : "A settings file must contain a JSON object.");
        return;
      }
    } catch {
      setError(zh ? "请输入有效的 JSON。" : "Enter valid JSON.");
      return;
    }
    setError(undefined);
    setBusy(true);
    try {
      // JSON.parse validates; it must never be used to recreate the file text.
      if (await save(source.id, { kind: "set", path: [], json: raw })) setDraft(undefined);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card title={zh ? "高级 JSON" : "Advanced JSON"}>
      <div className="flex flex-col gap-3">
        <Banner tone="warn">{writable ? (zh
          ? "预览默认隐藏敏感值。显示后可能看到凭据；保存会替换整个文件，而不只是当前设置。"
          : "Sensitive values are masked in the preview. Revealing may display credentials; saving replaces the entire file, not just one setting.") : (zh
          ? "此文件不可编辑。预览默认隐藏敏感值；显示原始 JSON 仅供检查，可能显示凭据。"
          : "This file cannot be edited. The preview masks sensitive values. Reveal raw JSON only to inspect it; it may display credentials.")}</Banner>
        {(exists || source.status === "missing") && (
          <div role="group" aria-label={zh ? "设置 JSON" : "Settings JSON"}>
            <CodeEditor value={editorText} readOnly={!draft || !writable || busy}
              onChange={(text) => { if (draft) { setDraft({ ...draft, text }); setError(undefined); } }} />
          </div>
        )}
        {error && <p role="alert" className="text-[12px] text-[var(--color-danger)]">{error}</p>}
        <div className="flex flex-wrap items-center justify-end gap-2">
          {draft ? (
            <>
              {draft.text !== draft.original && <span className="mr-auto text-[11px] text-[var(--color-fg-subtle)]">
                {zh ? "隐藏会丢弃未保存的修改。" : "Hiding discards unsaved changes."}
              </span>}
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => { setDraft(undefined); setError(undefined); }}>
                {exists ? (zh ? "隐藏 JSON" : "Hide JSON") : (zh ? "取消" : "Cancel")}
              </Button>
              {writable && <Button size="sm" variant="primary" disabled={busy || (exists && draft.text === draft.original)}
                onClick={() => void submit(draft.text)}>{zh ? "保存文件" : "Save file"}</Button>}
            </>
          ) : (exists || creatable) && (
            <Button size="sm" variant="tonal" disabled={busy} onClick={() => void open()}>
              {exists ? (zh ? "显示原始 JSON" : "Reveal raw JSON") : (zh ? "新建 JSON" : "Create JSON")}
            </Button>
          )}
        </div>
      </div>
    </Card>
  );
}

function ModelEffortEditor({ source, definition, choices, zh, save, reveal }: FileEditorProps & { definition: Definition; choices: string[] }) {
  const [model, setModel] = useState("");
  const [draft, setDraft] = useState("");
  const [original, setOriginal] = useState<string>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const modelId = model.trim();
  const models = valueAt(source.data ?? undefined, ["modelSettings"]);
  const item = valueAt(models, [modelId]);
  const invalidShape = (models !== undefined && !isJsonObject(models)) || (item !== undefined && !isJsonObject(item));
  const path = ["modelSettings", modelId, "effortLevel"];
  const configured = valueAt(item, ["effortLevel"]) !== undefined;
  const editable = canWriteSettingsFile(source) && definition.scopes.includes(source.scope === "legacyLocal" ? "local" : source.scope);
  const modelNames = isJsonObject(models) ? Object.keys(models) : [];

  function selectModel(name: string) {
    setModel(name);
    setDraft("");
    setOriginal(undefined);
    setError(undefined);
  }

  async function loadEffort() {
    setError(undefined);
    setBusy(true);
    try {
      const raw = await reveal(source.id, path);
      const effort: unknown = raw === null ? null : JSON.parse(raw);
      if (typeof effort === "string" && choices.includes(effort)) {
        setOriginal(effort);
        setDraft(effort);
      } else {
        setError(zh ? "当前值不是可选的推理强度；可在上方查看设置 JSON。" : "The stored value is not a supported effort. View the settings JSON above to inspect it.");
      }
    } catch {
      setError(zh ? "无法显示此模型的推理强度。" : "Could not reveal the effort for this model.");
    } finally {
      setBusy(false);
    }
  }

  async function submit(remove: boolean) {
    if (!editable || invalidShape || !modelId || (remove ? !configured : !choices.includes(draft))) return;
    setError(undefined);
    setBusy(true);
    try {
      if (await save(source.id, remove ? { kind: "remove", path } : { kind: "set", path, json: JSON.stringify(draft) })) {
        setDraft("");
        setOriginal(undefined);
      }
    } finally {
      setBusy(false);
    }
  }

  if (!editable) return null;

  return (
    <div className="mt-3 flex flex-col gap-2 rounded-[var(--radius-md)] border border-[var(--color-border)] p-3">
      <h2 className="text-[13px] font-medium text-[var(--color-fg)]">{zh ? "单模型推理强度" : "Per-model effort"}</h2>
      <p className="text-[12px] leading-relaxed text-[var(--color-fg-muted)]">{zh
        ? "Opus 5.5、Sonnet 5.5、Haiku 5.5 和 Fable 5.2 及后续版本不使用用户文件顶层的 effortLevel。请在用户范围按模型 ID 设置。"
        : "Opus 5.5, Sonnet 5.5, Haiku 5.5, and Fable 5.2 or later do not use the user file’s top-level effortLevel. Set the user preference by model ID here."}</p>
      <div className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_170px]">
        <Field label={zh ? "规范模型 ID" : "Canonical model ID"}>
          <Input mono value={model} disabled={busy} spellCheck={false} autoComplete="off" onChange={(e) => selectModel(e.target.value)} />
        </Field>
        <Field label={zh ? "推理强度" : "Effort"}>
          <Select aria-label={zh ? "推理强度" : "Effort"} value={draft} disabled={busy || !editable || invalidShape || !modelId}
            onChange={(e) => { setDraft(e.target.value); setError(undefined); }}>
            <option value="" disabled>{configured ? (zh ? "值已隐藏" : "Value hidden") : (zh ? "未设置" : "Not set")}</option>
            {choices.map((choice) => <option key={choice} value={choice}>{choice}</option>)}
          </Select>
        </Field>
      </div>
      {modelNames.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="mr-1 text-[11px] text-[var(--color-fg-subtle)]">{zh ? "文件中的模型" : "Models in this file"}</span>
          {modelNames.map((name) => <Button key={name} size="sm" variant={name === model ? "tonal" : "ghost"} disabled={busy}
            className="max-w-full font-mono" onClick={() => selectModel(name)}><span className="truncate">{name}</span></Button>)}
        </div>
      )}
      {invalidShape && <p className="text-[11px] text-[var(--color-danger)]">{zh
        ? "此模型设置不是 JSON 对象。请先在上方修正 JSON。"
        : "The model settings here are not a JSON object. Correct the settings JSON above first."}</p>}
      {error && <p role="alert" className="text-[11px] text-[var(--color-danger)]">{error}</p>}
      {modelId && (
        <div className="flex flex-wrap justify-end gap-2">
          {configured && (original === undefined ? (
            <Button size="sm" variant="tonal" disabled={busy} onClick={() => void loadEffort()}>{zh ? "显示当前值" : "Reveal current value"}</Button>
          ) : (
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => { setOriginal(undefined); setDraft(""); }}>{zh ? "隐藏" : "Hide"}</Button>
          ))}
          {editable && configured && <Button size="sm" variant="ghost" disabled={busy} onClick={() => void submit(true)}>{zh ? "移除" : "Remove"}</Button>}
          {editable && <Button size="sm" variant="primary" disabled={busy || invalidShape || !choices.includes(draft) || draft === original}
            onClick={() => void submit(false)}>{zh ? "保存强度" : "Save effort"}</Button>}
        </div>
      )}
    </div>
  );
}
