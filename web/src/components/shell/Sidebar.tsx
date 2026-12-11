import {
  Hexagon,
  LayoutDashboard,
  PanelLeftClose,
  PanelLeftOpen,
  Plug,
  Server,
  Settings,
  Shield,
  Webhook,
  type LucideIcon,
} from "lucide-react";
import { cn } from "../../lib/cn";
import { useLocale, type Strings } from "../../lib/i18n";
import { useRipple } from "../../lib/ripple";
import { IconButton } from "../ui";

export type PageId = "overview" | "providers" | "settings" | "permissions" | "hooks" | "mcp";

type NavItem = { page: PageId; icon: LucideIcon };
const groups: { label: keyof Strings["groups"]; items: NavItem[] }[] = [
  {
    label: "config",
    items: [
      { page: "overview", icon: LayoutDashboard },
      { page: "settings", icon: Settings },
      { page: "permissions", icon: Shield },
      { page: "providers", icon: Server },
    ],
  },
  {
    label: "resources",
    items: [
      { page: "hooks", icon: Webhook },
      { page: "mcp", icon: Plug },
    ],
  },
];

export const NAV = groups.flatMap((group) => group.items);

function NavButton({ item, isActive, collapsed, onNavigate }: {
  item: NavItem;
  isActive: boolean;
  collapsed: boolean;
  onNavigate: (page: PageId) => void;
}) {
  const { t } = useLocale();
  const { ripple, rippleTarget } = useRipple();
  const Icon = item.icon;
  return (
    <button
      ref={rippleTarget as React.Ref<HTMLButtonElement>}
      type="button"
      title={t.nav[item.page]}
      aria-label={t.nav[item.page]}
      aria-current={isActive ? "page" : undefined}
      onClick={() => onNavigate(item.page)}
      onPointerDown={ripple}
      className={cn(
        "relative isolate flex h-10 w-full items-center gap-3 overflow-hidden rounded-full px-3.5 text-[13px] font-medium",
        "transition-[background-color,color,padding] duration-[var(--dur-medium)] ease-[var(--ease-emphasized)]",
        collapsed && "justify-center px-0",
        isActive
          ? "bg-[var(--m3-secondary-container)] text-[var(--m3-on-secondary-container)]"
          : "text-[var(--color-fg-muted)] hover:bg-[color-mix(in_srgb,var(--color-fg)_8%,transparent)] hover:text-[var(--color-fg)]",
      )}
    >
      <Icon size={18} className="shrink-0" />
      {!collapsed && <span className="truncate">{t.nav[item.page]}</span>}
    </button>
  );
}

export function Sidebar({ page, collapsed, onToggle, onNavigate }: {
  page: PageId;
  collapsed: boolean;
  onToggle: () => void;
  onNavigate: (page: PageId) => void;
}) {
  const { t } = useLocale();
  return (
    <aside
      className={cn(
        "flex shrink-0 flex-col overflow-hidden bg-[var(--color-bg)]",
        "transition-[width] duration-[var(--dur-medium)] ease-[var(--ease-emphasized)]",
        collapsed ? "w-[76px]" : "w-[248px]",
      )}
    >
      <div className={cn("flex h-[56px] shrink-0 items-center", collapsed ? "justify-center px-0" : "gap-2.5 px-4")}>
        {!collapsed && (
          <>
            <Hexagon size={22} className="shrink-0 text-[var(--color-accent)]" />
            <span className="truncate text-[14px] font-medium tracking-[-0.01em] text-[var(--color-fg)]">{t.appName}</span>
          </>
        )}
        <IconButton label={t.shell.toggleSidebar} aria-expanded={!collapsed} onClick={onToggle} className={collapsed ? undefined : "ml-auto"}>
          {collapsed ? <PanelLeftOpen size={15} /> : <PanelLeftClose size={15} />}
        </IconButton>
      </div>
      <nav className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto px-3 pb-4">
        {groups.map(({ label, items }) => (
          <div key={label} className="flex flex-col gap-0.5">
            {!collapsed && (
              <div className="px-3.5 pb-1 pt-3 text-[11px] font-medium uppercase tracking-[0.08em] text-[var(--color-fg-subtle)]">
                {t.groups[label]}
              </div>
            )}
            {items.map((item) => (
              <NavButton key={item.page} item={item} isActive={page === item.page} collapsed={collapsed} onNavigate={onNavigate} />
            ))}
          </div>
        ))}
      </nav>
    </aside>
  );
}
