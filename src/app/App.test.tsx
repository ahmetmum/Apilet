import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useAi } from "../features/ai/store";
import { useConsole } from "../features/console/store";
import { useEnvironments } from "../features/environments/store";
import { useHistory } from "../features/history/store";
import { flushTabs } from "../features/request/persistence";
import { emptySpec, useTabs } from "../features/request/store";
import { emptyTree, useLibrary } from "../features/workspaces/store";
import type { RequestSpec, Tree } from "../shared/ipc";
import { useNotice } from "../shared/notice";
import { App } from "./App";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

type Args = Record<string, unknown>;

const workspace = { id: "w", name: "İş" };
const spec = (url: string): RequestSpec => ({ ...emptySpec, url });
const tree: Tree = {
  collections: [{ id: "k", name: "Servisler" }],
  folders: [],
  requests: [{ id: "r", collection_id: "k", folder_id: null, name: "Liste", method: "GET", url: "http://h/kisiler" }],
};

let handlers: Record<string, (args: Args) => unknown>;

const calls = (command: string) =>
  invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args as Args);

beforeEach(() => {
  handlers = {
    get_ai_settings: () => null,
    get_theme: () => "system",
    set_theme: () => null,
    open_workspace: () => ({ workspace, environment_id: null, tree: emptyTree, tabs: [] }),
    list_workspaces: () => [workspace],
    list_history: () => [],
    get_history_limit: () => 500,
    save_tabs: () => null,
    list_environments: () => [],
    preview_variables: () => [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args: Args) => {
    const handler = handlers[command];
    if (!handler) throw new Error(`beklenmeyen komut: ${command}`);
    return handler(args);
  });
  delete document.documentElement.dataset.theme;
  useTabs.setState({ workspaceId: null, tabs: [], activeId: null });
  useLibrary.setState({ workspaces: [], current: null, tree: emptyTree });
  useEnvironments.setState({ environments: [], activeId: null, previews: new Map() });
  useHistory.setState({ workspaceId: null, items: [] });
  useAi.setState({ settings: null });
  useConsole.setState({ open: false, entries: [] });
  useNotice.setState({ message: null });
});
afterEach(flushTabs);

test("boş uygulamada bölgeleri ve bir boş sekme gösterir", async () => {
  render(<App />);
  expect(await screen.findByRole("region", { name: "İstek" })).toBeVisible();
  expect(screen.getByRole("navigation", { name: "Kenar çubuğu" })).toBeVisible();
  expect(screen.getByRole("region", { name: "Yanıt" })).toBeVisible();
  expect(screen.getByRole("combobox", { name: "Workspace" })).toHaveDisplayValue("İş");
});

test("genel akış yalnızca koleksiyonu ve geçmişi olmayan workspace'te görünür", async () => {
  const { unmount } = render(<App />);
  expect(within(await screen.findByRole("list", { name: "Genel akış" })).getAllByRole("listitem")).toHaveLength(4);
  unmount();

  handlers.open_workspace = () => ({ workspace, environment_id: null, tree, tabs: [] });
  render(<App />);
  expect(await screen.findByText("Yanıt yok")).toBeVisible();
  await waitFor(() => expect(useHistory.getState().workspaceId).toBe("w"));
  expect(screen.queryByRole("list", { name: "Genel akış" })).toBeNull();
});

test("temayı uygular ve kaydeder", async () => {
  handlers.get_theme = () => "dark";
  render(<App />);
  await waitFor(() => expect(screen.getByRole("radio", { name: "Koyu tema" })).toBeChecked());
  expect(document.documentElement.dataset.theme).toBe("dark");
  await userEvent.click(screen.getByRole("radio", { name: "Açık tema" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(calls("set_theme")).toEqual([{ theme: "light" }]);
  await userEvent.click(screen.getByRole("radio", { name: "Sistem teması" }));
  expect(document.documentElement.dataset.theme).toBeUndefined();
});

test("veritabanı açılamazsa hatayı gösterir, istek yazılabilir", async () => {
  invoke.mockRejectedValue({ code: "storage", message: "Veritabanı hatası" });
  render(<App />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Veritabanı hatası");
  expect(await screen.findByRole("textbox", { name: "URL" })).toBeEnabled();
});

test("sekmeleri ve taslakları geri yükler, değişikliği kaydeder", async () => {
  handlers.open_workspace = () => ({
    workspace,
    environment_id: null,
    tree,
    tabs: [
      { id: "1", saved: null, draft: spec("http://taslak"), active: false, secrets_lost: false },
      {
        id: "2",
        saved: { id: "r", name: "Liste", spec: spec("http://kayitli"), docs: null, secrets_lost: false },
        draft: null,
        active: true,
        secrets_lost: true,
      },
    ],
  });
  render(<App />);
  const url = await screen.findByRole("textbox", { name: "URL" });
  expect(url).toHaveValue("http://kayitli");
  expect(screen.getByRole("alert")).toHaveTextContent("çözülemedi");
  expect(screen.getAllByRole("img", { name: "kaydedilmedi" })).toHaveLength(1);
  expect(calls("save_tabs")).toHaveLength(0);

  await userEvent.type(url, "/x");
  await waitFor(() => expect(calls("save_tabs")).not.toHaveLength(0));
  await flushTabs();
  expect(calls("save_tabs").at(-1)).toEqual({
    workspaceId: "w",
    tabs: [
      { id: "1", request_id: null, draft: spec("http://taslak"), active: false },
      { id: "2", request_id: "r", draft: spec("http://kayitli/x"), active: true },
    ],
  });
});

test("Ctrl+S yeni isteği yeni koleksiyona, sonra yerinde kaydeder", async () => {
  handlers.create_collection = () => "k";
  handlers.create_request = () => "r";
  handlers.update_request = () => null;
  handlers.get_tree = () => tree;
  render(<App />);
  const url = await screen.findByRole("textbox", { name: "URL" });
  await userEvent.type(url, "http://a");
  await userEvent.keyboard("{Control>}s{/Control}");
  const dialog = await screen.findByRole("dialog", { name: "İsteği kaydet" });
  const name = within(dialog).getByRole("textbox", { name: "Ad" });
  await userEvent.clear(name);
  await userEvent.type(name, "Liste{Enter}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(calls("create_request")).toEqual([
    { place: { collection_id: "k", folder_id: null }, name: "Liste", spec: spec("http://a") },
  ]);
  // Biri ağaçta, biri sekme çubuğunda.
  await waitFor(() => expect(screen.getAllByRole("button", { name: "GET Liste" })).toHaveLength(2));
  expect(screen.queryByRole("img", { name: "kaydedilmedi" })).toBeNull();

  await userEvent.type(url, "/b");
  await userEvent.keyboard("{Control>}s{/Control}");
  await waitFor(() => expect(calls("update_request")).toEqual([{ id: "r", spec: spec("http://a/b") }]));
});

test("kaydedilmemiş sekme onaysız kapanmaz", async () => {
  render(<App />);
  await userEvent.type(await screen.findByRole("textbox", { name: "URL" }), "http://a");
  const close = () => userEvent.click(screen.getByRole("button", { name: /sekmesini kapat/ }));
  await close();
  await userEvent.click(await screen.findByRole("button", { name: "Vazgeç" }));
  expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://a");
  await close();
  await userEvent.click(await screen.findByRole("button", { name: "Kapat" }));
  expect(await screen.findByText(/Açık istek yok/)).toBeVisible();
});

test("ağaçta silinen isteğin sekmesi taslak olarak kalır", async () => {
  handlers.open_workspace = () => ({ workspace, environment_id: null, tree, tabs: [] });
  handlers.get_request = () => ({ id: "r", name: "Liste", spec: spec("http://a"), secrets_lost: false });
  handlers.delete_node = () => null;
  handlers.get_tree = () => ({ ...tree, requests: [] });
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "GET Liste" }));
  await waitFor(() => expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://a"));
  await userEvent.click(screen.getByRole("button", { name: "Liste işlemleri" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Sil…" }));
  await userEvent.click(await screen.findByRole("button", { name: "Sil" }));
  await waitFor(() => expect(screen.queryByRole("button", { name: "GET Liste" })).toBeNull());
  expect(calls("delete_node")).toEqual([{ node: { kind: "request", id: "r" } }]);
  expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://a");
});

test("istek sürüklenip başka koleksiyona bırakılır", async () => {
  const two = { ...tree, collections: [...tree.collections, { id: "k2", name: "Diğer" }] };
  handlers.open_workspace = () => ({ workspace, environment_id: null, tree: two, tabs: [] });
  handlers.move_node = () => null;
  handlers.get_tree = () => two;
  render(<App />);
  const dataTransfer = { setData: () => {}, effectAllowed: "" };
  fireEvent.dragStart(await screen.findByRole("button", { name: "GET Liste" }), { dataTransfer });
  const target = screen.getByRole("button", { name: "Diğer" });
  fireEvent.dragOver(target, { dataTransfer });
  fireEvent.drop(target, { dataTransfer });
  await waitFor(() =>
    expect(calls("move_node")).toEqual([
      { node: { kind: "request", id: "r" }, place: { collection_id: "k2", folder_id: null }, index: 0 },
    ]),
  );
});

test("konsol adımları header ve sürelerle listeler", async () => {
  const hop = {
    method: "GET",
    url: "http://a/",
    request_headers: [{ name: "authorization", value: "Bearer ••••••" }],
    status: 302,
    http_version: "HTTP/1.1",
    response_headers: [],
    timings: { reused: false, dns_ms: 1.5, connect_ms: 2, tls_ms: null, wait_ms: 30, download_ms: null },
  };
  handlers.console_entries = () => [
    { id: "1", started_at: 0, hops: [hop, { ...hop, url: "http://a/son", status: 200 }], error: null },
  ];
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: "Konsol" }));
  const panel = screen.getByRole("region", { name: "Konsol" });
  expect(await within(panel).findByText(/http:\/\/a\/son/)).toBeVisible();
  expect(within(panel).getAllByText("DNS 1,5 ms · Bağlantı 2 ms · Bekleme 30 ms")).toHaveLength(2);
  expect(within(panel).getAllByText(/Bearer ••••••/)).toHaveLength(2);
});

test("geçmiş kaydı yeni sekmede açılır", async () => {
  handlers.list_history = () => [
    { id: "h", method: "GET", url: "http://eski", status: 200, error: null, created_at: 0 },
  ];
  handlers.open_history = () => ({
    spec: spec("http://eski"),
    error: null,
    response: {
      status: 200,
      status_text: "",
      http_version: "",
      final_url: "http://eski",
      headers: [],
      redirects: [],
      duration_ms: 1,
      size_bytes: 9,
      kind: "not_stored",
    },
  });
  render(<App />);
  await userEvent.click(await screen.findByRole("tab", { name: "Geçmiş" }));
  await userEvent.click(await screen.findByRole("button", { name: /http:\/\/eski/ }));
  await waitFor(() => expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://eski"));
  expect(await screen.findByText(/Gövde geçmişe kaydedilmedi/)).toBeVisible();
});

const environment = { id: "e", name: "Test", color: "#15803d" };

test("ortam seçilir, workspace için kaydedilir ve değerler yenilenir", async () => {
  let active: string | null = null;
  handlers.list_environments = () => [environment];
  handlers.set_active_environment = ({ environmentId }) => {
    active = environmentId as string | null;
  };
  handlers.preview_variables = () => [
    active === null
      ? { key: "host", layer: "global", value: "genel", error: null }
      : { key: "host", layer: "workspace_environment", value: "test-sunucu", error: null },
  ];
  render(<App />);
  const url = await screen.findByRole("textbox", { name: "URL" });
  await userEvent.type(url, "http://{{{{host}}/{{{{yok}}");
  expect(url).toHaveValue("http://{{host}}/{{yok}}");
  // Yazarken fare zaten üzerindedir; ipucu yeniden gelince açılır.
  await userEvent.unhover(url);
  await userEvent.hover(url);
  const tooltip = () => screen.findByRole("tooltip");
  expect(await tooltip()).toHaveTextContent("genel");
  expect(await tooltip()).toHaveTextContent("Global, tüm ortamlar");
  expect(await tooltip()).toHaveTextContent("Tanımsız");

  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Ortam" }), "Test");
  await waitFor(() =>
    expect(calls("set_active_environment")).toEqual([{ workspaceId: "w", environmentId: "e" }]),
  );
  await userEvent.unhover(url);
  await userEvent.hover(url);
  expect(await tooltip()).toHaveTextContent("test-sunucu");
  expect(await tooltip()).toHaveTextContent("Workspace, seçili ortam");
});

test("eksik değişkenler hata olarak listelenir", async () => {
  handlers.send_request = () =>
    Promise.reject({ code: "variables", message: "Tanımsız değişkenler: host, token" });
  render(<App />);
  await userEvent.type(await screen.findByRole("textbox", { name: "URL" }), "{{{{host}}{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Tanımsız değişkenler: host, token");
});

test("değişkenler kapsamlarına göre düzenlenir, gizli değer korunur", async () => {
  handlers.list_environments = () => [environment];
  handlers.list_variables = () => [
    { id: "1", global: true, environment_id: null, key: "host", value: "a", secret: false, enabled: true },
    { id: "2", global: false, environment_id: null, key: "sifre", value: null, secret: true, enabled: true },
  ];
  handlers.save_variables = () => null;
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Değişkenler" }));
  const dialog = await screen.findByRole("dialog", { name: "Değişkenler" });
  const field = (name: string) => within(dialog).getByLabelText(name);
  expect(field("Değişken 1 adı")).toHaveValue("sifre");
  expect(field("Değişken 1 değeri")).toHaveAttribute("type", "password");
  expect(field("Değişken 1 değeri")).toHaveValue("");

  await userEvent.selectOptions(within(dialog).getByRole("combobox", { name: "Kapsam" }), "Global");
  expect(field("Değişken 1 değeri")).toHaveValue("a");
  await userEvent.selectOptions(within(dialog).getByRole("combobox", { name: "Geçerli olduğu ortam" }), "Test");
  await userEvent.click(within(dialog).getByRole("button", { name: "Değişken ekle" }));
  await userEvent.type(field("Değişken 1 adı"), "host");
  await userEvent.type(field("Değişken 1 değeri"), "b");
  await userEvent.click(within(dialog).getByRole("button", { name: "Kaydet" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(calls("save_variables")).toEqual([
    {
      workspaceId: "w",
      records: [
        { id: "1", global: true, environment_id: null, key: "host", value: "a", secret: false, enabled: true },
        { id: "2", global: false, environment_id: null, key: "sifre", value: null, secret: true, enabled: true },
        {
          id: expect.any(String) as string,
          global: true,
          environment_id: "e",
          key: "host",
          value: "b",
          secret: false,
          enabled: true,
        },
      ],
    },
  ]);
});

test("ortam renkle oluşturulur ve seçilir", async () => {
  const created: Args[] = [];
  handlers.list_environments = () => (created.length === 0 ? [] : [environment]);
  handlers.create_environment = (args) => {
    created.push(args);
    return "e";
  };
  handlers.set_active_environment = () => null;
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Ortam işlemleri" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Yeni ortam…" }));
  const dialog = await screen.findByRole("dialog", { name: "Yeni ortam" });
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Ad" }), "Test");
  await userEvent.click(within(dialog).getByRole("radio", { name: "Kırmızı" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Kaydet" }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Ortam" })).toHaveDisplayValue("Test"));
  expect(created).toEqual([{ name: "Test", color: "#b91c1c" }]);
});

test("Ctrl+K ile istek bulunur ve açılır", async () => {
  handlers.open_workspace = () => ({ workspace, environment_id: null, tree, tabs: [] });
  handlers.get_request = () => ({ id: "r", name: "Liste", spec: spec("http://h/kisiler"), secrets_lost: false });
  render(<App />);
  await screen.findByText("Servisler");
  await userEvent.keyboard("{Control>}k{/Control}");
  const dialog = await screen.findByRole("dialog", { name: "İstek ara" });
  await userEvent.type(within(dialog).getByRole("combobox"), "yokki");
  expect(within(dialog).queryByRole("option")).toBeNull();
  await userEvent.clear(within(dialog).getByRole("combobox"));
  await userEvent.type(within(dialog).getByRole("combobox"), "kisi{Enter}");
  await waitFor(() => expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://h/kisiler"));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("adresten içe aktarır, aktarılamayanları gösterir", async () => {
  handlers.import_url = () => ({ name: "Ekip", request_count: 3, variables: ["baseUrl"], notes: ["Ekip: test script'i aktarılmadı"] });
  handlers.get_tree = () => tree;
  handlers.console_entries = () => [];
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Workspace işlemleri" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "İçe aktar…" }));
  await userEvent.type(await screen.findByRole("textbox", { name: "veya belgenin adresi" }), "http://h/swagger.json");
  await userEvent.click(screen.getByRole("button", { name: "Adresten al" }));
  const done = await screen.findByRole("dialog", { name: "İçe aktarıldı" });
  expect(done).toHaveTextContent("3 istek eklendi");
  expect(within(done).getByRole("list", { name: "Aktarım notları" })).toHaveTextContent("script'i aktarılmadı");
  expect(calls("import_url")).toEqual([
    { id: expect.any(String), workspaceId: "w", url: "http://h/swagger.json", verifyTls: true, kerberos: false },
  ]);
  expect(useLibrary.getState().tree).toEqual(tree);
});

test("yapıştırılan cURL isteğe çevrilir, istek seçilen dilde koda dönüştürülür", async () => {
  handlers.parse_curl = () => ({ spec: spec("http://curl"), notes: ["Yalnızca ilk adres alındı"] });
  handlers.format_code = ({ target, includeSecrets }) => `${target} ${includeSecrets ? "acik" : "maskeli"}`;
  const user = userEvent.setup();
  render(<App />);
  const url = await screen.findByRole("textbox", { name: "URL" });
  await user.click(url);
  await user.paste("curl \\\n http://curl");
  await waitFor(() => expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://curl"));
  expect(calls("parse_curl")).toEqual([{ command: "curl \\\n http://curl" }]);
  expect(useTabs.getState().tabs).toHaveLength(1);
  expect(screen.getByRole("alert")).toHaveTextContent("Yalnızca ilk adres");

  await user.click(screen.getByRole("button", { name: "İstek işlemleri" }));
  await user.click(await screen.findByRole("menuitem", { name: "cURL veya koda dönüştür…" }));
  const command = await screen.findByRole("textbox", { name: "Üretilen kod" });
  await waitFor(() => expect(command).toHaveValue("curl maskeli"));
  await user.click(screen.getByRole("checkbox", { name: /açık yaz/ }));
  await waitFor(() => expect(command).toHaveValue("curl acik"));
  await user.selectOptions(screen.getByRole("combobox", { name: "Kod dili" }), "Python");
  await waitFor(() => expect(command).toHaveValue("python_requests acik"));
  const method = screen.getByRole("combobox", { name: "Kod yöntemi" });
  expect(within(method).getAllByRole("option").map((option) => option.textContent)).toEqual([
    "requests",
    "httpx",
    "aiohttp",
  ]);
  await user.selectOptions(method, "httpx");
  await waitFor(() => expect(command).toHaveValue("python_httpx acik"));
  await user.click(screen.getByRole("button", { name: "Kopyala" }));
  await waitFor(async () => expect(await navigator.clipboard.readText()).toBe("python_httpx acik"));
});

test("koleksiyon menüden dışa aktarılır, klasörde seçenek yoktur", async () => {
  const folders = [{ id: "f", collection_id: "k", parent_id: null, name: "Alt" }];
  handlers.open_workspace = () => ({ workspace, environment_id: null, tree: { ...tree, folders }, tabs: [] });
  handlers.export_collection = () => true;
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Alt işlemleri" }));
  expect(await screen.findByRole("menuitem", { name: "Klasör ekle…" })).toBeVisible();
  expect(screen.queryByRole("menuitem", { name: "Dışa aktar…" })).toBeNull();
  await userEvent.keyboard("{Escape}");
  await userEvent.click(screen.getByRole("button", { name: "Servisler işlemleri" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Dışa aktar…" }));
  expect(calls("export_collection")).toEqual([{ workspaceId: "w", id: "k" }]);
});
