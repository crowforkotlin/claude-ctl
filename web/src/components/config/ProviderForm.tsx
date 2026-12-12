import { useLayoutEffect, useRef, useState } from "react";
import { Banner, Button, Dialog, Field, Input, Select, Spinner } from "../ui";
import { api, type ProviderAction, type ProviderAuth, type ProviderDraft, type ProviderProfile, type Snapshot } from "../../lib/config";
import { toast } from "../../lib/toast";
import { encodeModels, modelDraft, ProviderModels } from "./ProviderModels";

export function authLabel(auth: ProviderAuth) {
  return auth === "bearer" ? "Bearer Token" : "API Key";
}

export function ProviderForm({ profile, snapshot, zh, busy, perform, describe, onClose }: {
  profile?: ProviderProfile;
  snapshot: Snapshot;
  zh: boolean;
  busy: boolean;
  perform: (generation: number, action: ProviderAction) => Promise<void>;
  describe: (error: unknown) => string;
  onClose: () => void;
}) {
  const id = profile?.id ?? null;
  const [name, setName] = useState(profile?.name ?? "");
  const [baseUrl, setBaseUrl] = useState<string | null>(profile ? null : "");
  const [shownAddress, setShownAddress] = useState<string>();
  const [showAddress, setShowAddress] = useState(false);
  const [auth, setAuth] = useState<ProviderAuth>(profile?.auth ?? "bearer");
  const [credential, setCredential] = useState("");
  const [rows, setRows] = useState(() => profile?.models.map(modelDraft) ?? []);
  const [defaultKey, setDefaultKey] = useState(() => rows.find((row) => row.id === profile?.model)?.key);
  const [forceMaxEffort, setForceMaxEffort] = useState(profile?.forceMaxEffort ?? false);
  const [discoveryKey, setDiscoveryKey] = useState(0);
  const [reading, setReading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [pending, setPending] = useState<ProviderDraft>();
  const [error, setError] = useState<string>();
  const live = useRef(false);
  const revision = useRef(0);
  const submitting = useRef(false);

  useLayoutEffect(() => {
    live.current = true;
    return () => { live.current = false; revision.current++; };
  }, []);

  const disabled = busy || saving || reading;
  const hasCredential = !!credential || (baseUrl === null && profile?.auth === auth);
  const addressKnown = baseUrl === null ? !!profile : !!baseUrl.trim();
  const effortChoices = snapshot.definitions.find((entry) => entry.key === "effortLevel")?.choices ?? [];
  const saveLabel = zh ? "保存档案" : "Save profile";

  function connectionChanged() {
    setDiscoveryKey(++revision.current);
    setError(undefined);
  }

  async function toggleAddress() {
    if (disabled) return;
    if (showAddress) {
      setShowAddress(false);
      setShownAddress(undefined);
      return;
    }
    if (baseUrl !== null) { setShowAddress(true); return; }
    const version = revision.current;
    setReading(true);
    setError(undefined);
    try {
      const info = await api.providerAddress(snapshot.generation, { id, baseUrl });
      if (!live.current || version !== revision.current) return;
      setShownAddress(info.baseUrl);
      setShowAddress(true);
    } catch (e) {
      if (live.current && version === revision.current) setError(describe(e));
    } finally {
      if (live.current) setReading(false);
    }
  }

  async function discover(current: () => boolean) {
    const version = revision.current;
    const valid = () => current() && live.current && version === revision.current;
    if (!valid()) return;
    try {
      const info = await api.providerAddress(snapshot.generation, { id, baseUrl });
      if (!valid()) return;
      // Rust resolves the credential again and checks the exact endpoint before sending.
      const result = await api.discoverModels(snapshot.generation, { id, baseUrl, auth, credential: credential || null, confirmedEndpoint: info.endpoint });
      return valid() ? result : undefined;
    } catch (error) {
      if (valid()) throw error;
    }
  }

  function confirmSave() {
    const encoded = encodeModels(rows, effortChoices, zh);
    if ("error" in encoded) { setError(encoded.error); return; }
    const model = rows.find((row) => row.key === defaultKey)?.id.trim() || null;
    connectionChanged();
    setPending({ name, baseUrl, auth, credential: credential || null, model, models: encoded.models, forceMaxEffort });
  }

  async function save() {
    if (!pending || disabled || submitting.current) return;
    submitting.current = true;
    setSaving(true);
    setError(undefined);
    try {
      await perform(snapshot.generation, { kind: "change", change: { kind: "save", id, draft: pending } });
      toast.success(zh ? "档案已保存" : "Profile saved");
      onClose();
    } catch (e) {
      setError(describe(e));
    } finally {
      submitting.current = false;
      setSaving(false);
      setPending(undefined);
    }
  }

  const credentialHint = profile
    ? zh ? "地址和认证方式不变时，留空保留原凭据；改用新地址或认证方式时，请填写新凭据。" : "Leave blank to keep the credential at the same URL and authentication method. Enter a credential for a new URL or method."
    : zh ? "仅用这里填写的凭据，不读取 Claude Code 登录或执行凭据命令。" : "Use the credential entered here. Claude Code sign-in and credential commands are not used.";

  return (
    <div className="flex flex-col gap-4 pb-2" aria-busy={disabled}>
      {error && <div role="alert"><Banner tone="warn">{error}</Banner></div>}
      <div className="grid gap-4 md:grid-cols-2">
        <Field label={zh ? "档案名称" : "Profile name"}>
          <Input value={name} maxLength={100} disabled={disabled} autoComplete="off" onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label={zh ? "认证方式" : "Authentication"}>
          <Select aria-label={zh ? "认证方式" : "Authentication"} value={auth} disabled={disabled} onChange={(e) => {
            const next = e.target.value === "apiKey" ? "apiKey" : "bearer";
            if (next === auth) return;
            connectionChanged();
            setAuth(next);
            setCredential("");
          }}>
            <option value="bearer">Bearer Token · Authorization</option>
            <option value="apiKey">API Key · x-api-key</option>
          </Select>
        </Field>
        <div className="min-w-0">
          <div className="flex items-start gap-2">
            <div className="min-w-0 flex-1"><Field label={zh ? "网关基础地址" : "Gateway base URL"} hint={zh ? "填写 /v1 之前的地址，可保留网关路径。" : "Enter the base before /v1, including any gateway path prefix."}>
              <Input mono type={showAddress ? "text" : "password"} value={baseUrl ?? shownAddress ?? ""} disabled={disabled} maxLength={2048} autoComplete="off" spellCheck={false}
                placeholder={baseUrl === null ? (zh ? "已保存 · 地址已隐藏" : "Saved · address hidden") : "https://gateway.example.invalid"}
                onChange={(e) => { connectionChanged(); setBaseUrl(e.target.value); setShownAddress(undefined); setCredential(""); }} />
            </Field></div>
            <Button size="sm" variant="ghost" className="mt-6 shrink-0" disabled={disabled} onClick={() => void toggleAddress()}>
              {showAddress ? (zh ? "隐藏地址" : "Hide URL") : (zh ? "显示地址" : "Show URL")}
            </Button>
          </div>
          {profile && baseUrl !== null && <Button size="sm" variant="ghost" disabled={disabled} onClick={() => {
            connectionChanged(); setBaseUrl(null); setShowAddress(false); setShownAddress(undefined); setCredential("");
          }}>{zh ? "使用原地址" : "Use saved URL"}</Button>}
        </div>
        <Field label={authLabel(auth)} hint={credentialHint}>
          <Input mono type="password" value={credential} autoComplete="new-password" spellCheck={false} disabled={disabled} maxLength={8192}
            placeholder={profile?.auth === auth && baseUrl === null ? "••••••" : undefined} onChange={(e) => { connectionChanged(); setCredential(e.target.value); }} />
        </Field>
      </div>
      <ProviderModels rows={rows} defaultKey={defaultKey} setRows={setRows} setDefaultKey={setDefaultKey} effortChoices={effortChoices}
        forceMaxEffort={forceMaxEffort} setForceMaxEffort={setForceMaxEffort}
        canDiscover={hasCredential && addressKnown} discover={discover} discoveryKey={`${discoveryKey}:${disabled || !!pending}`}
        describe={describe} disabled={disabled || !!pending} zh={zh} />
      <div className="flex flex-wrap items-center justify-end gap-2">
        <p className="mr-auto text-[12px] text-[var(--color-fg-subtle)]">{zh ? "仅保存档案，不会启用或改写 Claude Code 设置。" : "Saving the profile does not enable it or change Claude Code settings."}</p>
        <Button size="sm" variant="ghost" onClick={onClose} disabled={busy || saving}>{zh ? "取消" : "Cancel"}</Button>
        <Button size="sm" variant="primary" disabled={disabled || !name.trim() || !hasCredential || !addressKnown || !snapshot.providers.writable}
          onClick={confirmSave}>{saveLabel}</Button>
      </div>
      {pending && <Dialog open title={zh ? "确认保存档案" : "Confirm profile save"} onClose={() => { if (!submitting.current) setPending(undefined); }}
        footer={<><Button variant="ghost" disabled={busy || saving} onClick={() => setPending(undefined)}>{zh ? "取消" : "Cancel"}</Button>
          <Button variant="primary" disabled={disabled} onClick={() => void save()}>{saving && <Spinner />}{saveLabel}</Button></>}>
        <div className="flex flex-col gap-3 pb-2">
          <p className="font-medium [overflow-wrap:anywhere]">{pending.name.trim()}</p>
          <code className="font-mono text-[12px] [overflow-wrap:anywhere]">{snapshot.providers.path}</code>
          <code className="font-mono text-[12px] text-[var(--color-fg-subtle)]">providers › {id ?? (zh ? "新条目" : "New entry")}</code>
          {pending.forceMaxEffort && <p className="text-[12px] text-[var(--color-fg-muted)]">{zh
            ? "档案已选会话强度 max。仅在应用到用户级设置时写入，不在此处启用。"
            : "This profile selects max session effort. Only applying to user settings writes the override."}</p>}
          <Banner tone="warn">{zh ? "凭据以明文保存在档案中。仅保存档案，不修改 Claude Code 设置。" : "The profile stores the credential in plaintext. This does not change Claude Code settings."}</Banner>
        </div>
      </Dialog>}
    </div>
  );
}
