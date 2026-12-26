import { create } from "zustand";
import { type AiSettings, getAiSettings } from "../../shared/ipc";
import { attempt } from "../../shared/notice";

interface AiState {
  /** Girilmediyse `null`; yapay zekâ düğmeleri o zaman hiç görünmez. */
  settings: AiSettings | null;
  load: () => Promise<void>;
}

export const useAi = create<AiState>()((set) => ({
  settings: null,
  load: async () => {
    const settings = await attempt(getAiSettings);
    if (settings !== undefined) set({ settings });
  },
}));

export const useAiReady = () => useAi(({ settings }) => settings !== null && settings.model !== "");
