import { useState } from "react";
import { Plus, RotateCcw, Trash2 } from "lucide-react";

import { PageContainer } from "../components/shell/PageContainer";
import { Badge, Banner, Button, Checkbox, CodeEditor, Collapse, Dialog, EmptyState, Field, IconButton, Input, Select, Textarea } from "../components/ui";
import { PageError } from "../components/ui/PageState";
import { type ConfigPageProps, type Json, type Source } from "../lib/config";
import {
  arrayItems, canWrite, editedObject, EditorActions, fieldValue, isObject, MaskedEntry, ownValue,
  readJson, readObject, ResourceRow, SourceDetail, SourceFiles, SourceIssues, SourcePicker, stringValue,
  useResourceSave, type EditorObject,
} from "./resourceEditor";

interface HookRow {
  source: Source;
  event: string;
  index: number;
  group: Json;
}

function applicableEvents(source: Source, events: string[]) {
  const hooks = ownValue(source.data, "hooks");
  if (hooks === undefined) return events;
  if (!isObject(hooks)) return [];
  return events.filter((event) => {
    const groups = ownValue(hooks, event);
    return groups === undefined || Array.isArray(groups);
  });
}

function HookShapeIssues({ sources, zh }: { sources: Source[]; zh: boolean }) {
  return sources.flatMap((source) => {
    const hooks = ownValue(source.data, "hooks");
    if (hooks === undefined) return [];
    const broken = isObject(hooks)
      ? Object.entries(hooks).filter(([, groups]) => !Array.isArray(groups)).map(([event]) => `hooks[${JSON.stringify(event)}]`)
      : ["hooks"];
    return broken.length ? [(
      <Banner key={source.id} tone="warn">
        <SourceDetail source={source} zh={zh} />
        <div>{zh ? "Hook 配置结构无效：" : "Invalid hook configuration at: "}<code className="break-all">{broken.join(", ")}</code></div>
      </Banner>
    )] : [];
  });
}

export function Hooks(props: ConfigPageProps) {
  return <HooksPage key={props.snapshot.generation} {...props} />;
}

function HooksPage({ snapshot, zh, refresh, reveal, save, error }: ConfigPageProps) {
  const [adding, setAdding] = useState(false);
  const [expanded, setExpanded] = useState<string | null>(null);
  const { busy, write } = useResourceSave(save);
  const sources = snapshot.sources.filter((source) => source.kind === "settings");
  const targets = sources.filter((source) => canWrite(source) && applicableEvents(source, snapshot.hookEvents).length > 0);
  const initialSource = targets[0];
  const rows: HookRow[] = [];
  for (const source of sources) {
    const hooks = ownValue(source.data, "hooks");
    if (!isObject(hooks)) continue;
    for (const [event, groups] of Object.entries(hooks)) {
      if (Array.isArray(groups)) groups.forEach((group, index) => rows.push({ source, event, index, group }));
    }
  }
  const closeAdd = () => { if (!busy) setAdding(false); };
  const addLabel = zh ? "新建 Hook" : "New hook";
  const addButton = (
    <Button variant="primary" size="sm" disabled={!initialSource || busy} onClick={() => setAdding(true)}>
      <Plus size={14} />
      {addLabel}
    </Button>
  );

  return (
    <PageContainer
      title={zh ? "钩子" : "Hooks"}
      description={zh ? "此处只显示文件中的 Hook 配置，不会执行 Hook 或预览其实际运行。" : "Shows configured hooks only. This editor does not run hooks or preview their execution."}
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
      <HookShapeIssues sources={sources} zh={zh} />
      {rows.length === 0 ? (
        <EmptyState title={zh ? "没有配置 Hook" : "No hooks configured"} action={addButton} />
      ) : (
        <div className="divide-y divide-[var(--color-border)]">
          {rows.map(({ source, event, index, group }) => {
            const rowKey = JSON.stringify([source.id, event, index]);
            const path = ["hooks", event, String(index)];
            const matcher = isObject(group) ? ownValue(group, "matcher") : undefined;
            const actions = isObject(group) ? ownValue(group, "hooks") : undefined;
            const types = Array.isArray(actions) ? [...new Set(actions.flatMap((action) => {
              const type = isObject(action) ? ownValue(action, "type") : undefined;
              return typeof type === "string" ? [type] : [];
            }))] : [];
            const count = Array.isArray(actions) ? actions.length : null;
            const matchText = count === null ? "—" : typeof matcher === "string" && matcher !== "" ? matcher : (zh ? "匹配全部" : "All matches");
            const countText = count === null ? (zh ? "结构无效" : "Invalid group") : zh ? `${count} 项动作` : `${count} ${count === 1 ? "action" : "actions"}`;
            return (
              <div key={rowKey}>
                <ResourceRow
                  title={event}
                  badges={<Badge tone={count === null ? "warn" : "neutral"}>{countText}</Badge>}
                  summary={types.length ? `${matchText} · ${types.join(", ")}` : matchText}
                  source={source}
                  expanded={expanded === rowKey}
                  disabled={busy}
                  onToggle={() => setExpanded((cur) => cur === rowKey ? null : rowKey)}
                  onDelete={canWrite(source) ? () => { void write(source.id, { kind: "remove", path }); } : undefined}
                  zh={zh}
                />
                <Collapse open={expanded === rowKey}>
                  <div inert={expanded !== rowKey} className="mb-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] p-4">
                    <MaskedEntry source={source} path={path} masked={group} reveal={reveal} disabled={busy} zh={zh}>
                      {(raw) => (
                        <HookForm source={source} group={{ event, index, raw }} events={snapshot.hookEvents} types={snapshot.hookTypes} zh={zh} busy={busy} save={write} onClose={() => setExpanded(null)} />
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
          <p className="mb-4 text-[12px] text-[var(--color-fg-subtle)]">{zh ? "此处不会执行 Hook 或预览其实际运行。" : "This editor does not run hooks or preview their execution."}</p>
          <HookForm source={initialSource} targets={targets} events={snapshot.hookEvents} types={snapshot.hookTypes} zh={zh} busy={busy} save={write} onClose={() => setAdding(false)} />
        </Dialog>
      )}
    </PageContainer>
  );
}

const ACTION_FIELDS: ReadonlyMap<string, string[]> = new Map([
  ["command", ["command"]],
  ["http", ["url"]],
  ["prompt", ["prompt"]],
  ["agent", ["prompt"]],
  ["mcp_tool", ["server", "tool"]],
]);

interface ActionDraft {
  id: number;
  base: EditorObject | null;
  type: string;
  values: Record<string, string>;
}

interface GroupDraft {
  base: EditorObject | null;
  matcher: string;
  actions: ActionDraft[];
}

function readGroup(raw: string): GroupDraft | null {
  const base = readObject(raw);
  if (!base) return null;
  const matcher = fieldValue(base, "matcher");
  if (matcher !== undefined && typeof matcher !== "string") return null;
  const items = arrayItems(base.fields.get("hooks") ?? "");
  if (!items) return null;
  const actions: ActionDraft[] = [];
  for (const [id, text] of items.entries()) {
    const action = readObject(text);
    const type = stringValue(action, "type");
    if (!action || !type) return null;
    const values = Object.fromEntries((ACTION_FIELDS.get(type) ?? []).map((key) => [key, stringValue(action, key)]));
    actions.push({ id, base: action, type, values });
  }
  return { base, matcher: matcher ?? "", actions };
}

function newAction(id: number, type: string): ActionDraft {
  return { id, base: null, type, values: {} };
}

function actionJson({ base, type, values }: ActionDraft) {
  const oldType = stringValue(base, "type");
  const fields = ACTION_FIELDS.get(type) ?? [];
  const updates: [string, string | undefined][] = [];
  if (type !== oldType) {
    updates.push(["type", JSON.stringify(type)]);
    for (const key of ACTION_FIELDS.get(oldType) ?? []) {
      if (!fields.includes(key)) updates.push([key, undefined]);
    }
  }
  for (const key of fields) {
    const value = values[key] ?? "";
    if (value !== fieldValue(base, key)) updates.push([key, JSON.stringify(value)]);
  }
  return editedObject(base, updates);
}

function groupJson({ base, matcher, actions }: GroupDraft) {
  const updates: [string, string | undefined][] = [];
  if (matcher !== stringValue(base, "matcher")) updates.push(["matcher", matcher ? JSON.stringify(matcher) : undefined]);
  const next = actions.map(actionJson);
  const previous = arrayItems(base?.fields.get("hooks") ?? "");
  if (!previous || next.length !== previous.length || next.some((action, index) => action !== previous[index])) {
    const list = next.map((item) => `  ${item.replace(/\n/g, "\n  ")}`).join(",\n");
    updates.push(["hooks", list ? `[\n${list}\n]` : "[]"]);
  }
  return editedObject(base, updates);
}

function HookForm({ source, group, targets, events, types, zh, busy, save, onClose }: {
  source: Source;
  group?: { event: string; index: number; raw: string };
  targets?: Source[];
  events: string[];
  types: string[];
  zh: boolean;
  busy: boolean;
  save: ConfigPageProps["save"];
  onClose: () => void;
}) {
  const defaultType = types.includes("command") ? "command" : (types[0] ?? "");
  const [sourceId, setSourceId] = useState(source.id);
  const [event, setEvent] = useState(group?.event ?? applicableEvents(source, events)[0] ?? "");
  const [draft, setDraft] = useState<GroupDraft>(() => (group && readGroup(group.raw)) || { base: null, matcher: "", actions: [newAction(0, defaultType)] });
  const [advanced, setAdvanced] = useState(() => group ? !readGroup(group.raw) : !defaultType);
  const [rawText, setRawText] = useState(() => group?.raw ?? groupJson(draft));
  const target = targets?.find((item) => item.id === sourceId) ?? source;
  const selectableEvents = group ? [group.event] : applicableEvents(target, events);
  const json = advanced ? readJson(rawText) : undefined;
  const rawActions = isObject(json) ? ownValue(json, "hooks") : undefined;
  const jsonError = advanced && (!Array.isArray(rawActions) || !rawActions.length)
    ? (zh ? "请输入 JSON 对象，hooks 数组中至少包含一项动作。" : "Enter a JSON object with at least one action in its hooks array.") : null;
  const validActions = draft.actions.length > 0 && draft.actions.every(({ base, type, values }) => {
    if (!type) return false;
    const fields = ACTION_FIELDS.get(type);
    return fields ? fields.every((key) => values[key]?.trim()) : stringValue(base, "type") === type;
  });
  const blocked = !canWrite(target) || !selectableEvents.includes(event) || (advanced ? !!jsonError : !validActions);

  const setTarget = (id: string) => {
    const next = targets?.find((item) => item.id === id);
    if (!next) return;
    setSourceId(id);
    const options = applicableEvents(next, events);
    if (!options.includes(event)) setEvent(options[0] ?? "");
  };
  const updateAction = (id: number, update: Partial<ActionDraft>) => {
    setDraft((current) => ({ ...current, actions: current.actions.map((action) => action.id === id ? { ...action, ...update } : action) }));
  };
  const removeAction = (id: number) => {
    setDraft((current) => ({ ...current, actions: current.actions.filter((action) => action.id !== id) }));
  };
  const addAction = () => {
    setDraft((current) => {
      const id = (current.actions[current.actions.length - 1]?.id ?? -1) + 1;
      return { ...current, actions: [...current.actions, newAction(id, defaultType)] };
    });
  };
  const switchMode = (next: boolean) => {
    if (next) {
      setRawText(groupJson(draft));
      setAdvanced(true);
    } else {
      const nextDraft = readGroup(rawText);
      if (nextDraft) {
        setDraft(nextDraft);
        setAdvanced(false);
      }
    }
  };
  const submit = async () => {
    if (blocked) return;
    const text = advanced ? rawText : groupJson(draft);
    const path = ["hooks", event];
    if (await save(target.id, group
      ? { kind: "set", path: [...path, String(group.index)], json: text }
      : { kind: "append", path, json: text })) onClose();
  };
  const eventLabel = zh ? "事件" : "Event";
  const matcherLabel = zh ? "匹配条件" : "Matcher";
  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-4">
        <Field label={eventLabel}>
          <Select aria-label={eventLabel} value={event} onChange={(e) => setEvent(e.target.value)} disabled={!!group || busy}>
            {selectableEvents.map((item) => <option key={item} value={item}>{item}</option>)}
          </Select>
        </Field>
        <Field label={matcherLabel} hint={zh ? "可选；留空表示匹配全部。" : "Optional. Leave blank to match all."}>
          <Input mono value={draft.matcher} onChange={(e) => setDraft({ ...draft, matcher: e.target.value })} disabled={advanced || busy} spellCheck={false} autoComplete="off" />
        </Field>
      </div>
      {targets ? <SourcePicker sources={targets} source={target} onChange={setTarget} disabled={busy} zh={zh} /> : <SourceDetail source={source} zh={zh} />}
      {!advanced && (
        <div className="flex flex-col gap-3">
          {draft.actions.map((action, index) => (
            <ActionFields
              key={action.id}
              action={action}
              index={index}
              types={types}
              zh={zh}
              disabled={busy}
              update={(update) => updateAction(action.id, update)}
              remove={draft.actions.length > 1 ? () => removeAction(action.id) : undefined}
            />
          ))}
          <div>
            <Button size="sm" disabled={busy || !defaultType} onClick={addAction}>
              <Plus size={14} />
              {zh ? "添加动作" : "Add action"}
            </Button>
          </div>
        </div>
      )}
      <div className="flex flex-col gap-2">
        <Checkbox checked={advanced} onChange={switchMode} disabled={busy || (advanced && !readGroup(rawText))}>
          {zh ? "手动编辑分组 JSON" : "Edit group JSON"}
        </Checkbox>
        {advanced && (
          <Field label={zh ? "匹配分组（含 timeout 等选项）" : "Matcher group (including timeout and other options)"} error={jsonError}>
            <CodeEditor value={rawText} onChange={setRawText} rows={10} readOnly={busy} />
          </Field>
        )}
      </div>
      <EditorActions close={onClose} submit={() => void submit()} disabled={blocked} busy={busy} zh={zh} />
    </div>
  );
}

function actionFieldLabel(key: string, zh: boolean): string {
  switch (key) {
    case "command": return zh ? "命令" : "Command";
    case "prompt": return zh ? "提示词" : "Prompt";
    case "server": return zh ? "服务器" : "Server";
    case "tool": return zh ? "工具" : "Tool";
    default: return "URL";
  }
}

function ActionFields({ action, index, types, zh, disabled, update, remove }: {
  action: ActionDraft;
  index: number;
  types: string[];
  zh: boolean;
  disabled: boolean;
  update: (update: Partial<ActionDraft>) => void;
  remove?: () => void;
}) {
  const fields = ACTION_FIELDS.get(action.type) ?? [];
  const typeLabel = zh ? `动作 ${index + 1}：类型` : `Action ${index + 1}: type`;
  return (
    <div className="flex flex-col gap-3 rounded-[var(--radius-md)] border border-[var(--color-border)] p-3">
      <div className="flex items-end gap-2">
        <div className="min-w-0 flex-1">
          <Field label={typeLabel}>
            <Select aria-label={typeLabel} value={action.type} onChange={(e) => update({ type: e.target.value })} disabled={disabled}>
              {types.map((type) => <option key={type} value={type}>{type}</option>)}
              {action.type && !types.includes(action.type) && <option value={action.type}>{action.type}</option>}
            </Select>
          </Field>
        </div>
        {remove && <IconButton label={zh ? `移除动作 ${index + 1}` : `Remove action ${index + 1}`} disabled={disabled} onClick={remove}><Trash2 size={14} /></IconButton>}
      </div>
      {fields.length ? (
        <div className={fields.length > 1 ? "grid grid-cols-2 gap-4" : undefined}>
          {fields.map((key) => {
            const value = action.values[key] ?? "";
            const onChange = (text: string) => update({ values: { ...action.values, [key]: text } });
            return (
              <Field key={key} label={actionFieldLabel(key, zh)}>
                {key === "prompt" || key === "command" ? (
                  <Textarea className="font-mono" value={value} onChange={(e) => onChange(e.target.value)} disabled={disabled} spellCheck={false} autoComplete="off" />
                ) : (
                  <Input mono value={value} onChange={(e) => onChange(e.target.value)} disabled={disabled} spellCheck={false} autoComplete="off" />
                )}
              </Field>
            );
          })}
        </div>
      ) : (
        <div className="text-[12px] text-[var(--color-fg-subtle)]">{zh ? "请在分组 JSON 中配置此动作类型。" : "Configure this action type in the group JSON."}</div>
      )}
    </div>
  );
}
