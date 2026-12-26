import { Search, Settings, SquareTerminal, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useAi } from "../features/ai/store";
import { SearchDialog } from "../features/collections/SearchDialog";
import { Sidebar } from "../features/collections/Sidebar";
import { ConsolePanel } from "../features/console/ConsolePanel";
import { useConsole } from "../features/console/store";
import { EnvironmentBar } from "../features/environments/EnvironmentBar";
import { flushTabs, persistTabs } from "../features/request/persistence";
import { RequestPanel } from "../features/request/RequestPanel";
import { SaveDialog } from "../features/request/SaveDialog";
import { useActiveTab, useTabs } from "../features/request/store";
import { TabBar } from "../features/request/TabBar";
import { ResponsePanel } from "../features/response/ResponsePanel";
import { LanguageSwitcher } from "../features/settings/LanguageSwitcher";
import { SettingsDialog } from "../features/settings/SettingsDialog";
import { ThemeSwitcher } from "../features/settings/ThemeSwitcher";
import { useLibrary } from "../features/workspaces/store";
import { t, useLanguage } from "../shared/i18n";
import { attempt, useNotice } from "../shared/notice";
import { DialogHost } from "../shared/ui/dialogs";
import { changeLanguage } from "./language";
import { useTheme } from "./useTheme";

/** Kayıtlı isteği günceller; yeni istekte `false` döner. */
async function saveActive(): Promise<boolean> {
  await flushTabs();
  const { tabs, activeId, save } = useTabs.getState();
  const tab = tabs.find(({ id }) => id === activeId);
  if (!tab?.saved) return tab === undefined;
  await save(tab);
  await useLibrary.getState().refreshTree();
  return true;
}

export function App() {
  const { theme, changeTheme } = useTheme();
  const language = useLanguage((state) => state.language);
  const notice = useNotice();
  const { open: consoleOpen, toggle: toggleConsole } = useConsole();
  const [saving, setSaving] = useState(false);
  const [searching, setSearching] = useState(false);
  const [configuring, setConfiguring] = useState(false);
  const tab = useActiveTab();

  useEffect(() => {
    const stop = persistTabs();
    void attempt(() => useLibrary.getState().open(null)).then(() => {
      // Veritabanı açılamadıysa istek yine de gönderilebilsin.
      const { tabs, add } = useTabs.getState();
      if (tabs.length === 0) add();
      void useAi.getState().load();
    });
    return stop;
  }, []);

  const save = () => void attempt(async () => !(await saveActive()) && setSaving(true));
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.shiftKey || event.altKey) return;
      const action = { s: save, k: () => setSearching(true) }[event.key.toLowerCase()];
      if (!action) return;
      event.preventDefault();
      // Açık bir pencere varken arkadaki sekmeye dokunulmaz.
      if (!document.querySelector("dialog[open]")) action();
    };
    // Kod düzenleyicisi Ctrl+K gibi kısayolları kendisi kullanmadan önce yakalanır.
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center justify-between gap-3 border-b border-line px-4 py-2">
        <h1 className="text-sm font-semibold">Apilet</h1>
        <div className="flex min-w-0 items-center gap-3">
          <button type="button" title={t("Ara (Ctrl+K)")} className="button" onClick={() => setSearching(true)}>
            <Search aria-hidden className="size-4" />
            {t("Ara")}
          </button>
          <EnvironmentBar />
          <button
            type="button"
            aria-pressed={consoleOpen}
            className="button aria-pressed:bg-selected"
            onClick={toggleConsole}
          >
            <SquareTerminal aria-hidden className="size-4" />
            {t("Konsol")}
          </button>
          <LanguageSwitcher value={language} onChange={(next) => void changeLanguage(next)} />
          <ThemeSwitcher value={theme} onChange={changeTheme} />
          <button
            type="button"
            title={t("Uygulama ayarları")}
            aria-label={t("Uygulama ayarları")}
            className="button px-2"
            onClick={() => setConfiguring(true)}
          >
            <Settings aria-hidden className="size-4" />
          </button>
        </div>
      </header>
      {notice.message !== null && (
        <div
          role="alert"
          className="flex items-center justify-between gap-4 border-b border-line bg-danger px-4 py-2 text-danger-ink"
        >
          <span className="select-text">{notice.message}</span>
          <button type="button" aria-label={t("Bildirimi kapat")} className="rounded p-1" onClick={notice.dismiss}>
            <X aria-hidden className="size-4" />
          </button>
        </div>
      )}
      <div className="grid min-h-0 flex-1 grid-cols-[18rem_minmax(0,1fr)]">
        <Sidebar />
        <main className="flex min-h-0 flex-col">
          <TabBar />
          {tab ? (
            <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)] grid-rows-2">
              <RequestPanel tab={tab} onSave={save} />
              <ResponsePanel tab={tab} />
            </div>
          ) : (
            <p className="m-auto text-muted">{t("Açık istek yok. Yeni sekme açın veya soldan bir istek seçin.")}</p>
          )}
        </main>
      </div>
      {consoleOpen && <ConsolePanel />}
      {saving && tab && <SaveDialog tab={tab} onClose={() => setSaving(false)} />}
      {searching && <SearchDialog onClose={() => setSearching(false)} />}
      {configuring && <SettingsDialog onClose={() => setConfiguring(false)} />}
      <DialogHost />
    </div>
  );
}
