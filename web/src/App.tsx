import { useCallback, useEffect, useRef, useState } from "react";
import { AppShell, type PageId } from "./components/shell/AppShell";
import { PageContainer } from "./components/shell/PageContainer";
import { Banner, Badge, Button, Dialog } from "./components/ui";
import { PageError, PageSkeleton } from "./components/ui/PageState";
import { api, describeError, scopeLabel, type Change, type ConfigPageProps, type ProviderAction, type Snapshot, type Source } from "./lib/config";
import { useLocale } from "./lib/i18n";
import { toast } from "./lib/toast";
import { Hooks } from "./pages/Hooks";
import { Mcp } from "./pages/Mcp";
import { Overview } from "./pages/Overview";
import { Permissions } from "./pages/Permissions";
import { Providers } from "./pages/Providers";
import { Settings } from "./pages/Settings";

interface Pending {
  generation: number;
  source: Source;
  change: Change;
  done: (saved: boolean) => void;
}

export function App() {
  const [page, setPage] = useState<PageId>("overview");
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [pending, setPending] = useState<Pending>();
  const [error, setError] = useState<unknown>();
  const [busy, setBusy] = useState(false);
  const [refreshToken, setRefreshToken] = useState(0);
  const lock = useRef(false);
  const confirmation = useRef<Pending>(undefined);

  const read = useCallback(async (pick = false) => {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    try {
      const next = await (pick ? api.choose() : api.inspect());
      if (next) {
        setSnapshot(next);
        setError(undefined);
        setRefreshToken((token) => token + 1);
      }
    } catch (err) {
      setError(err);
    } finally {
      setBusy(false);
      lock.current = false;
    }
  }, []);
  useEffect(() => { void read(); }, [read]);

  const navigate = useCallback((next: PageId) => {
    if (!lock.current && !confirmation.current) setPage(next);
  }, []);
  const refresh = useCallback(() => { void read(); }, [read]);
  const choose = useCallback(() => { void read(true); }, [read]);

  // A confirmation binds the exact source, path, generation and edit displayed in the dialog.
  function requestSave(sourceId: string, change: Change) {
    const source = snapshot?.sources.find((it) => it.id === sourceId);
    if (!source?.writable || !snapshot || lock.current) return Promise.resolve(false);
    lock.current = true;
    return new Promise<boolean>((done) => {
      const request = { generation: snapshot.generation, source, change, done };
      confirmation.current = request;
      setPending(request);
    });
  }

  function cancel() {
    const request = confirmation.current;
    if (!request) return;
    confirmation.current = undefined;
    setPending(undefined);
    lock.current = false;
    request.done(false);
  }

  async function confirm(zh: boolean) {
    const request = confirmation.current;
    if (!request) return;
    confirmation.current = undefined;
    setPending(undefined);
    setBusy(true);
    setError(undefined);
    try {
      const data = await api.save(request.generation, request.source.id, request.change);
      setSnapshot(data);
      toast.success(zh ? "已保存" : "Saved", request.source.path);
      request.done(true);
    } catch (err) {
      const failure = describeError(err, zh);
      setError(err);
      toast.error(zh ? "未保存" : "Not saved", failure.message);
      request.done(false);
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }

  async function performProvider(generation: number, action: ProviderAction) {
    if (lock.current || generation !== snapshot?.generation) {
      throw { code: "conflict", conflictReason: "snapshot", message: "This view is no longer the loaded configuration." };
    }
    lock.current = true;
    setBusy(true);
    try {
      const next = action.kind === "target"
        ? await api.updateProviderTarget(generation, action.sourceId, action.action)
        : await api.changeProvider(generation, action.change);
      setSnapshot(next);
      setError(undefined);
    } catch (err) {
      if (describeError(err, false).code === "conflict") setError(err);
      throw err;
    } finally {
      setBusy(false);
      lock.current = false;
    }
  }

  return (
    <AppShell page={page} onNavigate={navigate} project={snapshot?.project ?? ""} onChooseProject={choose} onRefresh={refresh} disabled={busy || !!pending}>
      <Content page={page} snapshot={snapshot} error={error} busy={busy} refreshToken={refreshToken} refresh={refresh} choose={choose}
        onNavigate={navigate} onConflict={setError} requestSave={requestSave} performProvider={performProvider} pending={pending} confirm={confirm} cancel={cancel} />
    </AppShell>
  );
}

function Content({ page, snapshot, error, busy, refreshToken, refresh, choose, onNavigate, onConflict, requestSave, performProvider, pending, confirm, cancel }: {
  page: PageId;
  snapshot?: Snapshot;
  error?: unknown;
  busy: boolean;
  refreshToken: number;
  refresh: () => void;
  choose: () => void;
  onNavigate: (page: PageId) => void;
  onConflict: (error: unknown) => void;
  requestSave: ConfigPageProps["save"];
  performProvider: (generation: number, action: ProviderAction) => Promise<void>;
  pending?: Pending;
  confirm: (zh: boolean) => Promise<void>;
  cancel: () => void;
}) {
  const { t, locale } = useLocale();
  const zh = locale === "zh";
  const failure = error === undefined ? undefined : describeError(error, zh);
  const props = snapshot ? {
    snapshot, zh, refresh, save: requestSave, error: failure?.message,
    reveal: async (source: string, path: string[]) => {
      try {
        return await api.reveal(snapshot.generation, source, path);
      } catch (err) {
        const { code, message } = describeError(err, zh);
        if (code === "conflict") onConflict(err);
        toast.error(zh ? "无法读取" : "Could not reveal", message);
        throw new Error(message);
      }
    },
  } satisfies ConfigPageProps : undefined;
  const views = { settings: Settings, permissions: Permissions, hooks: Hooks, mcp: Mcp };
  const View = page === "overview" || page === "providers" ? undefined : views[page];

  return (
    <>
      {snapshot && failure?.code === "conflict" && (
        <div className="mx-6 mt-2" role="alert">
          <Banner tone="warn" action={<Button size="sm" disabled={busy} onClick={refresh}>{zh ? "重新加载" : "Reload"}</Button>}>
            {failure.message}{failure.path && <code className="mt-1 block font-mono [overflow-wrap:anywhere]">{failure.path}</code>}
          </Banner>
        </div>
      )}
      <div className="page-enter flex min-h-0 flex-1 flex-col" key={`${page}:${refreshToken}`}>
        {props && snapshot ? page === "providers" ? (
          <Providers snapshot={snapshot} zh={zh} busy={busy} refresh={refresh} perform={performProvider} onConflict={onConflict} />
        ) : View ? <View {...props} /> : (
          <Overview snapshot={snapshot} zh={zh} refresh={refresh} choose={choose} navigate={onNavigate} />
        ) : (
          <PageContainer title={t.nav[page]}>
            {failure ? <PageError message={failure.message} onRetry={refresh} /> : <PageSkeleton rows={5} />}
          </PageContainer>
        )}
      </div>
      {pending && <SaveConfirmation pending={pending} zh={zh} cancel={cancel} confirm={() => void confirm(zh)} />}
    </>
  );
}

function SaveConfirmation({ pending, zh, cancel, confirm }: { pending: Pending; zh: boolean; cancel: () => void; confirm: () => void }) {
  const { source, change } = pending;
  const remove = change.kind === "remove";
  const title = remove ? (zh ? "确认删除" : "Confirm deletion") : (zh ? "确认保存" : "Confirm save");
  const jsonPath = [...source.prefix, ...change.path];
  return (
    <Dialog open title={title} onClose={cancel} footer={
      <>
        <Button variant="ghost" onClick={cancel}>{zh ? "取消" : "Cancel"}</Button>
        <Button variant={remove ? "danger" : "primary"} onClick={confirm}>
          {remove ? (zh ? "删除" : "Delete") : (zh ? "保存" : "Save")}
        </Button>
      </>
    }>
      <div className="flex flex-col gap-3 pb-2">
        <p className="text-[var(--color-fg-muted)]">{remove
          ? (zh ? "从下列文件删除该条目。不会删除文件本身。" : "Remove this entry from the file below. The file itself will not be deleted.")
          : (zh ? "只写入下列文件。不会应用到其他作用域。" : "Write only to the file below. Other scopes will not be changed.")}</p>
        <div className="flex items-start gap-3 rounded-[var(--radius-md)] border border-[var(--color-border)] px-3 py-2.5">
          <Badge>{scopeLabel(source.scope, zh)}</Badge>
          <div className="min-w-0 font-mono [overflow-wrap:anywhere]">
            <p>{source.path}</p>
            <p className="text-[12px] text-[var(--color-fg-muted)]">{jsonPath.length ? jsonPath.join(" › ") : (zh ? "整个设置 JSON" : "Entire settings JSON")}</p>
          </div>
        </div>
        {source.kind === "settings" && source.scope === "local" && source.status === "missing" && (
          <p className="text-[12px] text-[var(--color-fg-muted)]">{zh ? "应用不会修改 Git 忽略规则；提交之前请确保忽略此文件。" : "The app does not change Git ignore rules. Make sure this file is ignored before committing."}</p>
        )}
      </div>
    </Dialog>
  );
}
