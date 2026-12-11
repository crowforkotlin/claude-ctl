import { invoke } from "@tauri-apps/api/core";

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type Scope = "user" | "project" | "local" | "legacyLocal" | "managed";

export interface Source {
  id: string;
  kind: "settings" | "mcp";
  scope: Scope;
  path: string;
  prefix: string[];
  status: "present" | "missing" | "invalid" | "unreadable" | "blocked";
  issue: string | null;
  writable: boolean;
  data: Record<string, Json> | null;
}

export interface Definition {
  key: string;
  label: string;
  zhLabel: string;
  description: string;
  zhDescription: string;
  kind: "string" | "boolean" | "integer" | "enum" | "strings" | "object" | "hooks" | "rules";
  choices: string[];
  minimum?: number;
  scopes: Scope[];
  merge: "replace" | "append" | "minEffort" | "perModel" | "trueWins" | "hooks" | "unknown";
  page: "settings" | "permissions" | "hooks" | "mcp" | "policy";
}

export interface SettingPreview { key: string; value?: Json; origins: string[]; uncertain?: boolean }
export interface PermissionRow {
  sourceId: string;
  decision: "allow" | "ask" | "deny";
  index: number;
  rule: string;
  status: "included" | "needsTrust" | "unknown" | "managedOnly";
}
export interface McpRow {
  name: string;
  sourceId: string;
  transport: string;
  summary: string;
  status: "configured" | "needsApproval" | "rejected" | "approved" | "unknown" | "shadowed" | "managedOnly";
  selected: boolean;
}
export type ProviderAuth = "bearer" | "apiKey";
export interface ProviderProfile {
  id: string;
  name: string;
  auth: ProviderAuth;
  model: string | null;
  matchingFiles: string[];
}
export interface ProviderCatalogue {
  path: string;
  issue: { code: string; message: string } | null;
  writable: boolean;
  profiles: ProviderProfile[];
}
export interface ProviderDraft {
  name: string;
  baseUrl: string | null;
  auth: ProviderAuth;
  credential: string | null;
  model: string | null;
}
export type ProviderChange = { kind: "save"; id: string | null; draft: ProviderDraft } | { kind: "delete"; id: string };
export type ProviderAction = { kind: "change"; change: ProviderChange } | { kind: "apply"; sourceId: string; id: string };
export interface ProviderAddress { baseUrl: string; endpoint: string }
export interface ModelList { models: { id: string; displayName?: string | null }[]; partial: boolean }

export interface Snapshot {
  generation: number;
  project: string;
  gitRoot: string | null;
  stateKey: string | null;
  configDir: string;
  definitions: Definition[];
  sources: Source[];
  notices: string[];
  trust: "trusted" | "parentRecorded" | "notRecorded" | "unknown";
  permissions: PermissionRow[];
  settings: SettingPreview[];
  cliVersion: string;
  hookEvents: string[];
  hookTypes: string[];
  mcp: McpRow[];
  providers: ProviderCatalogue;
}

export type Change = { kind: "set" | "append"; path: string[]; json: string } | { kind: "remove"; path: string[] };
export interface ConfigPageProps {
  snapshot: Snapshot;
  zh: boolean;
  refresh: () => void;
  reveal: (sourceId: string, path: string[]) => Promise<string | null>;
  save: (sourceId: string, change: Change) => Promise<boolean>;
  error?: string;
}

export function scopeLabel(scope: Scope, zh: boolean): string {
  return zh
    ? { user: "用户", project: "项目共享", local: "项目本地", legacyLocal: "旧版项目本地", managed: "组织托管" }[scope]
    : { user: "User", project: "Project", local: "Local", legacyLocal: "Legacy local", managed: "Managed" }[scope];
}

export function sourceStatus(source: Source, zh: boolean): string {
  return zh
    ? { present: "已存在", missing: "未创建", invalid: "格式无效", unreadable: "无法读取", blocked: "已阻止" }[source.status]
    : { present: "Present", missing: "Not created", invalid: "Invalid", unreadable: "Unreadable", blocked: "Blocked" }[source.status];
}

export const api = {
  inspect: () => invoke<Snapshot>("inspect_config"),
  choose: () => invoke<Snapshot | null>("choose_project"),
  reveal: (generation: number, sourceId: string, path: string[]) => invoke<string | null>("reveal_config", { generation, sourceId, path }),
  save: (generation: number, sourceId: string, change: Change) => invoke<Snapshot>("save_config", { generation, sourceId, change }),
  providerAddress: (generation: number, input: { id: string | null; baseUrl: string | null }) =>
    invoke<ProviderAddress>("provider_address", { generation, input }),
  changeProvider: (generation: number, change: ProviderChange) => invoke<Snapshot>("change_provider", { generation, change }),
  applyProvider: (generation: number, sourceId: string, id: string) => invoke<Snapshot>("apply_provider", { generation, sourceId, id }),
  discoverModels: (generation: number, input: { id: string | null; baseUrl: string | null; auth: ProviderAuth; credential: string | null; confirmedEndpoint: string }) =>
    invoke<ModelList>("discover_models", { generation, input }),
};

export function describeError(err: unknown, zh: boolean): { code: string; message: string } {
  const error = err as Partial<{ code: string; message: string }> | null;
  if (error?.code === "conflict") return {
    code: "conflict",
    message: zh ? "载入后文件或编辑目标已改变。未保存任何内容；请重新加载后再编辑。" : "The file or destination changed after loading. Nothing was saved. Reload before editing again.",
  };
  const message = typeof error?.message === "string" ? error.message : typeof err === "string" ? err : "Could not read or write configuration.";
  return { code: typeof error?.code === "string" ? error.code : "unknown", message };
}
