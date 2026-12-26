import { create } from "zustand";
import { type HistoryItem, listHistory } from "../../shared/ipc";
import { attempt } from "../../shared/notice";

interface HistoryState {
  /** Kayıtların ait olduğu workspace; hiç okunmadıysa `null`. */
  workspaceId: string | null;
  items: HistoryItem[];
  refresh: (workspaceId: string) => Promise<void>;
}

export const useHistory = create<HistoryState>()((set) => ({
  workspaceId: null,
  items: [],
  refresh: async (workspaceId) => {
    const items = await attempt(() => listHistory(workspaceId));
    if (items) set({ workspaceId, items });
  },
}));
