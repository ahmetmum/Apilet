// Tauri `invoke` yalnızca bu klasörden çağrılır. Tipler Rust'tan üretilir (`cargo test`).
import { invoke } from "@tauri-apps/api/core";
import type { AiFill } from "./generated/AiFill";
import type { AiSettings } from "./generated/AiSettings";
import type { AiTask } from "./generated/AiTask";
import type { AppError } from "./generated/AppError";
import type { DataFolder } from "./generated/DataFolder";
import type { DataFolders } from "./generated/DataFolders";
import type { BodyChunk } from "./generated/BodyChunk";
import type { ConsoleEntry } from "./generated/ConsoleEntry";
import type { CodeTarget } from "./generated/CodeTarget";
import type { CurlImport } from "./generated/CurlImport";
import type { Environment } from "./generated/Environment";
import type { HistoryDetail } from "./generated/HistoryDetail";
import type { HistoryItem } from "./generated/HistoryItem";
import type { ImportSummary } from "./generated/ImportSummary";
import type { Language } from "./generated/Language";
import type { NodeRef } from "./generated/NodeRef";
import type { Placement } from "./generated/Placement";
import type { RequestDocs } from "./generated/RequestDocs";
import type { RequestSpec } from "./generated/RequestSpec";
import type { SavedRequest } from "./generated/SavedRequest";
import type { SendResult } from "./generated/SendResult";
import type { TabState } from "./generated/TabState";
import type { ThemePreference } from "./generated/ThemePreference";
import type { Tree } from "./generated/Tree";
import type { VariablePreview } from "./generated/VariablePreview";
import type { VariableRecord } from "./generated/VariableRecord";
import type { Workspace } from "./generated/Workspace";
import type { WorkspaceContent } from "./generated/WorkspaceContent";

export type { ApiKeyPlacement } from "./generated/ApiKeyPlacement";
export type { Auth } from "./generated/Auth";
export type { Body } from "./generated/Body";
export type { Collection } from "./generated/Collection";
export type { ConsoleHop } from "./generated/ConsoleHop";
export type { Field } from "./generated/Field";
export type { FieldDocs } from "./generated/FieldDocs";
export type { Folder } from "./generated/Folder";
export type { HopTimings } from "./generated/HopTimings";
export type { MultipartPart } from "./generated/MultipartPart";
export type { NodeKind } from "./generated/NodeKind";
export type { ParameterDocs } from "./generated/ParameterDocs";
export type { ParameterPlace } from "./generated/ParameterPlace";
export type { Proxy } from "./generated/Proxy";
export type { RedirectHop } from "./generated/RedirectHop";
export type { RequestItem } from "./generated/RequestItem";
export type { RequestOptions } from "./generated/RequestOptions";
export type { ResponseDocs } from "./generated/ResponseDocs";
export type { ResponseHeader } from "./generated/ResponseHeader";
export type { ResponseSummary } from "./generated/ResponseSummary";
export type { RestoredTab } from "./generated/RestoredTab";
export type { Layer } from "./generated/Layer";
export type {
  AiFill,
  AiSettings,
  AiTask,
  DataFolder,
  DataFolders,
  AppError,
  BodyChunk,
  ConsoleEntry,
  CodeTarget,
  CurlImport,
  HistoryDetail,
  HistoryItem,
  ImportSummary,
  Language,
  NodeRef,
  Placement,
  RequestDocs,
  RequestSpec,
  SavedRequest,
  SendResult,
  TabState,
  ThemePreference,
  Tree,
  Environment,
  VariablePreview,
  VariableRecord,
  Workspace,
  WorkspaceContent,
};

export const getTheme = () => invoke<ThemePreference>("get_theme");
export const setTheme = (theme: ThemePreference) => invoke<void>("set_theme", { theme });

/** Dil henüz seçilmediyse `null` döner. */
export const getLanguage = () => invoke<Language | null>("get_language");
/** Rust'ın ürettiği mesajların dilini de değiştirir. */
export const setLanguage = (language: Language) => invoke<void>("set_language", { language });

/** Model sunucusu girilmediyse `null` döner. */
export const getAiSettings = () => invoke<AiSettings | null>("get_ai_settings");
export const saveAiSettings = (settings: AiSettings) => invoke<void>("save_ai_settings", { settings });
export const listAiModels = (id: string, settings: AiSettings) =>
  invoke<string[]>("list_ai_models", { id, settings });
/** Modele gidecek maskeli metni hazırlar; göndermez. */
export const aiPrompt = (task: AiTask, spec: RequestSpec, docs: RequestDocs | null, workspaceId: string | null) =>
  invoke<string>("ai_prompt", { task, spec, docs, workspaceId });
/** `id`, `cancelRequest` ile vazgeçmek içindir. */
export const aiExplain = (id: string, prompt: string, note: string) =>
  invoke<string>("ai_explain", { id, prompt, note });
export const aiFill = (id: string, prompt: string, note: string, spec: RequestSpec, docs: RequestDocs | null) =>
  invoke<AiFill>("ai_fill", { id, prompt, note, spec, docs });

export const getDataFolders = () => invoke<DataFolders>("get_data_folders");
/** Vazgeçilirse `null` döner; hiçbir şeyi taşımaz. */
export const pickDataFolder = () => invoke<DataFolder | null>("pick_data_folder");
/** Ardından arayüz yeniden yüklenmelidir. */
export const changeDataFolder = (path: string) => invoke<void>("change_data_folder", { path });

/** İsteğin geçmişte bağlanacağı kayıtlar. */
export interface SendContext {
  workspaceId: string | null;
  requestId: string | null;
}

export const sendRequest = (id: string, spec: RequestSpec, context: SendContext) =>
  invoke<SendResult>("send_request", { id, spec, ...context });
export const cancelRequest = (id: string) => invoke<void>("cancel_request", { id });
export const closeResponse = (id: string) => invoke<void>("close_response", { id });
export const readBody = (id: string, offset: number) => invoke<BodyChunk>("read_body", { id, offset });
export const formattedJson = (id: string) => invoke<string>("formatted_json", { id });
export const pickFile = () => invoke<string | null>("pick_file");

export const listWorkspaces = () => invoke<Workspace[]>("list_workspaces");
/** `null` son kullanılan workspace'i açar. */
export const openWorkspace = (id: string | null) => invoke<WorkspaceContent>("open_workspace", { id });
export const createWorkspace = (name: string) => invoke<Workspace>("create_workspace", { name });
export const renameWorkspace = (id: string, name: string) => invoke<void>("rename_workspace", { id, name });
export const deleteWorkspace = (id: string) => invoke<void>("delete_workspace", { id });
export const exportBackup = () => invoke<boolean>("export_backup");
export const importBackup = () => invoke<string | null>("import_backup");

/** Koleksiyonu sırsız olarak dosyaya yazar; vazgeçilirse `false` döner. */
export const exportCollection = (workspaceId: string, id: string) =>
  invoke<boolean>("export_collection", { workspaceId, id });

/** Dosya seçtirir; vazgeçilirse `null` döner. */
export const importFile = (workspaceId: string) =>
  invoke<ImportSummary | null>("import_file", { workspaceId });

export interface ImportSource {
  url: string;
  verifyTls: boolean;
  kerberos: boolean;
}

/** `id`, `cancelRequest` ile vazgeçmek içindir. */
export const importUrl = (id: string, workspaceId: string, source: ImportSource) =>
  invoke<ImportSummary>("import_url", { id, workspaceId, ...source });
export const parseCurl = (command: string) => invoke<CurlImport>("parse_curl", { command });
export const formatCode = (
  spec: RequestSpec,
  target: CodeTarget,
  workspaceId: string | null,
  includeSecrets: boolean,
) => invoke<string>("format_code", { spec, target, workspaceId, includeSecrets });

export const getTree = (workspaceId: string) => invoke<Tree>("get_tree", { workspaceId });
export const createCollection = (workspaceId: string, name: string) =>
  invoke<string>("create_collection", { workspaceId, name });
export const createFolder = (place: Placement, name: string) => invoke<string>("create_folder", { place, name });
export const createRequest = (place: Placement, name: string, spec: RequestSpec) =>
  invoke<string>("create_request", { place, name, spec });
export const updateRequest = (id: string, spec: RequestSpec) => invoke<void>("update_request", { id, spec });
export const getRequest = (id: string) => invoke<SavedRequest>("get_request", { id });
export const renameNode = (node: NodeRef, name: string) => invoke<void>("rename_node", { node, name });
export const deleteNode = (node: NodeRef) => invoke<void>("delete_node", { node });
export const moveCollection = (id: string, index: number) => invoke<void>("move_collection", { id, index });
export const moveNode = (node: NodeRef, place: Placement, index: number) =>
  invoke<void>("move_node", { node, place, index });

export const saveTabs = (workspaceId: string, tabs: TabState[]) =>
  invoke<void>("save_tabs", { workspaceId, tabs });

export const listHistory = (workspaceId: string) => invoke<HistoryItem[]>("list_history", { workspaceId });
export const openHistory = (id: string, responseId: string) =>
  invoke<HistoryDetail>("open_history", { id, responseId });
export const clearHistory = (workspaceId: string) => invoke<void>("clear_history", { workspaceId });
export const getHistoryLimit = () => invoke<number>("get_history_limit");
export const setHistoryLimit = (limit: number) => invoke<void>("set_history_limit", { limit });

export const listEnvironments = () => invoke<Environment[]>("list_environments");
export const createEnvironment = (name: string, color: string) =>
  invoke<string>("create_environment", { name, color });
export const updateEnvironment = (id: string, name: string, color: string) =>
  invoke<void>("update_environment", { id, name, color });
export const deleteEnvironment = (id: string) => invoke<void>("delete_environment", { id });
export const setActiveEnvironment = (workspaceId: string, environmentId: string | null) =>
  invoke<void>("set_active_environment", { workspaceId, environmentId });

/** Global değişkenler ve workspace'inkiler. */
export const listVariables = (workspaceId: string) =>
  invoke<VariableRecord[]>("list_variables", { workspaceId });
/** Verilen liste, global değişkenlerin ve workspace'inkilerin tamamının yerine geçer. */
export const saveVariables = (workspaceId: string, records: VariableRecord[]) =>
  invoke<void>("save_variables", { workspaceId, records });
export const previewVariables = (workspaceId: string) =>
  invoke<VariablePreview[]>("preview_variables", { workspaceId });

export const consoleEntries = () => invoke<ConsoleEntry[]>("console_entries");
export const clearConsole = () => invoke<void>("clear_console");

/** Reddedilen bir komutu ortak hata biçimine çevirir. */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return error as AppError;
  }
  return { code: "internal", message: error instanceof Error ? error.message : String(error) };
}

export const errorMessage = (error: unknown) => toAppError(error).message;
