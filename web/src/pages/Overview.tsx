import { ChevronRight, Copy, FolderOpen, RotateCcw } from "lucide-react";
import { PageContainer } from "../components/shell/PageContainer";
import type { PageId } from "../components/shell/AppShell";
import { Badge, Banner, Button, Card, IconButton, KeyValue } from "../components/ui";
import { useLocale } from "../lib/i18n";
import { scopeLabel, sourceStatus, type Snapshot, type Source } from "../lib/config";
import { toast } from "../lib/toast";

const statusTone = { present: "ok", missing: "neutral", invalid: "danger", unreadable: "warn", blocked: "warn" } as const;

export function Overview({ snapshot, zh, choose, refresh, navigate }: {
  snapshot: Snapshot;
  zh: boolean;
  choose: () => void;
  refresh: () => void;
  navigate: (page: PageId) => void;
}) {
  const { t } = useLocale();
  const present = snapshot.sources.filter((s) => s.kind === "settings" && s.status === "present").length;
  const availableMcp = snapshot.mcp.filter((item) => item.selected).length;
  const hookEvents = new Set(snapshot.sources.flatMap((s) => {
    const hooks = s.kind === "settings" ? s.data?.hooks : undefined;
    return hooks && typeof hooks === "object" && !Array.isArray(hooks) ? Object.keys(hooks) : [];
  })).size;
  const model = snapshot.settings.find((s) => s.key === "model");
  const mode = snapshot.settings.find((s) => s.key === "permissions.defaultMode");
  const statCards: { label: string; value: string; to: PageId }[] = [
    { label: zh ? "设置文件" : "Settings files", value: String(present), to: "settings" },
    { label: zh ? "权限规则" : "Permission rules", value: String(snapshot.permissions.length), to: "permissions" },
    { label: zh ? "Hook 事件" : "Hook events", value: String(hookEvents), to: "hooks" },
    { label: zh ? "MCP 服务" : "MCP servers", value: String(availableMcp), to: "mcp" },
    { label: zh ? "默认模型" : "Default model", value: typeof model?.value === "string" ? model.value : "—", to: "settings" },
    { label: zh ? "权限模式" : "Permission mode", value: typeof mode?.value === "string" ? mode.value : "—", to: "permissions" },
  ];
  const links: { label: string; to: PageId; count: number }[] = [
    { label: t.nav.settings, to: "settings", count: present },
    { label: t.nav.permissions, to: "permissions", count: snapshot.permissions.length },
    { label: t.nav.hooks, to: "hooks", count: hookEvents },
    { label: t.nav.mcp, to: "mcp", count: availableMcp },
  ];
  const trust = zh
    ? { trusted: "已记录信任", parentRecorded: "仅父目录已信任", notRecorded: "未记录信任", unknown: "未知" }[snapshot.trust]
    : { trusted: "Trust recorded", parentRecorded: "Parent trust only", notRecorded: "No trust recorded", unknown: "Unknown" }[snapshot.trust];
  const modelOrigin = model?.origins.map((id) => snapshot.sources.find((s) => s.id === id)).filter((s): s is Source => !!s) ?? [];
  const noticeText: Record<string, string> = zh ? {
    gitRootUnknown: "无法确认 Git 元数据。本地 MCP 无法编辑；本地设置路径可能不完整。",
    managedDirectoryUnreadable: "无法完整读取托管设置目录；磁盘预览不完整。",
    sharedUserSettingsPath: "用户与项目共享设置指向同一个文件；请在其他目录下编辑用户级设置。",
    legacyLocal: "检测到旧版启动目录的本地设置。它仍参与磁盘预览；此应用只在当前版本的本地路径写入。",
    projectMcpAncestors: "启动目录以上存在 MCP 文件。列表按目录显示来源。",
  } : {
    gitRootUnknown: "Could not confirm Git metadata. Local MCP is unavailable, and the local settings path may be incomplete.",
    managedDirectoryUnreadable: "Could not fully read the managed settings directory; the disk preview is incomplete.",
    sharedUserSettingsPath: "User and project settings point to the same file. Choose a different directory to edit user settings.",
    legacyLocal: "Legacy local settings from the launch directory also appear in the disk preview. Edits target only the current local path.",
    projectMcpAncestors: "MCP files also exist above the launch directory. The list shows their file origins.",
  };

  function relatedPath(path: string | null, fallback: string, compareGitRoot = false) {
    if (path === null) return fallback;
    if (path === snapshot.project) return <span title={path}>{zh ? "同启动目录" : "Same as launch directory"}</span>;
    if (compareGitRoot && path === snapshot.gitRoot) return <span title={path}>{zh ? "同 Git 根目录" : "Same as Git root"}</span>;
    return <span className="font-mono [overflow-wrap:anywhere]">{path}</span>;
  }

  return (
    <PageContainer title={t.nav.overview} actions={
      <Button variant="ghost" size="sm" onClick={refresh}><RotateCcw size={14} />{t.common.refresh}</Button>
    }>
      <div className="grid grid-cols-2 gap-4 md:grid-cols-3">
        {statCards.map((s) => (
          <button key={s.label} type="button" onClick={() => navigate(s.to)} title={s.value}
            className="flex items-center justify-between gap-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] px-4 py-3 text-left hover:bg-[var(--color-hover)]">
            <span className="shrink-0 text-[13px] text-[var(--color-fg-muted)]">{s.label}</span>
            <span className="truncate text-[18px] font-medium text-[var(--color-fg)]">{s.value}</span>
          </button>
        ))}
      </div>
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card title={zh ? "工作区" : "Workspace"} actions={
          <Button size="sm" variant="ghost" onClick={choose}><FolderOpen size={14} />{zh ? "选择项目" : "Choose project"}</Button>
        }>
          <KeyValue rows={[
            [zh ? "启动目录" : "Launch directory", (
              <span className="flex min-w-0 items-center gap-1.5">
                <span className="font-mono [overflow-wrap:anywhere]">{snapshot.project}</span>
                <IconButton className="h-7 w-7 shrink-0" label={zh ? "复制项目路径" : "Copy project path"} onClick={async () => {
                  try { await navigator.clipboard.writeText(snapshot.project); toast.success(zh ? "已复制" : "Copied"); }
                  catch { toast.error(zh ? "无法复制项目路径" : "Could not copy the project path"); }
                }}><Copy size={14} /></IconButton>
              </span>
            )],
            [zh ? "Git 根目录" : "Git root", relatedPath(snapshot.gitRoot, "—")],
            [zh ? "本地 MCP 项目键" : "Local MCP project key", relatedPath(snapshot.stateKey, zh ? "未知" : "Unknown", true)],
            [zh ? "已记录的信任" : "Trust on disk", <Badge tone={snapshot.trust === "trusted" ? "ok" : "neutral"}>{trust}</Badge>],
          ]} />
        </Card>
        <Card title={zh ? "配置来源" : "Configuration sources"}>
          <KeyValue rows={[
            [zh ? "支持的 CLI" : "Supported CLI", snapshot.cliVersion],
            [zh ? "用户配置目录" : "User config directory", <span className="font-mono">{snapshot.configDir}</span>],
            [zh ? "模型值来源" : "Model source", modelOrigin.length ? modelOrigin.map((source) => scopeLabel(source.scope, zh)).join(" · ") : "—"],
            [zh ? "启动参数与环境" : "Flags and environment", <Badge>{zh ? "未知" : "Unknown"}</Badge>],
            [zh ? "非文件托管策略" : "Non-file managed policy", <Badge>{zh ? "未知" : "Unknown"}</Badge>],
          ]} />
        </Card>
      </div>
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card title={zh ? "快速入口" : "Quick links"} flush>
          <div className="divide-y divide-[var(--color-border)]">
            {links.map((link) => (
              <button key={link.to} type="button" onClick={() => navigate(link.to)}
                className="flex h-[44px] w-full items-center gap-3 px-4 text-left hover:bg-[var(--color-hover)]">
                <span className="flex-1 text-[13px] text-[var(--color-fg)]">{link.label}</span>
                <span className="text-[12px] text-[var(--color-fg-subtle)]">{link.count}</span>
                <ChevronRight size={15} className="text-[var(--color-fg-subtle)]" />
              </button>
            ))}
          </div>
        </Card>
        <Card title={zh ? "文件状态" : "File states"} flush>
          <div className="divide-y divide-[var(--color-border)]">
            {snapshot.sources.map((s) => <FileRow key={s.id} source={s} zh={zh} />)}
          </div>
        </Card>
      </div>
      {snapshot.notices.map((notice) => noticeText[notice] && <Banner key={notice}>{noticeText[notice]}</Banner>)}
      <p className="pb-3 text-[12px] text-[var(--color-fg-subtle)]">{zh
        ? "这只是磁盘上的配置。应用不启动 Claude Code，也不检查运行中会话。"
        : "This is a preview of files on disk. The app does not start Claude Code or inspect running sessions."}</p>
    </PageContainer>
  );
}

function FileRow({ source, zh }: { source: Source; zh: boolean }) {
  return (
    <div className="flex min-h-[44px] items-center gap-2 px-4 py-2 hover:bg-[var(--color-hover)]">
      <div className="min-w-0 flex-1">
        <div className="text-[12px] text-[var(--color-fg)]">{scopeLabel(source.scope, zh)} · {source.kind === "mcp" ? "MCP" : (zh ? "设置" : "Settings")}</div>
        <div className="truncate font-mono text-[12px] text-[var(--color-fg-muted)]" title={source.path}>{source.path}</div>
        {source.issue && <div className="text-[11px] text-[var(--color-danger)]">{source.issue}</div>}
      </div>
      <Badge tone={statusTone[source.status]}>{sourceStatus(source, zh)}</Badge>
    </div>
  );
}
