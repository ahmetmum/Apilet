import { Plus, X } from "lucide-react";
import { confirm } from "../../shared/ui/dialogs";
import { hasUnsavedWork, isDirty, type Tab, tabTitle, useTabs } from "./store";

async function closeTab(tab: Tab) {
  const accepted =
    !hasUnsavedWork(tab) ||
    (await confirm({
      title: `"${tabTitle(tab)}" kapatılsın mı?`,
      text: "Kaydedilmemiş değişiklikler silinir.",
      action: "Kapat",
    }));
  if (accepted) useTabs.getState().close(tab.id);
}

export function TabBar() {
  const { tabs, activeId, activate, add } = useTabs();
  return (
    <div className="flex items-stretch border-b border-line bg-panel">
      <ul aria-label="Açık istekler" className="flex min-w-0 overflow-x-auto">
        {tabs.map((tab) => {
          const active = tab.id === activeId;
          return (
            <li
              key={tab.id}
              className={`flex max-w-56 min-w-28 items-center border-r border-line ${active ? "bg-page" : "text-muted"}`}
              onAuxClick={(event) => {
                if (event.button === 1) void closeTab(tab);
              }}
            >
              <button
                type="button"
                aria-current={active || undefined}
                title={tabTitle(tab)}
                className="flex min-w-0 flex-1 items-center gap-1.5 py-2 pl-3 outline-accent focus-visible:outline-2"
                onClick={() => activate(tab.id)}
              >
                <span className="font-mono text-[11px] font-semibold text-accent">{tab.spec.method}</span>{" "}
                <span className="truncate">{tabTitle(tab)}</span>
                {isDirty(tab) && (
                  <span role="img" aria-label="kaydedilmedi" className="size-1.5 shrink-0 rounded-full bg-warn" />
                )}
              </button>
              <button
                type="button"
                aria-label={`${tabTitle(tab)} sekmesini kapat`}
                className="m-1 rounded p-1 text-muted outline-accent hover:bg-selected hover:text-ink focus-visible:outline-2"
                onClick={() => void closeTab(tab)}
              >
                <X aria-hidden className="size-3.5" />
              </button>
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        aria-label="Yeni sekme"
        className="px-3 text-muted outline-accent hover:text-ink focus-visible:outline-2"
        onClick={add}
      >
        <Plus aria-hidden className="size-4" />
      </button>
    </div>
  );
}
