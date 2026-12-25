import { expect, test } from "vitest";
import type { Tree } from "../../shared/ipc";
import { searchTree } from "./search";

const request = (id: string, name: string, url: string, folder_id: string | null) => ({
  id,
  name,
  url,
  folder_id,
  collection_id: "k",
  method: "GET",
});

const tree: Tree = {
  collections: [{ id: "k", name: "Servis" }],
  folders: [
    { id: "a", collection_id: "k", parent_id: null, name: "Dış" },
    { id: "b", collection_id: "k", parent_id: "a", name: "İç" },
  ],
  requests: [request("1", "Liste", "http://h/siparis", null), request("2", "SİPARİŞ ılık", "http://h", "b")],
};

const ids = (query: string) => searchTree(tree, query).map((hit) => hit.request.id);

test("ad, adres, yöntem ve yolda arar; adı eşleşenler önce gelir", () => {
  expect(ids("")).toEqual(["1", "2"]);
  expect(ids("sipari")).toEqual(["2", "1"]);
  expect(ids("get dış iç")).toEqual(["2"]);
  expect(ids("ILIK")).toEqual(["2"]);
  expect(ids("yok")).toEqual([]);
  expect(searchTree(tree, "ılık")[0]?.path).toBe("Servis / Dış / İç");
});
