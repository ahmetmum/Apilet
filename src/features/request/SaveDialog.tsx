import { useState } from "react";
import { t } from "../../shared/i18n";
import { createCollection, createRequest, type Placement, type Tree } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useLibrary } from "../workspaces/store";
import { type Tab, tabTitle, useTabs } from "./store";

interface Target {
  label: string;
  place: Placement;
}

/** Koleksiyonları ve klasörleri tam yollarıyla listeler. */
function targets(tree: Tree): Target[] {
  const inside = (place: Placement, path: string): Target[] => [
    { label: path, place },
    ...tree.folders
      .filter((item) => item.collection_id === place.collection_id && item.parent_id === place.folder_id)
      .flatMap((item) => inside({ ...place, folder_id: item.id }, `${path} / ${item.name}`)),
  ];
  return tree.collections.flatMap(({ id, name }) => inside({ collection_id: id, folder_id: null }, name));
}

const NEW = "new";

export function SaveDialog({ tab, onClose }: { tab: Tab; onClose: () => void }) {
  const { current, tree, refreshTree } = useLibrary();
  const options = targets(tree);
  const [name, setName] = useState(tab.saved === null ? tabTitle(tab) : tab.saved.name);
  const [target, setTarget] = useState(options.length === 0 ? NEW : "0");
  const [collection, setCollection] = useState(t("Koleksiyon"));
  if (!current) return null;

  const save = async () => {
    const place = options[Number(target)]?.place ?? {
      collection_id: await createCollection(current.id, collection),
      folder_id: null,
    };
    const { spec } = tab;
    const id = await createRequest(place, name.trim(), spec);
    useTabs.getState().attach(tab.id, { id, name: name.trim(), spec, docs: null });
    onClose();
    await refreshTree();
  };

  return (
    <Modal
      title={t("İsteği kaydet")}
      confirmLabel={t("Kaydet")}
      confirmDisabled={name.trim() === "" || (target === NEW && collection.trim() === "")}
      onConfirm={() => void attempt(save)}
      onCancel={onClose}
    >
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">{t("Ad")}</span>
        <input autoFocus className="control" value={name} onChange={(event) => setName(event.target.value)} />
      </label>
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">{t("Yer")}</span>
        <select className="control" value={target} onChange={(event) => setTarget(event.target.value)}>
          {options.map(({ label }, index) => (
            <option key={index} value={index}>
              {label}
            </option>
          ))}
          <option value={NEW}>{t("Yeni koleksiyon…")}</option>
        </select>
      </label>
      {target === NEW && (
        <label className="flex flex-col gap-1.5">
          <span className="text-muted">{t("Koleksiyon adı")}</span>
          <input className="control" value={collection} onChange={(event) => setCollection(event.target.value)} />
        </label>
      )}
    </Modal>
  );
}
