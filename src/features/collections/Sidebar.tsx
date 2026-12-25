import { t } from "../../shared/i18n";
import { Tabs } from "../../shared/ui/Tabs";
import { HistoryList } from "../history/HistoryList";
import { WorkspaceSwitcher } from "../workspaces/WorkspaceSwitcher";
import { CollectionTree } from "./CollectionTree";

export function Sidebar() {
  return (
    <nav aria-label={t("Kenar çubuğu")} className="flex min-h-0 flex-col border-r border-line bg-panel">
      <WorkspaceSwitcher />
      <Tabs
        label={t("Kenar çubuğu bölümleri")}
        items={[
          { value: "collections", label: t("Koleksiyonlar"), content: <CollectionTree /> },
          { value: "history", label: t("Geçmiş"), content: <HistoryList /> },
        ]}
      />
    </nav>
  );
}
