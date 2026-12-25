import { t } from "../../shared/i18n";
import { errorMessage, saveTabs } from "../../shared/ipc";
import { notify } from "../../shared/notice";
import { toTabStates, useTabs } from "./store";

/** Yazarken de bu aralıkla kaydedilir; zorla kapatmada en çok bu kadarı kaybolur. */
const INTERVAL_MS = 300;

let timer: ReturnType<typeof setTimeout> | undefined;
let queue: Promise<void> = Promise.resolve();

/** Bekleyen değişikliği hemen yazar. Yazmalar sıraya girer, birbirini geçemez. */
export function flushTabs(): Promise<void> {
  if (timer === undefined) return queue;
  clearTimeout(timer);
  timer = undefined;
  const { workspaceId, tabs, activeId } = useTabs.getState();
  if (workspaceId === null) return queue;
  const states = toTabStates(tabs, activeId);
  queue = queue
    .then(() => saveTabs(workspaceId, states))
    .catch((error: unknown) => notify(t("Sekmeler kaydedilemedi: {error}", { error: errorMessage(error) })));
  return queue;
}

/** Sekme değişikliklerini izlemeye başlar; durduran işlevi döndürür. */
export function persistTabs(): () => void {
  const onHide = () => void flushTabs();
  window.addEventListener("pagehide", onHide);
  const unsubscribe = useTabs.subscribe((state, previous) => {
    // Workspace değişiminde gelen sekmeler zaten kayıtlıdır.
    if (state.workspaceId !== previous.workspaceId) return;
    const unchanged =
      state.activeId === previous.activeId &&
      state.tabs.length === previous.tabs.length &&
      state.tabs.every((tab, index) => {
        const before = previous.tabs[index];
        return tab.id === before?.id && tab.spec === before.spec && tab.saved === before.saved;
      });
    if (!unchanged) timer ??= setTimeout(() => void flushTabs(), INTERVAL_MS);
  });
  return () => {
    unsubscribe();
    window.removeEventListener("pagehide", onHide);
  };
}
