import { create } from "zustand";
import { errorMessage } from "./ipc";

interface NoticeState {
  message: string | null;
  dismiss: () => void;
}

/** Tek bir yere ait olmayan hatalar; uygulamanın üstünde gösterilir. */
export const useNotice = create<NoticeState>()((set) => ({
  message: null,
  dismiss: () => set({ message: null }),
}));

export const notify = (message: string) => useNotice.setState({ message });

/** İşi çalıştırır; hata olursa bildirir ve `undefined` döner. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work();
  } catch (error) {
    notify(errorMessage(error));
    return undefined;
  }
}
