import { useState } from "react";
import { t } from "../../shared/i18n";
import {
  createWorkspace,
  deleteWorkspace,
  exportBackup,
  importBackup,
  renameWorkspace,
} from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { confirm, prompt } from "../../shared/ui/dialogs";
import { Menu } from "../../shared/ui/Menu";
import { ImportDialog } from "./ImportDialog";
import { useLibrary } from "./store";

export function WorkspaceSwitcher() {
  const { workspaces, current, open, refreshWorkspaces } = useLibrary();
  const [importing, setImporting] = useState(false);
  if (!current) return null;

  const create = async () => {
    const name = await prompt({ title: t("Yeni workspace"), label: t("Ad"), action: t("Oluştur") });
    if (name !== null) await open((await createWorkspace(name)).id);
  };
  const rename = async () => {
    const name = await prompt({
      title: t("Workspace'i yeniden adlandır"),
      label: t("Ad"),
      action: t("Kaydet"),
      initial: current.name,
    });
    if (name === null) return;
    await renameWorkspace(current.id, name);
    await refreshWorkspaces();
  };
  const remove = async () => {
    const accepted = await confirm({
      title: t('"{name}" silinsin mi?', { name: current.name }),
      text: t("Koleksiyonları, sekmeleri ve geçmişi de silinir. Bu işlem geri alınamaz."),
      action: t("Sil"),
    });
    if (!accepted) return;
    await deleteWorkspace(current.id);
    await open(null);
  };
  const restore = async () => {
    const id = await importBackup();
    if (id !== null) await open(id);
  };

  return (
    <div className="flex items-center gap-1 border-b border-line p-2">
      <select
        aria-label="Workspace"
        className="control flex-1 font-semibold"
        value={current.id}
        onChange={(event) => void attempt(() => open(event.target.value))}
      >
        {workspaces.map(({ id, name }) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
      </select>
      <Menu
        label={t("Workspace işlemleri")}
        items={[
          { label: t("Yeni workspace…"), onSelect: () => void attempt(create) },
          { label: t("Yeniden adlandır…"), onSelect: () => void attempt(rename) },
          { label: t("İçe aktar…"), onSelect: () => setImporting(true) },
          { label: t("Yedek al…"), onSelect: () => void attempt(exportBackup) },
          { label: t("Yedekten yükle…"), onSelect: () => void attempt(restore) },
          { label: t("Sil…"), danger: true, onSelect: () => void attempt(remove) },
        ]}
      />
      {importing && <ImportDialog workspaceId={current.id} onClose={() => setImporting(false)} />}
    </div>
  );
}
