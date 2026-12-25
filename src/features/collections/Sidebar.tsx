import { Tabs } from "../../shared/ui/Tabs";
import { HistoryList } from "../history/HistoryList";
import { WorkspaceSwitcher } from "../workspaces/WorkspaceSwitcher";
import { CollectionTree } from "./CollectionTree";

export function Sidebar() {
  return (
    <nav aria-label="Kenar çubuğu" className="flex min-h-0 flex-col border-r border-line bg-panel">
      <WorkspaceSwitcher />
      <Tabs
        label="Kenar çubuğu bölümleri"
        items={[
          { value: "collections", label: "Koleksiyonlar", content: <CollectionTree /> },
          { value: "history", label: "Geçmiş", content: <HistoryList /> },
        ]}
      />
    </nav>
  );
}
