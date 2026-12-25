import type { NodeKind, NodeRef, Placement, Tree } from "../../shared/ipc";

export type Move =
  | { kind: "collection"; id: string; index: number }
  | { kind: "node"; node: NodeRef; place: Placement; index: number };

export type Zone = "before" | "inside" | "after";

export const samePlace = (a: Placement, b: Placement) =>
  a.collection_id === b.collection_id && a.folder_id === b.folder_id;

/** Klasörün veya isteğin bulunduğu yer. */
function placeOf(tree: Tree, { kind, id }: NodeRef): Placement | null {
  if (kind === "folder") {
    const folder = tree.folders.find((item) => item.id === id);
    return folder ? { collection_id: folder.collection_id, folder_id: folder.parent_id } : null;
  }
  const request = tree.requests.find((item) => item.id === id);
  return request ? { collection_id: request.collection_id, folder_id: request.folder_id } : null;
}

/** Aynı yerdeki aynı türden kayıtların kimlikleri, sırasıyla. */
function siblings(tree: Tree, kind: NodeKind, place: Placement | null): string[] {
  if (kind === "collection") return tree.collections.map(({ id }) => id);
  const items = kind === "folder" ? tree.folders : tree.requests;
  return items
    .map(({ id }) => id)
    .filter((id) => {
      const own = placeOf(tree, { kind, id });
      return own !== null && place !== null && samePlace(own, place);
    });
}

function isInside(tree: Tree, folderId: string | null, ancestorId: string): boolean {
  for (let id = folderId; id !== null; id = tree.folders.find((item) => item.id === id)?.parent_id ?? null) {
    if (id === ancestorId) return true;
  }
  return false;
}

/** Farenin satır içindeki dikey oranına göre bırakma bölgesi. */
export function zoneAt(dragged: NodeKind, over: NodeKind, ratio: number): Zone {
  if (dragged !== over) return "inside";
  if (over === "folder" && ratio >= 0.25 && ratio <= 0.75) return "inside";
  return ratio < 0.5 ? "before" : "after";
}

/** Sürüklenen kaydın bırakıldığında nereye gideceği; geçersizse `null`. */
export function dropMove(tree: Tree, dragged: NodeRef, over: NodeRef, zone: Zone): Move | null {
  if (dragged.id === over.id) return null;
  const nextTo = (place: Placement | null) => {
    const rest = siblings(tree, dragged.kind, place).filter((id) => id !== dragged.id);
    return rest.indexOf(over.id) + (zone === "after" ? 1 : 0);
  };
  if (dragged.kind === "collection") {
    return over.kind === "collection" ? { kind: "collection", id: dragged.id, index: nextTo(null) } : null;
  }

  let place: Placement | null;
  if (over.kind === "collection") {
    place = { collection_id: over.id, folder_id: null };
  } else {
    place = placeOf(tree, over);
    if (place && over.kind === "folder" && zone === "inside") place = { ...place, folder_id: over.id };
  }
  if (!place || (dragged.kind === "folder" && isInside(tree, place.folder_id, dragged.id))) return null;
  const index =
    dragged.kind === over.kind && zone !== "inside"
      ? nextTo(place)
      : siblings(tree, dragged.kind, place).filter((id) => id !== dragged.id).length;
  return { kind: "node", node: dragged, place, index };
}

/** Kaydı kardeşleri arasında bir sıra kaydırır; kenardaysa `null`. */
export function shift(tree: Tree, node: NodeRef, step: -1 | 1): Move | null {
  const place = node.kind === "collection" ? null : placeOf(tree, node);
  const ids = siblings(tree, node.kind, place);
  const index = ids.indexOf(node.id) + step;
  if (index < 0 || index >= ids.length) return null;
  if (node.kind === "collection") return { kind: "collection", id: node.id, index };
  return place && { kind: "node", node, place, index };
}
