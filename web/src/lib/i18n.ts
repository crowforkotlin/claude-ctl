import { createContext, useContext } from "react";
import { preference } from "./prefs";

export const LOCALES = ["zh", "en"] as const;
export type Locale = (typeof LOCALES)[number];
export const LOCALE_LABEL: Record<Locale, string> = { zh: "中文", en: "English" };

const en = {
  appName: "Claude Console",
  groups: { config: "Config", resources: "Resources" },
  nav: { overview: "Overview", providers: "Providers", settings: "Settings", permissions: "Permissions", hooks: "Hooks", mcp: "MCP Servers" },
  common: { cancel: "Cancel", close: "Close", refresh: "Refresh", retry: "Retry", loading: "Loading…" },
  shell: {
    commandPalette: "Command palette",
    commandPaletteHint: "Search pages and actions",
    toggleSidebar: "Toggle sidebar",
    navigate: "Go to",
    theme: "Theme",
    themeDark: "Dark",
    themeLight: "Light",
    palette: "Palette",
    font: "Font",
    systemFont: "System",
    language: "Language",
    searchPlaceholder: "Search pages and actions…",
    noResults: "No results",
    shortcuts: "Shortcuts",
    paletteMove: "Move",
    paletteRun: "Run",
    paletteClose: "Close",
    project: "Project",
    chooseProject: "Choose project folder",
  },
};

export type Strings = typeof en;

const zh: Strings = {
  appName: "Claude 控制台",
  groups: { config: "配置", resources: "资源" },
  nav: { overview: "总览", providers: "服务商", settings: "设置", permissions: "权限", hooks: "钩子", mcp: "MCP 服务" },
  common: { cancel: "取消", close: "关闭", refresh: "刷新", retry: "重试", loading: "加载中…" },
  shell: {
    commandPalette: "命令面板",
    commandPaletteHint: "搜索页面与操作",
    toggleSidebar: "切换侧栏",
    navigate: "跳转",
    theme: "主题",
    themeDark: "深色",
    themeLight: "浅色",
    palette: "配色方案",
    font: "字体",
    systemFont: "系统字体",
    language: "语言",
    searchPlaceholder: "搜索页面与操作…",
    noResults: "无匹配结果",
    shortcuts: "快捷键",
    paletteMove: "移动",
    paletteRun: "执行",
    paletteClose: "关闭",
    project: "项目",
    chooseProject: "选择项目目录",
  },
};

export function loadLocale(): Locale {
  const stored = preference("locale");
  return stored === "zh" || stored === "en" ? stored : /^zh(?:-|$)/i.test(navigator.language) ? "zh" : "en";
}

export const LocaleContext = createContext<Locale>("en");

export function useLocale(): { locale: Locale; t: Strings } {
  const locale = useContext(LocaleContext);
  return { locale, t: locale === "zh" ? zh : en };
}

export function strings(locale: Locale): Strings {
  return locale === "zh" ? zh : en;
}
