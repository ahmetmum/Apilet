import { expect, test } from "vitest";
import type { NodeRef, Tree } from "../../shared/ipc";
import { dropMove, shift, zoneAt } from "./moves";

const tree: Tree = {
  collections: [
    { id: "K1", name: "K1" },
    { id: "K2", name: "K2" },
  ],
  folders: [
    { id: "F1", collection_id: "K1", parent_id: null, name: "F1" },
    { id: "F2", collection_id: "K1", parent_id: null, name: "F2" },
    { id: "F1a", collection_id: "K1", parent_id: "F1", name: "F1a" },
  ],
  requests: ["a", "b", "c"].map((id) => ({
    id,
    collection_id: "K1",
    folder_id: null,
    name: id,
    method: "GET",
    url: "",
  })),
};
const ref = (kind: NodeRef["kind"], id: string): NodeRef => ({ kind, id });
const root = { collection_id: "K1", folder_id: null };

test("istek, diğer isteğin önüne veya arkasına gider", () => {
  const a = ref("request", "a");
  expect(dropMove(tree, a, ref("request", "c"), "before")).toMatchObject({ place: root, index: 1 });
  expect(dropMove(tree, a, ref("request", "c"), "after")).toMatchObject({ place: root, index: 2 });
  expect(dropMove(tree, ref("request", "c"), a, "before")).toMatchObject({ index: 0 });
  expect(dropMove(tree, a, a, "before")).toBeNull();
});

test("klasörün ve koleksiyonun içine bırakılır", () => {
  expect(dropMove(tree, ref("request", "a"), ref("folder", "F1a"), "inside")).toMatchObject({
    place: { collection_id: "K1", folder_id: "F1a" },
    index: 0,
  });
  expect(dropMove(tree, ref("folder", "F1"), ref("collection", "K2"), "inside")).toMatchObject({
    place: { collection_id: "K2", folder_id: null },
    index: 0,
  });
  expect(dropMove(tree, ref("folder", "F1a"), ref("folder", "F2"), "after")).toMatchObject({
    place: root,
    index: 2,
  });
});

test("klasör kendi altına taşınamaz", () => {
  const folder = ref("folder", "F1");
  expect(dropMove(tree, folder, ref("folder", "F1a"), "inside")).toBeNull();
  expect(dropMove(tree, folder, ref("folder", "F1a"), "before")).toBeNull();
});

test("koleksiyon yalnızca koleksiyonların arasına gider", () => {
  const collection = ref("collection", "K1");
  expect(dropMove(tree, collection, ref("collection", "K2"), "after")).toMatchObject({ index: 1 });
  expect(dropMove(tree, collection, ref("folder", "F1"), "inside")).toBeNull();
});

test("menüden kaydırma kenarda durur", () => {
  expect(shift(tree, ref("request", "b"), -1)).toMatchObject({ index: 0 });
  expect(shift(tree, ref("request", "c"), 1)).toBeNull();
  expect(shift(tree, ref("collection", "K1"), 1)).toMatchObject({ index: 1 });
});

test("bırakma bölgesi satırdaki konuma bağlıdır", () => {
  expect([0.1, 0.5, 0.9].map((ratio) => zoneAt("folder", "folder", ratio))).toEqual(["before", "inside", "after"]);
  expect([0.4, 0.6].map((ratio) => zoneAt("request", "request", ratio))).toEqual(["before", "after"]);
  expect(zoneAt("request", "folder", 0.1)).toBe("inside");
});
