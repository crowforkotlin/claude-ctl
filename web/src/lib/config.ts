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
  kind: "string" | "boolean" | "integer" | "enum" | "strings" | "object" | "attribution" | "hooks" | "rules";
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
export interface ProviderModel {
  id: string;
  label?: string;
  behavesAs?: string;
  effortLevel?: string;
  autoCompactWindow?: number | "auto";
  maxInputTokens?: number;
  maxOutputTokens?: number;
}
export interface ProviderProfile {
  id: string;
  name: string;
  auth: ProviderAuth;
  model: string | null;
  models: ProviderModel[];
  forceMaxEffort: boolean;
  matchingFiles: string[];
  recorded: boolean;
}
export interface ProviderTarget {
  sourceId: string;
  profileId: string | null;
  status: "idle" | "applied" | "profileChanged" | "drift";
  pending: boolean;
}
export interface ProviderCatalogue {
  path: string;
  issue: { code: string; message: string } | null;
  writable: boolean;
  profiles: ProviderProfile[];
  targets: ProviderTarget[];
}
export interface ProviderDraft {
  name: string;
  baseUrl: string | null;
  auth: ProviderAuth;
  credential: string | null;
  model: string | null;
  models: ProviderModel[];
  forceMaxEffort: boolean;
}
export type ProviderChange = { kind: "save"; id: string | null; draft: ProviderDraft } | { kind: "delete"; id: string };
export type ProviderTargetAction = { kind: "apply"; id: string; replaceExisting?: boolean } | { kind: "disconnect" } | { kind: "finalize" } | { kind: "forget" };
export type ProviderAction = { kind: "change"; change: ProviderChange } | { kind: "target"; sourceId: string; action: ProviderTargetAction };
export interface ProviderTargetPreview {
  settingsPath: string | null;
  recordPath: string;
  fields: { path: string[]; remove: boolean; replace: boolean }[];
}
export interface ProviderAddress { baseUrl: string; endpoint: string }
export interface DiscoveredModel { id: string; displayName?: string; maxInputTokens?: number; maxOutputTokens?: number }
export interface ModelList { models: DiscoveredModel[]; partial: boolean }
export interface SourceModels extends ModelList {
  currentModel: string | null;
  canDiscover: boolean;
  connectionSourceId: string | null;
  issue: { code: string; message: string; path?: string; conflictReason?: string } | null;
}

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

export type FieldChange = { kind: "set" | "append"; path: string[]; json: string } | { kind: "remove"; path: string[] };
export type Change = FieldChange | { kind: "batch"; changes: FieldChange[] };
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
  previewProviderTarget: (generation: number, sourceId: string, action: ProviderTargetAction) =>
    invoke<ProviderTargetPreview>("preview_provider_target", { generation, sourceId, action }),
  updateProviderTarget: (generation: number, sourceId: string, action: ProviderTargetAction) =>
    invoke<Snapshot>("update_provider_target", { generation, sourceId, action }),
  discoverModels: (generation: number, input: { id: string | null; baseUrl: string | null; auth: ProviderAuth; credential: string | null; confirmedEndpoint: string }) =>
    invoke<ModelList>("discover_models", { generation, input }),
  sourceModels: (generation: number, sourceId: string) => invoke<SourceModels>("source_models", { generation, sourceId }),
  discoverSourceModels: (generation: number, sourceId: string) => invoke<ModelList>("discover_source_models", { generation, sourceId }),
};

const conflictMessages: Record<string, string> = {
  fileContents: "载入后，此文件被创建、删除或修改。",
  fileMetadata: "载入后，此文件被替换，或其时间戳、权限发生变化。",
  fileRead: "无法重读此文件并与载入时的副本比较。",
  managedInventory: "载入后，组织托管设置的文件列表发生变化。",
  project: "载入后，项目目录或对应的设置路径发生变化。",
  snapshot: "此操作使用的不是当前载入的配置。",
  profile: "此档案已不在载入的服务商列表中。",
};

export function describeError(err: unknown, zh: boolean): { code: string; message: string; path?: string } {
  const error = err as Partial<{ code: string; message: string; path: string; conflictReason: string }> | null;
  const code = typeof error?.code === "string" ? error.code : "unknown";
  const path = typeof error?.path === "string" ? error.path : undefined;
  const original = typeof error?.message === "string" ? error.message : typeof err === "string" ? err : undefined;
  if (code === "conflict") {
    const reason = error?.conflictReason;
    const detail = zh
      ? (reason && Object.prototype.hasOwnProperty.call(conflictMessages, reason) ? conflictMessages[reason] : "载入后文件或编辑目标已改变。")
      : (reason && original ? original : "The file or destination changed after loading.");
    return { code, message: detail + (zh ? "请重新加载后再继续。" : " Reload before continuing."), path };
  }
  return { code, message: original ?? (zh ? "无法读取或写入配置。" : "Could not read or write configuration."), path };
}
