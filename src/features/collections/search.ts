import type { RequestItem, Tree } from "../../shared/ipc";

export interface SearchHit {
  request: RequestItem;
  /** Koleksiyon ve klasör adları. */
  path: string;
}

const LIMIT = 50;

/** Türkçe büyük-küçük harf farkını ve noktalı-noktasız `i` ayrımını yok sayar. */
const fold = (text: string) => text.toLocaleLowerCase("tr").replaceAll("ı", "i");

/** Bütün sözcükleri yöntem, ad, adres veya yolunda geçen istekler; adında geçenler önce. */
export function searchTree(tree: Tree, query: string): SearchHit[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  const collections = new Map(tree.collections.map(({ id, name }) => [id, name]));
  const folders = new Map(tree.folders.map((folder) => [folder.id, folder]));
  const pathOf = (request: RequestItem) => {
    const names: string[] = [];
    let folder = folders.get(request.folder_id ?? "");
    while (folder) {
      names.unshift(folder.name);
      folder = folders.get(folder.parent_id ?? "");
    }
    return [collections.get(request.collection_id) ?? "", ...names].join(" / ");
  };
  const byName: SearchHit[] = [];
  const others: SearchHit[] = [];
  for (const request of tree.requests) {
    const path = pathOf(request);
    const text = fold(`${request.method} ${request.name} ${request.url} ${path}`);
    if (!words.every((word) => text.includes(word))) continue;
    const name = fold(request.name);
    (words.every((word) => name.includes(word)) ? byName : others).push({ request, path });
  }
  return [...byName, ...others].slice(0, LIMIT);
}
