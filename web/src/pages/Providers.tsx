import { useRef, useState } from "react";
import { ChevronDown, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import { canWriteSettingsFile, SourceSummary } from "../components/config/SourcePicker";
import { PageContainer } from "../components/shell/PageContainer";
import { Badge, Banner, Button, Collapse, Dialog, EmptyState, Field, IconButton, Input, SearchInput, Select, Spinner } from "../components/ui";
import { cn } from "../lib/cn";
import { api, describeError, scopeLabel, type ModelList, type ProviderAction, type ProviderAuth, type ProviderProfile, type Snapshot } from "../lib/config";
import { useLocale } from "../lib/i18n";
import { useRipple } from "../lib/ripple";
import { toast } from "../lib/toast";

interface PageProps {
  snapshot: Snapshot;
  zh: boolean;
  refresh: () => void;
  perform: (generation: number, action: ProviderAction) => Promise<void>;
  onConflict: (error: unknown) => void;
}

function authLabel(auth: ProviderAuth) {
  return auth === "bearer" ? "Bearer Token" : "API Key";
}

function authVariable(auth: ProviderAuth) {
  return auth === "bearer" ? "ANTHROPIC_AUTH_TOKEN" : "ANTHROPIC_API_KEY";
}

function providerError(error: unknown, zh: boolean, onConflict: PageProps["onConflict"]) {
  const info = describeError(error, zh);
  if (info.code === "conflict") onConflict(error);
  if (!zh) return info.message;
  const messages: Record<string, string> = {
    providerAddress: "请输入不含凭据、查询参数、片段或 /v1 后缀的网关基础地址。使用 HTTPS；HTTP 仅接受回环 IP。",
    providerCredential: "请为此地址和认证方式输入凭据，不能包含空格或控制字符。",
    gatewayAuth: "网关拒绝访问模型列表。请检查凭据和认证方式。",
    gatewayTimeout: "获取模型列表超时。",
    gatewayNetwork: "无法连接网关或读取模型列表。",
    gatewayRedirect: "网关返回了重定向。请求未转发，请使用直接提供模型列表的地址。",
    gatewayUnsupportedRoute: "网关未提供模型列表接口。仍可手填模型 ID。",
    gatewayTooLarge: "模型列表响应超过 1 MiB。",
    gatewayMalformed: "网关返回的内容不是有效的模型列表。",
  };
  return messages[info.code] ?? info.message;
}

export function Providers({ snapshot, zh, refresh, perform, onConflict }: PageProps) {
  const { t } = useLocale();
  const catalogue = snapshot.providers;
  const [expanded, setExpanded] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [operation, setOperation] = useState<{ kind: "apply" | "delete"; profile: ProviderProfile; generation: number }>();
  const profiles = [...catalogue.profiles].sort((left, right) => left.name.localeCompare(right.name));
  const addLabel = zh ? "新增服务商" : "New provider";
  const add = <Button variant="primary" size="sm" onClick={() => setAdding(true)} disabled={!catalogue.writable}><Plus size={14} />{addLabel}</Button>;
  const formProps = { snapshot, zh, perform, onConflict };

  return (
    <PageContainer title={t.nav.providers} description={zh ? "保存多个 Claude Code 网关。保存档案、探测模型和应用配置互不触发。" : "Keep multiple Claude Code gateways. Saving, listing models, and applying a profile are separate actions."}
      actions={<><Button variant="ghost" size="sm" onClick={refresh}><RotateCcw size={14} />{t.common.refresh}</Button>{profiles.length > 0 && add}</>}>
      <div className="flex flex-col gap-1 text-[12px] text-[var(--color-fg-subtle)]">
        <span>{zh ? "档案文件" : "Profile file"}</span>
        <code className="font-mono [overflow-wrap:anywhere]">{catalogue.path}</code>
      </div>
      {catalogue.issue ? <Banner tone="warn">{providerError(catalogue.issue, zh, () => {})}</Banner> : profiles.length > 0 ? (
        <div className="divide-y divide-[var(--color-border)]">
          {profiles.map((profile) => {
            const open = expanded === profile.id;
            return (
              <div key={profile.id}>
                <ProfileRow profile={profile} snapshot={snapshot} open={open} zh={zh} onToggle={() => setExpanded(open ? null : profile.id)}
                  onApply={() => setOperation({ kind: "apply", profile, generation: snapshot.generation })}
                  onDelete={catalogue.writable ? () => setOperation({ kind: "delete", profile, generation: snapshot.generation }) : undefined} />
                <Collapse open={open}>
                  <div inert={!open} className="mx-1 mb-3 mt-2 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-4">
                    <ProviderForm key={snapshot.generation} {...formProps} profile={profile} onClose={() => setExpanded(null)} />
                  </div>
                </Collapse>
              </div>
            );
          })}
        </div>
      ) : <EmptyState title={zh ? "没有服务商档案" : "No provider profiles"} desc={zh ? "添加兼容 Anthropic Messages 的网关。" : "Add an Anthropic Messages-compatible gateway."} action={add} />}
      {!catalogue.issue && !catalogue.writable && <Banner tone="warn">{zh ? "档案文件只读。" : "The profile file is read-only."}</Banner>}
      {adding && <Dialog open wide title={addLabel} onClose={() => setAdding(false)}>
        <ProviderForm key={snapshot.generation} {...formProps} onClose={() => setAdding(false)} />
      </Dialog>}
      {operation && <ProfileOperation key={`${operation.kind}:${operation.profile.id}`} {...formProps} {...operation} onClose={() => setOperation(undefined)} />}
    </PageContainer>
  );
}

function ProfileRow({ profile, snapshot, open, zh, onToggle, onApply, onDelete }: {
  profile: ProviderProfile; snapshot: Snapshot; open: boolean; zh: boolean;
  onToggle: () => void; onApply: () => void; onDelete?: () => void;
}) {
  const { ripple, rippleTarget } = useRipple();
  return (
    <div className={cn("group flex min-h-[44px] flex-wrap items-center gap-x-3 rounded-[var(--radius-lg)] px-3 hover:bg-[var(--color-hover)]", open && "bg-[var(--color-active)]")}>
      <button type="button" aria-expanded={open} onClick={onToggle} onPointerDown={ripple}
        ref={(element) => { rippleTarget.current = element; }}
        className="relative isolate flex min-w-[148px] flex-1 items-center gap-3 overflow-hidden rounded-[var(--radius-md)] py-2 text-left">
        <span className="min-w-0 flex-1">
          <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="min-w-0 truncate text-[13px] font-medium" title={profile.name}>{profile.name}</span>
            <Badge>{authLabel(profile.auth)}</Badge>
          </span>
          <span className="block truncate font-mono text-[12px] text-[var(--color-fg-subtle)]">{profile.model ?? (zh ? "未指定默认模型" : "No default model specified")}</span>
        </span>
        <ChevronDown size={15} className={cn("shrink-0 text-[var(--color-fg-subtle)]", open && "rotate-180")} />
      </button>
      <div className="flex min-w-0 flex-wrap items-center gap-2 py-2">
        {profile.matchingFiles.map((id) => {
          const source = snapshot.sources.find((candidate) => candidate.id === id);
          return source && <span key={id} title={source.path}><Badge tone="ok">{zh ? "文件匹配" : "File matches"} · {scopeLabel(source.scope, zh)}</Badge></span>;
        })}
        <Button size="sm" variant="tonal" onClick={onApply} aria-label={`${zh ? "应用" : "Apply"} ${profile.name}`}>{zh ? "应用" : "Apply"}</Button>
        <div className="flex shrink-0 items-center gap-0.5 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100">
          <IconButton label={`${zh ? "编辑" : "Edit"} ${profile.name}`} aria-expanded={open} onClick={onToggle}><Pencil size={14} /></IconButton>
          {onDelete && <IconButton label={`${zh ? "删除档案" : "Delete profile"} ${profile.name}`} onClick={onDelete}><Trash2 size={14} /></IconButton>}
        </div>
      </div>
    </div>
  );
}

type FormProps = Omit<PageProps, "refresh"> & { onClose: () => void };
interface DiscoveryRequest {
  id: string | null;
  baseUrl: string | null;
  auth: ProviderAuth;
  credential: string | null;
  confirmedEndpoint: string;
}

function ProviderForm({ profile, snapshot, zh, perform, onConflict, onClose }: FormProps & { profile?: ProviderProfile }) {
  const id = profile?.id ?? null;
  const [name, setName] = useState(profile?.name ?? "");
  const [baseUrl, setBaseUrl] = useState<string | null>(profile ? null : "");
  const [auth, setAuth] = useState<ProviderAuth>(profile?.auth ?? "bearer");
  const [credential, setCredential] = useState("");
  const [model, setModel] = useState(profile?.model ?? "");
  const [showAddress, setShowAddress] = useState(false);
  const [saving, setSaving] = useState(false);
  const [preparing, setPreparing] = useState(false);
  const [saveOpen, setSaveOpen] = useState(false);
  const [request, setRequest] = useState<DiscoveryRequest>();
  const [probing, setProbing] = useState(false);
  const [results, setResults] = useState<ModelList>();
  const [error, setError] = useState<string>();
  const [probeError, setProbeError] = useState<string>();
  const inFlight = useRef(false);
  const busy = saving || preparing || probing;
  const hasCredential = !!credential || profile?.auth === auth;
  const addressKnown = baseUrl === null ? !!profile : !!baseUrl.trim();
  const fail = (e: unknown) => setError(providerError(e, zh, onConflict));

  function begin() {
    if (inFlight.current) return false;
    inFlight.current = true;
    return true;
  }

  function closeProbe() {
    if (inFlight.current) return;
    setRequest(undefined);
    setResults(undefined);
    setProbeError(undefined);
  }

  async function readAddress() {
    if (showAddress) { setShowAddress(false); return; }
    if (baseUrl !== null) { setShowAddress(true); return; }
    if (!begin()) return;
    setPreparing(true);
    setError(undefined);
    try {
      const info = await api.providerAddress(snapshot.generation, { id, baseUrl });
      setBaseUrl(info.baseUrl);
      setShowAddress(true);
    } catch (e) { fail(e); }
    finally { inFlight.current = false; setPreparing(false); }
  }

  async function prepareProbe() {
    if (!begin()) return;
    setError(undefined);
    setPreparing(true);
    try {
      const info = await api.providerAddress(snapshot.generation, { id, baseUrl });
      if (credential && info.baseUrl.includes(credential)) {
        setError(zh ? "请只在凭据输入框中填写凭据。" : "Enter the credential only in its credential field.");
        return;
      }
      setRequest({ id, baseUrl, auth, credential: credential || null, confirmedEndpoint: info.endpoint });
    } catch (e) { fail(e); }
    finally { inFlight.current = false; setPreparing(false); }
  }

  async function probe() {
    if (!request || !begin()) return;
    setProbing(true);
    setProbeError(undefined);
    try { setResults(await api.discoverModels(snapshot.generation, request)); }
    catch (e) { setProbeError(providerError(e, zh, onConflict)); }
    finally { inFlight.current = false; setProbing(false); }
  }

  async function save() {
    if (!begin()) return;
    setSaving(true);
    setError(undefined);
    try {
      await perform(snapshot.generation, { kind: "change", change: { kind: "save", id, draft: { name, baseUrl, auth, credential: credential || null, model: model.trim() || null } } });
      setCredential("");
      toast.success(zh ? "档案已保存" : "Profile saved");
      onClose();
    } catch (e) { fail(e); }
    finally { inFlight.current = false; setSaving(false); setSaveOpen(false); }
  }

  const addressLabel = zh ? "网关基础地址" : "Gateway base URL";
  const probeLabel = zh ? "探测模型" : "Discover models";
  const saveLabel = zh ? "保存档案" : "Save profile";
  const credentialHint = profile
    ? zh ? "留空保留已存凭据；更改地址或认证方式时，必须输入新凭据。" : "Leave blank to keep the saved credential. Enter a new one when changing the address or authentication method."
    : zh ? "仅使用这里输入的网关凭据。不从 Claude Code 登录或凭据命令取值。" : "Use the gateway credential entered here. Claude Code sign-in and credential commands are not used.";

  return (
    <div className="flex flex-col gap-4 pb-2" aria-busy={busy}>
      {error && <div role="alert"><Banner tone="warn">{error}</Banner></div>}
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Field label={zh ? "档案名称" : "Profile name"}><Input value={name} maxLength={100} disabled={busy} autoComplete="off" onChange={(e) => setName(e.target.value)} /></Field>
        <Field label={zh ? "认证方式" : "Authentication"}>
          <Select aria-label={zh ? "认证方式" : "Authentication"} value={auth} disabled={busy} onChange={(e) => setAuth(e.target.value === "apiKey" ? "apiKey" : "bearer")}>
            <option value="bearer">Bearer Token · Authorization</option>
            <option value="apiKey">API Key · x-api-key</option>
          </Select>
        </Field>
        <div className="flex items-start gap-2">
          <div className="min-w-0 flex-1"><Field label={addressLabel} hint={zh ? "填写 /v1 之前的地址，可保留网关路径。" : "Enter the base before /v1, including any gateway path prefix."}>
            <Input mono type={showAddress ? "text" : "password"} value={baseUrl ?? ""} disabled={busy} maxLength={2048} autoComplete="off" spellCheck={false}
              placeholder={baseUrl === null ? (zh ? "已保存 · 地址已隐藏" : "Saved · address hidden") : "https://gateway.example.invalid"}
              onChange={(e) => setBaseUrl(e.target.value)} />
          </Field></div>
          <Button size="sm" variant="ghost" className="mt-6 shrink-0" disabled={busy} onClick={() => void readAddress()}>
            {showAddress ? (zh ? "隐藏地址" : "Hide URL") : (zh ? "显示地址" : "Show URL")}
          </Button>
        </div>
        <Field label={authLabel(auth)} hint={credentialHint}>
          <Input mono type="password" value={credential} autoComplete="new-password" spellCheck={false} disabled={busy} maxLength={8192}
            placeholder={profile?.auth === auth ? "••••••" : undefined} onChange={(e) => setCredential(e.target.value)} />
        </Field>
      </div>
      <Field label={zh ? "默认模型 ID（可选）" : "Default model ID (optional)"} hint={zh ? "可手填。只有应用档案时才会写入 Claude Code 的 model；留空不改。" : "Enter it manually if needed. Applying the profile writes model only when this field is filled."}>
        <Input mono autoComplete="off" spellCheck={false} disabled={busy} maxLength={256} value={model} onChange={(e) => setModel(e.target.value)} />
      </Field>
      <div className="flex flex-wrap justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={onClose} disabled={busy}>{zh ? "取消" : "Cancel"}</Button>
        <Button size="sm" variant="tonal" disabled={busy || !hasCredential || !addressKnown} onClick={() => void prepareProbe()}>{probeLabel}</Button>
        <Button size="sm" variant="primary" disabled={busy || !name.trim() || !hasCredential || !addressKnown || !snapshot.providers.writable} onClick={() => setSaveOpen(true)}>{saveLabel}</Button>
      </div>
      {saveOpen && <Dialog open title={zh ? "确认保存档案" : "Confirm profile save"} onClose={() => { if (!saving) setSaveOpen(false); }}
        footer={<><Button variant="ghost" disabled={saving} onClick={() => setSaveOpen(false)}>{zh ? "取消" : "Cancel"}</Button><Button variant="primary" disabled={saving} onClick={() => void save()}>{saveLabel}</Button></>}>
        <div className="flex flex-col gap-3">
          <p className="[overflow-wrap:anywhere]">{name.trim()}</p>
          <code className="font-mono [overflow-wrap:anywhere]">{snapshot.providers.path}</code>
          <code className="font-mono text-[12px] text-[var(--color-fg-subtle)]">providers › {id ?? (zh ? "新条目" : "New entry")}</code>
          <Banner tone="warn">{zh ? "凭据会以明文保存在档案文件中。此操作不会修改 Claude Code 设置。" : "The profile file stores the credential in plaintext. This does not change Claude Code settings."}</Banner>
        </div>
      </Dialog>}
      {request && !results && <Dialog open title={zh ? "确认模型探测" : "Confirm model discovery"} onClose={closeProbe}
        footer={<><Button variant="ghost" disabled={probing} onClick={closeProbe}>{zh ? "取消" : "Cancel"}</Button>
          <Button variant="primary" disabled={probing} onClick={() => void probe()}>{probing && <Spinner />}{probeError ? (zh ? "重试探测" : "Retry discovery") : probeLabel}</Button></>}>
        <div className="flex flex-col gap-3">
          <p>{zh ? `仅向下列地址发送一次模型列表请求，使用 ${authLabel(request.auth)} 认证。不会发送提示词，也不会保存配置。` : `Send one model-list request to the address below with ${authLabel(request.auth)} authentication. No prompts are sent and no settings are changed.`}</p>
          <code className="font-mono [overflow-wrap:anywhere]">GET {request.confirmedEndpoint}</code>
          {probing && <p role="status">{zh ? "正在请求模型列表…" : "Requesting the model list…"}</p>}
          {probeError && <div role="alert"><Banner tone="warn">{probeError}</Banner></div>}
        </div>
      </Dialog>}
      {request && results && <ModelPicker result={results} selected={model} zh={zh} onClose={closeProbe}
        onPick={(chosen) => { setModel(chosen); closeProbe(); }} />}
    </div>
  );
}

function ModelPicker({ result, selected, zh, onPick, onClose }: {
  result: ModelList; selected: string; zh: boolean; onPick: (id: string) => void; onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const key = query.trim().toLowerCase();
  const models = result.models.filter((model) => model.id.toLowerCase().includes(key) || model.displayName?.toLowerCase().includes(key));
  return (
    <Dialog open wide title={zh ? "网关返回的模型" : "Models returned by the gateway"} onClose={onClose}
      footer={<Button variant="ghost" onClick={onClose}>{zh ? "关闭" : "Close"}</Button>}>
      <div className="flex flex-col gap-3">
        <p className="text-[12px] text-[var(--color-fg-subtle)]">{zh ? "选中只填写档案草稿。返回的 ID 不代表 Claude Code 会话可用。" : "Choosing a model only fills the draft. A returned ID does not confirm availability in Claude Code."}</p>
        {result.partial && <Banner>{zh ? "只显示本次返回的部分结果，不自动获取下一页。" : "This is a partial list. No further pages were requested."}</Banner>}
        {result.models.length > 0 && <SearchInput value={query} onChange={setQuery} placeholder={zh ? "搜索模型 ID 或名称" : "Search model ID or name"} />}
        {models.length === 0 ? <EmptyState title={query.trim() ? (zh ? "没有匹配的模型" : "No matching models") : (zh ? "未返回可用的模型 ID" : "No usable model IDs returned")}
          desc={query.trim() ? undefined : (zh ? "关闭此窗口后可手填模型 ID。" : "Close this dialog to enter an ID manually.")}
          action={query.trim() ? <Button size="sm" onClick={() => setQuery("")}>{zh ? "清除搜索" : "Clear search"}</Button> : undefined} /> : (
          <ul className="divide-y divide-[var(--color-border)]">
            {models.map((model) => <li key={model.id}>
              <button type="button" className="flex w-full items-center gap-3 px-2 py-2 text-left hover:bg-[var(--color-hover)]" onClick={() => onPick(model.id)}>
                <span className="min-w-0 flex-1">
                  {model.displayName && model.displayName !== model.id && <span className="block truncate" title={model.displayName}>{model.displayName}</span>}
                  <span className="block truncate font-mono text-[12px] text-[var(--color-fg-muted)]" title={model.id}>{model.id}</span>
                </span>
                {selected === model.id && <Badge tone="accent">{zh ? "草稿所选" : "In draft"}</Badge>}
              </button>
            </li>)}
          </ul>
        )}
      </div>
    </Dialog>
  );
}

function ProfileOperation({ snapshot, generation, zh, profile, kind, perform, onConflict, onClose }: FormProps & {
  generation: number; kind: "apply" | "delete"; profile: ProviderProfile;
}) {
  const targets = snapshot.sources.filter((source) => source.kind === "settings" && (source.scope === "user" || source.scope === "local"));
  const [sourceId, setSourceId] = useState("");
  const source = targets.find((item) => item.id === sourceId);
  const remove = kind === "delete";
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [address, setAddress] = useState<string>();
  const canCommit = !busy && (remove ? snapshot.providers.writable : !!address && !!source && canWriteSettingsFile(source));

  async function showAddress() {
    if (address) { setAddress(undefined); return; }
    setBusy(true);
    setError(undefined);
    try { setAddress((await api.providerAddress(generation, { id: profile.id, baseUrl: null })).baseUrl); }
    catch (e) { setError(providerError(e, zh, onConflict)); }
    finally { setBusy(false); }
  }

  async function commit() {
    if (!canCommit) return;
    setBusy(true);
    setError(undefined);
    try {
      const action: ProviderAction = remove
        ? { kind: "change", change: { kind: "delete", id: profile.id } }
        : { kind: "apply", sourceId, id: profile.id };
      await perform(generation, action);
      toast.success(remove ? (zh ? "档案已删除" : "Profile deleted") : (zh ? "已写入设置文件" : "Settings file updated"));
      onClose();
    } catch (e) { setError(providerError(e, zh, onConflict)); }
    finally { setBusy(false); }
  }

  return (
    <Dialog open title={remove ? (zh ? "确认删除档案" : "Confirm profile deletion") : (zh ? "应用服务商" : "Apply provider")} onClose={() => { if (!busy) onClose(); }}
      footer={<><Button variant="ghost" disabled={busy} onClick={onClose}>{zh ? "取消" : "Cancel"}</Button>
        <Button variant={remove ? "danger" : "primary"} disabled={!canCommit} onClick={() => void commit()}>
          {remove ? (zh ? "删除档案" : "Delete profile") : (zh ? "确认应用" : "Confirm apply")}
        </Button></>}>
      <div className="flex flex-col gap-3 pb-2">
        <p className="font-medium [overflow-wrap:anywhere]">{profile.name}</p>
        {error && <div role="alert"><Banner tone="warn">{error}</Banner></div>}
        {remove ? <>
          <code className="font-mono [overflow-wrap:anywhere]">{snapshot.providers.path}</code>
          <code className="font-mono text-[12px] text-[var(--color-fg-subtle)]">providers › {profile.id}</code>
          <p>{zh ? "只删除档案。已写入 Claude Code 的地址、凭据和模型不会移除。" : "Only the saved profile is removed. Any address, credential, and model already written to Claude Code remain."}</p>
        </> : <>
          <div className="flex flex-col gap-1">
            <Button size="sm" variant="ghost" className="self-start" disabled={busy} onClick={() => void showAddress()}>
              {address ? (zh ? "隐藏网关地址" : "Hide gateway URL") : (zh ? "显示网关地址" : "Show gateway URL")}
            </Button>
            {address ? <code className="font-mono [overflow-wrap:anywhere]">{address}</code> : (
              <p className="text-[12px] text-[var(--color-fg-subtle)]">{zh ? "确认前须核对网关地址。" : "Review the gateway URL before applying."}</p>
            )}
          </div>
          <Field label={zh ? "要写入的作用域" : "Scope to write"}>
            <Select aria-label={zh ? "要写入的作用域" : "Scope to write"} value={sourceId} disabled={busy} onChange={(e) => setSourceId(e.target.value)}>
              <option value="" disabled>{zh ? "选择要写入的文件" : "Choose a settings file"}</option>
              {targets.map((target) => <option key={target.id} value={target.id}>{scopeLabel(target.scope, zh)}</option>)}
            </Select>
          </Field>
          {source && <SourceSummary source={source} zh={zh} />}
          {source?.issue && <p className="text-[12px] text-[var(--color-danger)]">{source.issue}</p>}
          {source?.scope === "user" && <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
            ? "用户级设置可能影响其他项目；此处只检查当前项目的磁盘配置。"
            : "User settings can affect other projects. Only the selected project’s files are checked here."}</p>}
          {source?.scope === "local" && <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
            ? "请确认此文件未纳入 Git。应用不会更改忽略规则；Claude Code 还会根据项目是否受信任决定何时采用这些值。"
            : "Ensure this file is not tracked in Git. The app does not change ignore rules. Claude Code can defer project-local values until you trust the project."}</p>}
          <ul className="list-disc pl-5 text-[12px] [overflow-wrap:anywhere]">
            <li><code>env.ANTHROPIC_BASE_URL</code></li>
            <li><code>env.{authVariable(profile.auth)}</code></li>
            <li>{zh ? "移除此文件中另一种认证（若存在）：" : "Remove the other credential in this file, if present: "}<code>env.{authVariable(profile.auth === "bearer" ? "apiKey" : "bearer")}</code></li>
            {profile.model ? <li><code>model</code> → <code>{profile.model}</code></li> : <li>{zh ? "不修改默认模型" : "Leave the default model unchanged"}</li>}
          </ul>
          <Banner tone="warn">{zh ? "凭据将以明文写入此文件；Unix 上文件权限设为 0600。不要将含凭据的文件提交到 Git。应用只检查当前项目可读的磁盘配置，不改变运行中的会话。" : "The credential is written in plaintext to this file; on Unix it is set to mode 0600. Do not commit files containing credentials. Only the selected project’s readable settings are checked; running sessions are not changed."}</Banner>
        </>}
      </div>
    </Dialog>
  );
}
