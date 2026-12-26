import { create } from "zustand";
import { t } from "../../shared/i18n";
import {
  type AppError,
  cancelRequest,
  closeResponse,
  getRequest,
  openHistory,
  type RequestDocs,
  type RequestSpec,
  type ResponseSummary,
  type RestoredTab,
  sendRequest,
  type TabState,
  toAppError,
  type Tree,
  updateRequest,
} from "../../shared/ipc";
import { jsonEqual } from "../../shared/equal";
import { notify } from "../../shared/notice";
import { useConsole } from "../console/store";
import { useHistory } from "../history/store";

export const emptySpec: RequestSpec = {
  method: "GET",
  url: "",
  params: [],
  headers: [],
  body: { type: "none" },
  auth: { type: "none" },
  options: {
    timeout_ms: 30_000,
    follow_redirects: true,
    max_redirects: 10,
    proxy: { type: "system" },
    extra_ca_path: null,
    verify_tls: true,
  },
};

export interface Tab {
  id: string;
  /** Bağlı kayıtlı istek ve son kaydedilen hali. */
  saved: { id: string; name: string; spec: RequestSpec; docs: RequestDocs | null } | null;
  spec: RequestSpec;
  secretsLost: boolean;
  /** Süren isteğin kimliği. */
  sendingId: string | null;
  result: { id: string; response: ResponseSummary } | null;
  error: AppError | null;
}

const newTab = (patch: Partial<Tab> = {}): Tab => ({
  id: crypto.randomUUID(),
  saved: null,
  spec: emptySpec,
  secretsLost: false,
  sendingId: null,
  result: null,
  error: null,
  ...patch,
});

export const isDirty = (tab: Tab) => tab.saved === null || !jsonEqual(tab.spec, tab.saved.spec);

/** Kapatılınca kaybolacak bir içerik var mı? */
export const hasUnsavedWork = (tab: Tab) => isDirty(tab) && !(tab.saved === null && jsonEqual(tab.spec, emptySpec));

export const tabTitle = (tab: Tab) => tab.saved?.name ?? (tab.spec.url.trim() || t("Yeni istek"));

export const toTabStates = (tabs: Tab[], activeId: string | null): TabState[] =>
  tabs.map((tab) => ({
    id: tab.id,
    request_id: tab.saved?.id ?? null,
    draft: isDirty(tab) ? tab.spec : null,
    active: tab.id === activeId,
  }));

interface TabsState {
  workspaceId: string | null;
  tabs: Tab[];
  activeId: string | null;
  load: (workspaceId: string, restored: RestoredTab[]) => void;
  add: () => void;
  /** İsteği kaydedilmemiş olarak açar; boş bir sekme açıksa onu kullanır. */
  openSpec: (spec: RequestSpec) => void;
  activate: (id: string) => void;
  close: (id: string) => void;
  update: (patch: Partial<RequestSpec>) => void;
  openRequest: (requestId: string) => Promise<void>;
  openFromHistory: (historyId: string) => Promise<void>;
  /** Kayıtlı isteği günceller. */
  save: (tab: Tab) => Promise<void>;
  /** Yeni kaydedilen isteği sekmeye bağlar. */
  attach: (tabId: string, saved: NonNullable<Tab["saved"]>) => void;
  /** Ağaçta değişen adları ve silinen istekleri sekmelere yansıtır. */
  syncTree: (tree: Tree) => void;
  send: () => Promise<void>;
  cancel: () => void;
}

export const useTabs = create<TabsState>()((set, get) => {
  const patchTab = (id: string, patch: Partial<Tab>) =>
    set(({ tabs }) => ({ tabs: tabs.map((tab) => (tab.id === id ? { ...tab, ...patch } : tab)) }));

  const show = (tab: Tab) => set(({ tabs }) => ({ tabs: [...tabs, tab], activeId: tab.id }));

  const release = (tab: Tab) => {
    if (tab.sendingId !== null) void cancelRequest(tab.sendingId);
    if (tab.result !== null) void closeResponse(tab.result.id);
  };

  return {
    workspaceId: null,
    tabs: [],
    activeId: null,
    load: (workspaceId, restored) => {
      get().tabs.forEach(release);
      const tabs = restored.flatMap(({ id, saved, draft, secrets_lost }) => {
        const spec = draft ?? saved?.spec;
        return spec ? [newTab({ id, saved, spec, secretsLost: secrets_lost })] : [];
      });
      if (tabs.length === 0) tabs.push(newTab());
      const active = restored.find((tab) => tab.active)?.id;
      set({
        workspaceId,
        tabs,
        activeId: tabs.find((tab) => tab.id === active)?.id ?? tabs[0]?.id ?? null,
      });
    },
    add: () => show(newTab()),
    openSpec: (spec) => {
      const { tabs, activeId } = get();
      const tab = tabs.find(({ id }) => id === activeId);
      const unused = tab && tab.saved === null && tab.sendingId === null && jsonEqual(tab.spec, emptySpec);
      if (unused) patchTab(tab.id, { spec, secretsLost: false });
      else show(newTab({ spec }));
    },
    activate: (id) => set({ activeId: id }),
    close: (id) => {
      const { tabs, activeId } = get();
      const index = tabs.findIndex((tab) => tab.id === id);
      const closing = tabs[index];
      if (!closing) return;
      release(closing);
      const rest = tabs.filter((tab) => tab.id !== id);
      const neighbour = rest[Math.min(index, rest.length - 1)]?.id ?? null;
      set({ tabs: rest, activeId: activeId === id ? neighbour : activeId });
    },
    update: (patch) => {
      const { tabs, activeId } = get();
      const tab = tabs.find(({ id }) => id === activeId);
      if (tab) patchTab(tab.id, { spec: { ...tab.spec, ...patch }, secretsLost: false });
    },
    openRequest: async (requestId) => {
      const findOpen = () => get().tabs.find((tab) => tab.saved?.id === requestId);
      const open = findOpen();
      if (open) return set({ activeId: open.id });
      const { id, name, spec, docs, secrets_lost } = await getRequest(requestId);
      // Çift tıklamada istek ikinci kez okunmuş olabilir.
      const meanwhile = findOpen();
      if (meanwhile) return set({ activeId: meanwhile.id });
      show(newTab({ saved: { id, name, spec, docs }, spec, secretsLost: secrets_lost }));
    },
    openFromHistory: async (historyId) => {
      const responseId = crypto.randomUUID();
      const { spec, response, error } = await openHistory(historyId, responseId);
      show(
        newTab({
          spec,
          result: response && { id: responseId, response },
          error: error === null ? null : { code: "internal", message: error },
        }),
      );
    },
    save: async (tab) => {
      if (!tab.saved) return;
      await updateRequest(tab.saved.id, tab.spec);
      patchTab(tab.id, { saved: { ...tab.saved, spec: tab.spec } });
    },
    attach: (tabId, saved) => patchTab(tabId, { saved }),
    syncTree: (tree) => {
      const names = new Map(tree.requests.map(({ id, name }) => [id, name]));
      set(({ tabs }) => ({
        tabs: tabs.map((tab) => {
          if (!tab.saved) return tab;
          const name = names.get(tab.saved.id);
          if (name === undefined) return { ...tab, saved: null };
          return name === tab.saved.name ? tab : { ...tab, saved: { ...tab.saved, name } };
        }),
      }));
    },
    send: async () => {
      const { tabs, activeId, workspaceId } = get();
      const tab = tabs.find(({ id }) => id === activeId);
      if (!tab || tab.sendingId !== null || tab.spec.url.trim() === "") return;
      const id = crypto.randomUUID();
      if (tab.result) void closeResponse(tab.result.id);
      patchTab(tab.id, { sendingId: id, result: null, error: null });
      try {
        const { response, history_error } = await sendRequest(id, tab.spec, {
          workspaceId,
          requestId: tab.saved?.id ?? null,
        });
        if (history_error !== null) notify(t("Yanıt geçmişe tam yazılamadı: {error}", { error: history_error }));
        if (get().tabs.some((open) => open.id === tab.id)) {
          patchTab(tab.id, { sendingId: null, result: { id, response } });
        } else {
          void closeResponse(id);
        }
      } catch (error) {
        patchTab(tab.id, { sendingId: null, error: toAppError(error) });
      }
      void useConsole.getState().refresh();
      if (workspaceId !== null) void useHistory.getState().refresh(workspaceId);
    },
    cancel: () => {
      const { tabs, activeId } = get();
      const id = tabs.find((tab) => tab.id === activeId)?.sendingId;
      // Sonucu `send` bildirir: istek "iptal edildi" hatasıyla döner.
      if (id) void cancelRequest(id);
    },
  };
});

export const useActiveTab = () => useTabs(({ tabs, activeId }) => tabs.find((tab) => tab.id === activeId) ?? null);
