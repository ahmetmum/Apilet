import { create } from "zustand";
import { clearConsole, type ConsoleEntry, consoleEntries } from "../../shared/ipc";
import { attempt } from "../../shared/notice";

interface ConsoleState {
  open: boolean;
  entries: ConsoleEntry[];
  toggle: () => void;
  refresh: () => Promise<void>;
  clear: () => Promise<void>;
}

export const useConsole = create<ConsoleState>()((set, get) => ({
  open: false,
  entries: [],
  toggle: () => {
    set(({ open }) => ({ open: !open }));
    void get().refresh();
  },
  refresh: async () => {
    // Kapalıyken okunmaz; kayıtlar Rust tarafında birikir.
    if (!get().open) return;
    const entries = await attempt(consoleEntries);
    if (entries) set({ entries });
  },
  clear: async () => {
    await attempt(clearConsole);
    await get().refresh();
  },
}));
