import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { FieldDocs, RequestDocs, RequestSpec } from "../../shared/ipc";
import { RequestPanel } from "./RequestPanel";
import { emptySpec, useActiveTab, useTabs } from "./store";
import { checkJson, checkText } from "./validation";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const field = (name: string, kind: string, patch: Partial<FieldDocs> = {}): FieldDocs => ({
  name,
  kind,
  format: "",
  allowed: [],
  required: false,
  description: "",
  ...patch,
});

const docs: RequestDocs = {
  description: "Siparişleri verir",
  parameters: [{ place: "query", field: field("sayfa", "integer", { required: true, description: "Sayfa no" }) }],
  body_description: "",
  body: [field("tutar", "number")],
  responses: [
    { status: "200", description: "Tamam", media_type: "application/json", example: '{"a": 1}', generated: true, fields: [] },
    { status: "404", description: "Bulunamadı", media_type: "", example: "", generated: false, fields: [] },
  ],
};

function Panel() {
  const tab = useActiveTab();
  return tab && <RequestPanel tab={tab} onSave={() => {}} />;
}

function open(spec: Partial<RequestSpec>, saved: RequestDocs | null) {
  const full = { ...emptySpec, ...spec };
  useTabs.setState({ workspaceId: null, tabs: [], activeId: null });
  useTabs.getState().add();
  const id = useTabs.getState().activeId ?? "";
  useTabs.getState().update(full);
  useTabs.getState().attach(id, { id: "r", name: "R", spec: full, docs: saved });
  render(<Panel />);
}

beforeEach(() => useTabs.setState({ workspaceId: null, tabs: [], activeId: null }));

test("metin değer belgedeki türe göre denetlenir", () => {
  const cases: [string, string, boolean][] = [
    ["integer", "12", true],
    ["integer", "-3", true],
    ["integer", "1.5", false],
    ["integer", "abc", false],
    ["integer", "", true],
    ["integer", "{{sayfa}}", true],
    ["number", "1.5e3", true],
    ["number", "12,5", false],
    ["boolean", "true", true],
    ["boolean", "evet", false],
    ["integer[]", "1, 2", true],
    ["integer[]", "1,x", false],
    ["string", "12", true],
    ["integer | string", "x", true],
    ["", "x", true],
  ];
  for (const [kind, text, valid] of cases) {
    expect(checkText(field("a", kind), text) === null, `${kind}: ${text}`).toBe(valid);
  }
  expect(checkText(field("a", "string", { allowed: ["tr", "en"] }), "de")).toBe("İzin verilen değerler: tr, en");
});

test("JSON gövdede uymayan alanlar yoluyla bildirilir", () => {
  const fields = [
    field("no", "integer"),
    field("ad", "string"),
    field("dil", "string", { allowed: ["tr", "en"] }),
    field("satir", "object[]"),
    field("satir[].adet", "integer"),
    field("kod", "integer[]"),
  ];
  const paths = (text: string) => checkJson(fields, text).map(({ path }) => path);
  expect(paths('{"no": "5", "ad": 1, "dil": "de", "satir": [{"adet": 1}, {"adet": "x"}], "kod": [1, "2"]}')).toEqual([
    "no",
    "ad",
    "dil",
    "satir[1].adet",
    "kod",
  ]);
  expect(paths('{"no": {{no}}, "ad": "{{ad}}", "dil": null, "satir": [], "baska": 1}')).toEqual([]);
  expect(paths('{"satir": 1}')).toEqual(["satir"]);
  expect(paths("{bozuk")).toEqual([]);
  expect(checkJson([field("[].no", "integer")], '[{"no": "a"}]')).toEqual([
    { path: "[0].no", message: "Tam sayı bekleniyor" },
  ]);
});

test("sayısal parametreye harf girilince uyarır, düzeltilince uyarı kalkar", async () => {
  open({ params: [{ enabled: true, key: "sayfa", value: "1" }] }, docs);
  const value = screen.getByRole("textbox", { name: "Parametre 1 değeri" });
  expect(screen.queryByRole("status")).toBeNull();
  await userEvent.type(value, "x");
  expect(screen.getByRole("status")).toHaveTextContent("sayfa: Tam sayı bekleniyor");
  // Uyarı odağı bozmaz ve göndermeyi engellemez.
  expect(value).toHaveFocus();
  await userEvent.type(value, "{Backspace}");
  expect(screen.queryByRole("status")).toBeNull();
});

test("Belge sekmesi açıklamaları, parametreleri ve yanıtları gösterir", async () => {
  open({ body: { type: "json", text: '{"tutar": "çok"}' } }, docs);
  await userEvent.click(screen.getByRole("tab", { name: "Gövde" }));
  expect(screen.getByRole("status")).toHaveTextContent("tutar: Sayı bekleniyor");

  await userEvent.click(screen.getByRole("tab", { name: "Belge" }));
  const panel = screen.getByRole("tabpanel");
  expect(panel).toHaveTextContent("Siparişleri verir");
  expect(within(panel).getByRole("row", { name: /sayfa.*zorunlu.*integer.*Sayfa no/ })).toBeVisible();
  expect(within(panel).getByLabelText("200 yanıt örneği")).toHaveTextContent('{"a": 1}');
  expect(panel).toHaveTextContent("Şemadan üretilen örnek");
  expect(panel).toHaveTextContent("404 Bulunamadı");
});

test("belgesi olmayan istekte açıklayıcı boş durum görünür", async () => {
  open({}, null);
  await userEvent.click(screen.getByRole("tab", { name: "Belge" }));
  expect(screen.getByRole("tabpanel")).toHaveTextContent("Belge yok");
});
