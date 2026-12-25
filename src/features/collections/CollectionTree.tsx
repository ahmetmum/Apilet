import { ChevronDown, ChevronRight, FolderClosed, FolderTree, Library, Plus } from "lucide-react";
import { type DragEvent, type ReactNode, useState } from "react";
import { t } from "../../shared/i18n";
import {
  createCollection,
  createFolder,
  createRequest,
  deleteNode,
  exportCollection,
  moveCollection,
  moveNode,
  type NodeRef,
  type Placement,
  renameNode,
} from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { confirm, prompt } from "../../shared/ui/dialogs";
import { EmptyState } from "../../shared/ui/EmptyState";
import { Menu, type MenuItem } from "../../shared/ui/Menu";
import { emptySpec, useActiveTab, useTabs } from "../request/store";
import { useLibrary } from "../workspaces/store";
import { dropMove, type Move, samePlace, shift, type Zone, zoneAt } from "./moves";

/** İşi yapar, sonra ağacı yeniden okur; hata olursa bildirir. */
const change = (work: () => Promise<unknown>) =>
  attempt(async () => {
    await work();
    await useLibrary.getState().refreshTree();
  });

const applyMove = (move: Move | null) => {
  if (!move) return;
  void change(() =>
    move.kind === "collection"
      ? moveCollection(move.id, move.index)
      : moveNode(move.node, move.place, move.index),
  );
};

const rename = (node: NodeRef, initial: string) =>
  attempt(async () => {
    const name = await prompt({ title: t("Yeniden adlandır"), label: t("Ad"), action: t("Kaydet"), initial });
    if (name !== null) await change(() => renameNode(node, name));
  });

const remove = (node: NodeRef, name: string) =>
  attempt(async () => {
    const accepted = await confirm({
      title: t('"{name}" silinsin mi?', { name }),
      text: node.kind === "request" ? t("Bu işlem geri alınamaz.") : t("İçindekiler de silinir. Bu işlem geri alınamaz."),
      action: t("Sil"),
    });
    if (accepted) await change(() => deleteNode(node));
  });

const addFolder = (place: Placement) =>
  attempt(async () => {
    const name = await prompt({ title: t("Yeni klasör"), label: t("Ad"), action: t("Oluştur") });
    if (name !== null) await change(() => createFolder(place, name));
  });

const addRequest = (place: Placement) =>
  attempt(async () => {
    const name = await prompt({ title: t("Yeni istek"), label: t("Ad"), action: t("Oluştur") });
    if (name === null) return;
    const id = await createRequest(place, name, emptySpec);
    await useLibrary.getState().refreshTree();
    await useTabs.getState().openRequest(id);
  });

export function CollectionTree() {
  const { current, tree } = useLibrary();
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [dragged, setDragged] = useState<NodeRef | null>(null);
  const [over, setOver] = useState<{ id: string; zone: Zone } | null>(null);
  const activeRequestId = useActiveTab()?.saved?.id;
  if (!current) return null;

  const toggle = (id: string) =>
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const addCollection = () =>
    attempt(async () => {
      const name = await prompt({ title: t("Yeni koleksiyon"), label: t("Ad"), action: t("Oluştur") });
      if (name !== null) await change(() => createCollection(current.id, name));
    });

  const locate = (event: DragEvent, node: NodeRef) => {
    if (!dragged) return null;
    const box = event.currentTarget.getBoundingClientRect();
    const zone = zoneAt(dragged.kind, node.kind, (event.clientY - box.top) / box.height);
    const move = dropMove(tree, dragged, node, zone);
    return move && { zone, move };
  };

  const row = (node: NodeRef, name: string, depth: number, content: ReactNode, extra: MenuItem[] = []) => {
    const zone = over?.id === node.id ? over.zone : null;
    return (
      <div
        draggable
        onDragStart={(event) => {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", name);
          setDragged(node);
        }}
        onDragEnd={() => {
          setDragged(null);
          setOver(null);
        }}
        onDragOver={(event) => {
          const target = locate(event, node);
          if (target) event.preventDefault();
          setOver(target && { id: node.id, zone: target.zone });
        }}
        onDrop={(event) => {
          event.preventDefault();
          applyMove(locate(event, node)?.move ?? null);
          setDragged(null);
          setOver(null);
        }}
        className={`flex items-center gap-1 rounded border-y-2 border-transparent pr-1 hover:bg-selected ${
          activeRequestId === node.id || zone === "inside" ? "bg-selected" : ""
        } ${zone === "before" ? "border-t-accent" : ""} ${zone === "after" ? "border-b-accent" : ""}`}
        style={{ paddingLeft: depth * 14 }}
      >
        {content}
        <Menu
          label={t("{name} işlemleri", { name })}
          items={[
            ...extra,
            { label: t("Yeniden adlandır…"), onSelect: () => void rename(node, name) },
            {
              label: t("Yukarı taşı"),
              disabled: shift(tree, node, -1) === null,
              onSelect: () => applyMove(shift(tree, node, -1)),
            },
            {
              label: t("Aşağı taşı"),
              disabled: shift(tree, node, 1) === null,
              onSelect: () => applyMove(shift(tree, node, 1)),
            },
            { label: t("Sil…"), danger: true, onSelect: () => void remove(node, name) },
          ]}
        />
      </div>
    );
  };

  const branch = (node: NodeRef, name: string, inside: Placement, depth: number) => {
    const open = !collapsed.has(node.id);
    const Chevron = open ? ChevronDown : ChevronRight;
    const Icon = node.kind === "collection" ? Library : FolderClosed;
    return (
      <li key={node.id}>
        {row(
          node,
          name,
          depth,
          <button
            type="button"
            aria-expanded={open}
            className="flex min-w-0 flex-1 items-center gap-1.5 rounded py-1 text-left outline-accent focus-visible:outline-2"
            onClick={() => toggle(node.id)}
          >
            <Chevron aria-hidden className="size-3.5 shrink-0 text-muted" />
            <Icon aria-hidden className="size-4 shrink-0 text-muted" />
            <span className="truncate">{name}</span>
          </button>,
          [
            { label: t("İstek ekle…"), onSelect: () => void addRequest(inside) },
            { label: t("Klasör ekle…"), onSelect: () => void addFolder(inside) },
            ...(node.kind === "collection"
              ? [
                  {
                    label: t("Dışa aktar…"),
                    onSelect: () => void attempt(() => exportCollection(current.id, node.id)),
                  },
                ]
              : []),
          ],
        )}
        {open && level(inside, depth + 1)}
      </li>
    );
  };

  const level = (place: Placement, depth: number): ReactNode => (
    <ul>
      {tree.folders
        .filter((item) => samePlace({ collection_id: item.collection_id, folder_id: item.parent_id }, place))
        .map((item) =>
          branch({ kind: "folder", id: item.id }, item.name, { ...place, folder_id: item.id }, depth),
        )}
      {tree.requests
        .filter((item) => samePlace(item, place))
        .map((item) => (
          <li key={item.id}>
            {row(
              { kind: "request", id: item.id },
              item.name,
              depth,
              <button
                type="button"
                className="flex min-w-0 flex-1 items-center gap-2 rounded py-1 pl-5 text-left outline-accent focus-visible:outline-2"
                onClick={() => void attempt(() => useTabs.getState().openRequest(item.id))}
              >
                <span className="shrink-0 font-mono text-[11px] font-semibold text-accent">{item.method}</span>{" "}
                <span className="truncate">{item.name}</span>
              </button>,
            )}
          </li>
        ))}
    </ul>
  );

  return (
    <div className="flex h-full flex-col gap-2">
      <button type="button" className="button self-start" onClick={() => void addCollection()}>
        <Plus aria-hidden className="size-4" />
        {t("Koleksiyon")}
      </button>
      {tree.collections.length === 0 ? (
        <EmptyState icon={FolderTree} title={t("Koleksiyon yok")} description={t("Ctrl+S ile kaydettiğiniz istekler burada durur.")} />
      ) : (
        <ul>
          {tree.collections.map(({ id, name }) =>
            branch({ kind: "collection", id }, name, { collection_id: id, folder_id: null }, 0),
          )}
        </ul>
      )}
    </div>
  );
}
