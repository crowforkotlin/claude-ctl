import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import { authLabel, ProviderForm } from "../components/config/ProviderForm";
import { canWriteSettingsFile, SourceSummary } from "../components/config/SourcePicker";
import { PageContainer } from "../components/shell/PageContainer";
import { Badge, Banner, Button, Collapse, Dialog, EmptyState, Field, IconButton, Select, Spinner } from "../components/ui";
import { cn } from "../lib/cn";
import {
  api, describeError, scopeLabel, type ProviderAction, type ProviderProfile, type ProviderTarget,
  type ProviderTargetAction, type ProviderTargetPreview, type Snapshot, type Source,
} from "../lib/config";
import { useLocale } from "../lib/i18n";
import { preference, remember } from "../lib/prefs";
import { useRipple } from "../lib/ripple";
import { toast } from "../lib/toast";

interface PageProps {
  snapshot: Snapshot;
  zh: boolean;
  busy: boolean;
  refresh: () => void;
  perform: (generation: number, action: ProviderAction) => Promise<void>;
  onConflict: (error: unknown) => void;
}

type Operation =
  | { kind: "delete"; profile: ProviderProfile; generation: number }
  | { kind: "target"; source: Source; action: ProviderTargetAction; profile?: ProviderProfile; label: string; generation: number };

function providerError(error: unknown, zh: boolean) {
  const info = describeError(error, zh);
  if (!zh) return info.message;
  if (info.code === "providerRouting") {
    return `存在其它作用域或更高优先级的冲突路由、凭据或模型设置。请手动修改提示的文件和字段；重新加载只重读配置，不会解决该冲突。${info.message}`;
  }
  const messages: Record<string, string> = {
    providerAddress: "请输入不含凭据、查询参数、片段或 /v1 后缀的网关基础地址。使用 HTTPS；HTTP 仅接受回环 IP。",
    providerCredential: "请为此地址和认证方式输入凭据，不能包含空格或控制字符。",
    providerDrift: "记录与设置文件不一致，无法替换或撤销。请重新加载并核对设置。",
    providerBusy: "另一个应用窗口正在保存服务商配置。请重新加载后重试。",
    providerInUse: "档案仍有写入记录。请在对应项目和作用域断开，或处理不匹配的记录。",
    providerInterrupted: "设置写入未完成，且未能收尾应用记录。请重新加载并核对两个文件。",
    gatewayAuth: "网关拒绝访问模型列表。请检查凭据和认证方式。",
    gatewayTimeout: "获取模型列表超时。",
    gatewayNetwork: "无法连接网关或读取模型列表。",
    gatewayRedirect: "网关返回了重定向。请求未转发，请使用直接提供模型列表的地址。",
    gatewayUnsupportedRoute: "网关未提供模型列表接口。",
    gatewayTooLarge: "模型列表响应超过 1 MiB。",
    gatewayMalformed: "网关返回的内容不是有效的模型列表。",
  };
  return messages[info.code] ?? info.message;
}

export function Providers({ snapshot, zh, busy, refresh, perform, onConflict }: PageProps) {
  const { t } = useLocale();
  const catalogue = snapshot.providers;
  const [scope, setScope] = useState<"user" | "local">(() => preference("providerScope") === "local" ? "local" : "user");
  const [expanded, setExpanded] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [operation, setOperation] = useState<Operation>();
  const source = snapshot.sources.find((item) => item.kind === "settings" && item.scope === scope);
  const target = catalogue.targets.find((item) => item.sourceId === source?.id);
  const profiles = [...catalogue.profiles].sort((left, right) => left.name.localeCompare(right.name));
  const current = profiles.find((profile) => profile.id === target?.profileId);
  const generation = snapshot.generation;
  const editing = expanded !== null || adding;
  const canWrite = !busy && !editing && catalogue.writable && !!source && canWriteSettingsFile(source);
  const addLabel = zh ? "新增服务商" : "New provider";
  const add = <Button variant="primary" size="sm" onClick={() => setAdding(true)} disabled={busy || editing || !catalogue.writable}><Plus size={14} />{addLabel}</Button>;
  const canUpdateRecord = !busy && !editing && catalogue.writable && !!source && (source.status === "present" || source.status === "missing");
  const forget = target?.status === "drift";
  const finalize = target?.pending === true && target.status !== "drift";
  const describe = (error: unknown) => {
    if (describeError(error, false).code === "conflict") onConflict(error);
    return providerError(error, zh);
  };
  const formProps = { snapshot, zh, busy, perform, describe };

  function targetOperation(action: ProviderTargetAction, label: string, profile?: ProviderProfile) {
    if (source) setOperation({ kind: "target", source, action, profile, label, generation });
  }

  return (
    <PageContainer title={t.nav.providers} description={zh ? "保存网关和模型档案，选择要写入的 Claude Code 设置文件。" : "Keep gateway and model profiles and choose the Claude Code settings file to update."}
      actions={<><Button variant="ghost" size="sm" disabled={busy} onClick={refresh}><RotateCcw size={14} />{t.common.refresh}</Button>{profiles.length > 0 && add}</>}>
      <section className="flex flex-col gap-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] p-4" aria-label={zh ? "写入目标" : "Write destination"}>
        <div className="flex flex-wrap items-end justify-between gap-3">
          <Field label={zh ? "写入目标" : "Write destination"}>
            <Select aria-label={zh ? "写入目标" : "Write destination"} value={scope} disabled={busy} onChange={(event) => {
              const next = event.target.value === "local" ? "local" : "user";
              setScope(next);
              remember("providerScope", next);
            }}>
              <option value="user">{scopeLabel("user", zh)}</option>
              <option value="local">{scopeLabel("local", zh)}</option>
            </Select>
          </Field>
          <div className="flex flex-wrap items-center gap-2">
            {finalize && <Button variant="ghost" size="sm" disabled={!canUpdateRecord} onClick={() => targetOperation({ kind: "finalize" }, zh ? "完成应用记录" : "Finalize app record", current)}>
              {zh ? "完成应用记录" : "Finalize app record"}
            </Button>}
            {current && target?.status !== "drift" && <Button variant="tonal" size="sm" disabled={!canWrite} onClick={() => targetOperation({ kind: "disconnect" }, zh ? "断开" : "Disconnect", current)}>
              {zh ? "断开" : "Disconnect"}
            </Button>}
            {forget && <Button variant="ghost" size="sm" disabled={!canUpdateRecord} onClick={() => targetOperation({ kind: "forget" }, zh ? "清除应用记录" : "Clear app record")}>
              {zh ? "清除应用记录" : "Clear app record"}
            </Button>}
          </div>
        </div>
        <div key={`${scope}:${source?.path}:${source?.status}`} className="section-enter flex flex-col gap-2">
          {source ? <><SourceSummary source={source} zh={zh} />{source.issue && <p className="text-[12px] text-[var(--color-danger)]">{source.issue}</p>}</>
            : <p className="text-[12px] text-[var(--color-fg-subtle)]">{zh ? "无法确定此作用域的设置文件。" : "This scope has no resolved settings file."}</p>}
          <p className="text-[12px] text-[var(--color-fg-muted)]">{scope === "user" ? (zh
            ? "用户级可写入网关、默认模型、/model 列表、各模型的推理／压缩设置和可选的会话强度 max，可能影响其他项目。"
            : "User scope can set the gateway, default model, /model options, per-model effort/compaction, and the optional max session override. It can affect other projects.") : (zh
            ? "项目本地只写入网关和默认模型，不改用户级模型列表、推理／压缩设置或会话强度 max。"
            : "Project-local scope sets the gateway and default model only. It leaves user-level model options, effort/compaction, and the max session override unchanged.")}</p>
          <TargetStatus target={target} profile={current} zh={zh} />
          {source && target?.status === "idle" && profiles.some((profile) => profile.matchingFiles.includes(source.id)) &&
            <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
              ? "此文件的路由字段与档案匹配，但没有应用记录。已有路由不能自动接管或撤销。"
              : "The routing fields match a profile, but have no app record. Existing routes cannot be adopted or automatically removed."}</p>}
        </div>
      </section>
      <div className="flex flex-col gap-1 text-[12px] text-[var(--color-fg-subtle)]">
        <span>{zh ? "档案文件" : "Profile file"}</span>
        <code className="font-mono [overflow-wrap:anywhere]">{catalogue.path}</code>
      </div>
      {catalogue.issue ? <Banner tone="warn">{providerError(catalogue.issue, zh)}</Banner> : profiles.length > 0 ? (
        <div className="divide-y divide-[var(--color-border)]">
          {profiles.map((profile) => {
            const open = expanded === profile.id;
            const selected = profile.id === current?.id;
            const label = selected ? (zh ? "应用更新" : "Apply update") : current ? (zh ? "切换至此" : "Switch to this") : (zh ? "启用" : "Enable");
            return (
              <div key={profile.id}>
                <ProfileRow profile={profile} sources={snapshot.sources} open={open} zh={zh} busy={busy} onToggle={() => setExpanded(open ? null : profile.id)}
                  apply={selected && target?.status === "applied" ? undefined : {
                    label, disabled: !canWrite || target?.status === "drift", run: () => targetOperation({ kind: "apply", id: profile.id }, label, profile),
                  }}
                  selected={selected ? target : undefined}
                  onDelete={!editing && catalogue.writable && !profile.recorded ? () => setOperation({ kind: "delete", profile, generation }) : undefined} />
                <Collapse open={open}>
                  <div inert={!open} className="mx-1 mb-3 mt-2 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-4">
                    {open && <ProviderForm key={generation} {...formProps} profile={profile} onClose={() => setExpanded(null)} />}
                  </div>
                </Collapse>
              </div>
            );
          })}
        </div>
      ) : <EmptyState title={zh ? "没有服务商档案" : "No provider profiles"} desc={zh ? "添加兼容 Anthropic Messages 的网关。" : "Add an Anthropic Messages-compatible gateway."} action={add} />}
      {!catalogue.issue && !catalogue.writable && <Banner tone="warn">{zh ? "档案文件只读。" : "The profile file is read-only."}</Banner>}
      {adding && <Dialog open wide title={addLabel} onClose={() => { if (!busy) setAdding(false); }}>
        <ProviderForm key={generation} {...formProps} onClose={() => setAdding(false)} />
      </Dialog>}
      {operation && operation.generation === generation && <OperationDialog operation={operation} recordPath={catalogue.path}
        {...{ zh, busy, perform, onConflict }} onClose={() => setOperation(undefined)}
        onReload={() => { setOperation(undefined); refresh(); }} />}
    </PageContainer>
  );
}

function TargetStatus({ target, profile, zh }: { target?: ProviderTarget; profile?: ProviderProfile; zh: boolean }) {
  if (!target) return null;
  const labels = zh ? {
    idle: "此文件没有启用记录", applied: "已写入文件", profileChanged: "档案有更新，尚未应用", drift: "记录与文件不一致",
  } : {
    idle: "No active record for this file", applied: "Written to file", profileChanged: "Profile update not applied", drift: "Record does not match file",
  };
  return (
    <div className="flex flex-col gap-1.5" role="status">
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone={target.status === "applied" ? "ok" : target.status === "idle" ? "neutral" : "warn"}>{labels[target.status]}</Badge>
        {profile && <span className="min-w-0 break-all text-[12px] font-medium">{profile.name}</span>}
      </div>
      {target.status === "drift" ? <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
        ? "先核对设置文件。应用不会替换或撤销这些值；清除记录也不会改设置。"
        : "Review the settings file. The app will not replace or remove these values; clearing the record leaves settings alone."}</p>
        : target.pending && <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
          ? "上次操作的记录未收尾。显示的是当前文件内容，不会重放写入。"
          : "The last operation's record was not finalized. Status reflects the current file; no write is replayed."}</p>}
    </div>
  );
}

function ProfileRow({ profile, sources, open, zh, busy, onToggle, apply, selected, onDelete }: {
  profile: ProviderProfile;
  sources: Source[];
  open: boolean;
  zh: boolean;
  busy: boolean;
  onToggle: () => void;
  apply?: { label: string; disabled: boolean; run: () => void };
  selected?: ProviderTarget;
  onDelete?: () => void;
}) {
  const { ripple, rippleTarget } = useRipple();
  const subtitle = profile.model ?? (zh ? "未指定默认模型" : "No default model specified");
  return (
    <div className={cn("group flex min-h-[44px] flex-wrap items-center gap-x-3 rounded-[var(--radius-lg)] px-3 transition-colors duration-[var(--dur-short)] hover:bg-[var(--color-hover)]", open && "bg-[var(--color-active)]")}>
      <button type="button" aria-expanded={open} disabled={busy} onClick={onToggle} onPointerDown={ripple}
        ref={(element) => { rippleTarget.current = element; }}
        className="relative isolate flex min-w-[148px] flex-1 items-center gap-3 overflow-hidden rounded-[var(--radius-md)] py-2 text-left">
        <span className="min-w-0 flex-1">
          <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="min-w-0 truncate text-[13px] font-medium" title={profile.name}>{profile.name}</span>
            <Badge>{authLabel(profile.auth)}</Badge>
          </span>
          <span className="mt-0.5 flex gap-2 text-[12px] text-[var(--color-fg-subtle)]">
            <span className="shrink-0">{zh ? `${profile.models.length} 个模型` : `${profile.models.length} models`}</span>
            <span className="truncate font-mono" title={subtitle}>{subtitle}</span>
          </span>
        </span>
        <ChevronDown size={15} className={cn("shrink-0 text-[var(--color-fg-subtle)] transition-transform motion-reduce:transition-none", open && "rotate-180")} />
      </button>
      <div className="flex min-w-0 flex-wrap items-center gap-2 py-2">
        {selected && <Badge tone={selected.status === "applied" ? "ok" : "warn"}>{selected.status === "applied" ? (zh ? "已写入" : "Written") : (zh ? "待应用" : "Pending update")}</Badge>}
        {profile.matchingFiles.filter((id) => id !== selected?.sourceId).map((id) => {
          const source = sources.find((item) => item.id === id);
          return source && <span key={id} title={source.path}><Badge>{zh ? "路由字段匹配" : "Route fields match"} · {scopeLabel(source.scope, zh)}</Badge></span>;
        })}
        {apply && <Button size="sm" variant="tonal" disabled={apply.disabled} onClick={apply.run} aria-label={`${apply.label} ${profile.name}`}>{apply.label}</Button>}
        <div className="flex shrink-0 items-center gap-0.5 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100">
          <IconButton label={`${zh ? "编辑" : "Edit"} ${profile.name}`} aria-expanded={open} disabled={busy} onClick={onToggle}><Pencil size={14} /></IconButton>
          {onDelete && <IconButton label={`${zh ? "删除档案" : "Delete profile"} ${profile.name}`} disabled={busy} onClick={onDelete}><Trash2 size={14} /></IconButton>}
        </div>
      </div>
      {open && profile.recorded && <p className="w-full pb-2 text-[11px] text-[var(--color-fg-subtle)]">{zh
        ? "此档案有写入记录。删除前须在相应的项目和作用域断开或处理冲突。"
        : "This profile has write records. Disconnect it or resolve drift in the corresponding project and scope before deleting."}</p>}
    </div>
  );
}

function OperationDialog({ operation, recordPath, zh, busy, perform, onConflict, onClose, onReload }: Pick<PageProps, "zh" | "busy" | "perform" | "onConflict"> & {
  operation: Operation;
  recordPath: string;
  onClose: () => void;
  onReload: () => void;
}) {
  const [preview, setPreview] = useState<ProviderTargetPreview>();
  const [error, setError] = useState<ReturnType<typeof describeError>>();
  const [address, setAddress] = useState<string>();
  const [replace, setReplace] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [reading, setReading] = useState(false);
  const [saving, setSaving] = useState(false);
  const live = useRef(false);
  const writing = useRef(false);
  const generation = operation.generation;
  const target = operation.kind === "target" ? operation : undefined;
  const applying = target?.action.kind === "apply";
  const applyingProfile = applying ? target?.profile : undefined;
  const disconnect = target?.action.kind === "disconnect";
  const finalize = target?.action.kind === "finalize";
  const remove = operation.kind === "delete";
  const label = target?.label ?? (zh ? "删除档案" : "Delete profile");
  const canCommit = !busy && !saving && !reading && !error && (remove || !!preview);
  const needsReload = error && ["conflict", "providerInterrupted", "providerBusy", "providerRouting"].includes(error.code);
  const canReplace = applying && error?.code === "providerExisting";
  const action = useMemo<ProviderTargetAction | undefined>(() => {
    if (!target) return undefined;
    if (applying && replace && target.action.kind === "apply") return { ...target.action, replaceExisting: true };
    return target.action;
  }, [target, applying, replace]);

  useEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);
  useEffect(() => {
    if (!target || !action) return;
    let current = true;
    setPreview(undefined);
    setError(undefined);
    void api.previewProviderTarget(generation, target.source.id, action).then((plan) => {
      if (!current) return;
      const recordChanged = plan.recordPath !== recordPath;
      if (recordChanged || (plan.settingsPath !== null && plan.settingsPath !== target.source.path)) {
        const conflict = { code: "conflict", conflictReason: recordChanged ? "snapshot" : "project",
          path: recordChanged ? recordPath : target.source.path,
          message: "The file path in the preview does not match the selected destination." };
        setError(describeError(conflict, zh));
        onConflict(conflict);
        return;
      }
      setPreview(plan);
    }, (e: unknown) => {
      if (!current) return;
      const info = describeError(e, zh);
      if (info.code === "conflict") onConflict(e);
      setError({ ...info, message: providerError(e, zh) });
    });
    return () => { current = false; };
  }, [generation, target, action, attempt, recordPath, zh, onConflict]);

  async function toggleAddress(id: string) {
    if (address) { setAddress(undefined); return; }
    setReading(true);
    try {
      const info = await api.providerAddress(generation, { id, baseUrl: null });
      if (live.current) setAddress(info.baseUrl);
    } catch (e) {
      if (!live.current) return;
      const info = describeError(e, zh);
      setError({ ...info, message: providerError(e, zh) });
      if (info.code === "conflict") onConflict(e);
    } finally { if (live.current) setReading(false); }
  }

  async function commit() {
    if (!canCommit || writing.current) return;
    writing.current = true;
    setSaving(true);
    setError(undefined);
    try {
      if (operation.kind === "delete") {
        await perform(generation, { kind: "change", change: { kind: "delete", id: operation.profile.id } });
      } else if (action) {
        await perform(generation, { kind: "target", sourceId: operation.source.id, action });
      } else {
        return;
      }
      toast.success(remove ? (zh ? "档案已删除" : "Profile deleted")
        : disconnect ? (zh ? "已撤销应用写入" : "App's settings removed")
        : applying ? (preview?.settingsPath ? (zh ? "设置文件已写入" : "Settings file updated") : (zh ? "应用记录已更新" : "App record updated"))
        : finalize ? (zh ? "应用记录已完成" : "App record finalized")
        : (zh ? "应用记录已清除" : "App record cleared"));
      onClose();
    } catch (e) {
      const info = describeError(e, zh);
      setError({ ...info, message: providerError(e, zh) });
      if (info.code === "conflict") onConflict(e);
    } finally { writing.current = false; setSaving(false); }
  }

  return (
    <Dialog open title={zh ? `确认${label}` : `Confirm: ${label}`} onClose={() => { if (!writing.current) onClose(); }}
      footer={<><Button variant="ghost" disabled={saving} onClick={onClose}>{zh ? "取消" : "Cancel"}</Button>
        {needsReload ? <Button variant="primary" disabled={busy || saving} onClick={onReload}>{zh ? "重新加载" : "Reload"}</Button>
          : <Button variant={applying || finalize ? "primary" : "danger"} disabled={!canCommit} onClick={() => void commit()}>{saving && <Spinner />}{label}</Button>}</>}>
      <div className="flex flex-col gap-3 pb-2">
        {operation.profile && <p className="font-medium [overflow-wrap:anywhere]">{operation.profile.name}</p>}
        {target && <SourceSummary source={target.source} zh={zh} />}
        {applyingProfile && <div className="flex flex-col gap-1">
          <Button size="sm" variant="ghost" className="self-start" disabled={busy || reading || saving || !!error} onClick={() => void toggleAddress(applyingProfile.id)}>
            {address ? (zh ? "隐藏网关地址" : "Hide gateway URL") : (zh ? "查看网关地址" : "Show gateway URL")}
          </Button>
          {address && <code className="font-mono text-[12px] [overflow-wrap:anywhere]">{address}</code>}
        </div>}
        {error && <div role="alert"><Banner tone="warn">
          {error.message}{error.path && <code className="mt-1 block font-mono [overflow-wrap:anywhere]">{error.path}</code>}
        </Banner></div>}
        {canReplace && <div className="flex flex-col gap-2">
          <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
            ? "这些字段未被本应用管理，默认不覆盖。可以显式选择覆盖并接管；之后断开时它们会被移除。"
            : "These fields are not managed by this app and were not overwritten. You can explicitly replace and adopt them; disconnect will later remove them."}</p>
          <Button size="sm" variant="tonal" className="self-start" disabled={busy || saving || reading} onClick={() => {
            setReplace(true);
            // Recheck even if replacement was already chosen and a later commit failed.
            setAttempt((count) => count + 1);
          }}>
            {zh ? "覆盖并接管已有字段" : "Replace existing fields"}
          </Button>
        </div>}
        {target && !preview && !error && <p role="status" className="flex items-center gap-2 text-[12px] text-[var(--color-fg-subtle)]">
          <Spinner />{zh ? "正在读取将修改的字段…" : "Checking the fields to change…"}
        </p>}
        {preview && <>
          {preview.fields.length > 0 && <ul className="list-disc space-y-1 pl-5 text-[12px] [overflow-wrap:anywhere]">
            {preview.fields.map((field) => <li key={JSON.stringify(field.path)}>
              {field.remove ? (zh ? "移除 " : "Remove ") : field.replace ? (zh ? "覆盖／接管 " : "Replace or adopt ") : (zh ? "写入 " : "Write ")}<code>{field.path.join(" › ")}</code>
              {!field.remove && field.path[0] === "model" && applyingProfile?.model && <> → <code>{applyingProfile.model}</code></>}
              {!field.remove && field.path[0] === "env" && field.path[1] === "CLAUDE_CODE_EFFORT_LEVEL" && <> → <code>max</code></>}
            </li>)}
          </ul>}
          {preview.fields.some((field) => field.replace) && <Banner tone="warn">{zh
            ? "标记为覆盖／接管的字段在文件中原有值，将由本档案的值替换；另一种认证变量会被移除。替换用户级网关地址和凭据后，使用该用户设置的项目都会改走此网关；断开只移除本应用登记且仍匹配的值，被替换的旧值不会恢复。"
            : "Fields marked replace or adopt already have values in the file. They are replaced by this profile, and a credential for the other authentication method is removed. Replacing the user-level gateway URL and credential switches every project using that user file to this gateway; disconnect removes only matching values recorded by this app, and the previous values are not restored."}</Banner>}
          {!preview.settingsPath && <p>{zh ? "只更新应用记录，不改设置文件。" : "Only the app record changes. The settings file is unchanged."}</p>}
          {applying && preview.settingsPath && <Banner tone="warn">{zh
            ? "凭据以明文写入所选设置文件，Unix 文件权限设为 0600。不要提交含凭据的文件。只检查当前项目可读的磁盘设置，无法确认何时被 CLI 采用。"
            : "The credential is written in plaintext to the selected settings file (mode 0600 on Unix). Do not commit files with credentials. This checks only readable settings for the selected project; when the CLI uses them is unknown."}</Banner>}
          {applyingProfile?.forceMaxEffort && (target?.source.scope === "user" ? <Banner tone="warn">{zh
            ? "会话强度 max 覆盖保存的模型默认强度，可能影响其他项目；仍受模型支持和 maxEffortLevel 限制。未接管的同值保留；若本次覆盖并接管，断开时会移除。"
            : "The max session override takes precedence over saved model defaults, potentially in other projects. Model support and maxEffortLevel still apply. An untaken equal value is preserved; a value adopted by this takeover is removed on disconnect."}</Banner>
            : <p className="text-[12px] text-[var(--color-fg-muted)]">{zh ? "所选项目本地目标不写入档案的会话强度 max。" : "The project-local target does not write this profile's max session override."}</p>)}
          {applying && target?.source.scope === "local" && <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
            ? "不改 /model 列表和各模型的推理／压缩设置。应用不会修改 Git 忽略规则；Claude Code 还会根据项目是否受信任决定何时采用这些值。"
            : "Model options and per-model effort/compaction are unchanged. Git ignore rules are not changed. Claude Code may defer local values until you trust the project."}</p>}
          {disconnect && <p>{zh
            ? "只移除应用登记且仍匹配的字段。不删除设置文件或服务商档案，不退出登录；运行中会话的状态未知。"
            : "Only remove unchanged fields recorded by the app. Settings files, profiles, and sign-in are left alone; running session state is unknown."}</p>}
        </>}
        {(remove || preview) && <div className="flex flex-col gap-1 text-[12px] text-[var(--color-fg-muted)]">
          <span>{zh ? "档案／记录文件" : "Profile / record file"}</span>
          <code className="font-mono [overflow-wrap:anywhere]">{preview?.recordPath ?? recordPath}</code>
          {operation.kind === "delete" && <><code className="font-mono">providers › {operation.profile.id}</code>
            <p>{zh ? "只删除档案；没有应用记录的旧设置不会移除。" : "Only the profile is removed. Settings without app records remain unchanged."}</p></>}
        </div>}
      </div>
    </Dialog>
  );
}
