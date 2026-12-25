import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { flushTabs } from "../features/request/persistence";
import { emptyTree } from "../features/workspaces/store";
import { formatBytes, formatDuration } from "../shared/format";
import { currentLanguage, t, useLanguage } from "../shared/i18n";
import { en } from "../shared/i18n/en";
import { App } from "./App";
import { loadLanguage } from "./language";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

let handlers: Record<string, (args: unknown) => unknown>;
const saved = () => invoke.mock.calls.filter(([name]) => name === "set_language").map(([, args]) => args as unknown);

beforeEach(() => {
  const workspace = { id: "w", name: "Ev" };
  handlers = {
    get_language: () => null,
    set_language: () => null,
    get_theme: () => "system",
    open_workspace: () => ({ workspace, environment_id: null, tree: emptyTree, tabs: [] }),
    list_workspaces: () => [workspace],
    list_history: () => [],
    get_history_limit: () => 500,
    save_tabs: () => null,
    list_environments: () => [],
    preview_variables: () => [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args: unknown) => {
    const handler = handlers[command];
    if (!handler) throw new Error(`beklenmeyen komut: ${command}`);
    return handler(args);
  });
});
afterEach(async () => {
  await flushTabs();
  vi.restoreAllMocks();
  useLanguage.setState({ language: "tr" });
});

test("ilk açılışta sistem dilini seçip kaydeder", async () => {
  vi.spyOn(navigator, "language", "get").mockReturnValue("de-DE");
  await loadLanguage();
  expect(currentLanguage()).toBe("en");
  vi.spyOn(navigator, "language", "get").mockReturnValue("tr-TR");
  await loadLanguage();
  expect(currentLanguage()).toBe("tr");
  expect(saved()).toEqual([{ language: "en" }, { language: "tr" }]);
});

test("kayıtlı dil sistem dilinden önce gelir", async () => {
  handlers.get_language = () => "tr";
  await loadLanguage();
  expect(currentLanguage()).toBe("tr");
  expect(document.documentElement.lang).toBe("tr");
  expect(saved()).toEqual([]);
});

test("dil okunamazsa da uygulama açılır", async () => {
  invoke.mockRejectedValue({ code: "storage", message: "Veritabanı hatası" });
  await loadLanguage();
  expect(currentLanguage()).toBe("en");
});

test("dil değişince arayüz yazılanları kaybetmeden yeniden çizilir", async () => {
  render(<App />);
  const url = await screen.findByRole("textbox", { name: "URL" });
  await userEvent.type(url, "http://a");
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Dil / Language" }), "English");

  expect(await screen.findByRole("button", { name: "Send" })).toBeVisible();
  expect(screen.getByRole("textbox", { name: "URL" })).toHaveValue("http://a");
  expect(screen.getByRole("navigation", { name: "Sidebar" })).toBeVisible();
  expect(screen.getByText("No collections")).toBeVisible();
  await userEvent.click(screen.getByRole("tab", { name: "Headers" }));
  await userEvent.click(within(screen.getByRole("region", { name: "Request" })).getByRole("button", { name: "Add header" }));
  expect(screen.getByRole("textbox", { name: "Header 1 name" })).toBeVisible();
  expect(document.documentElement.lang).toBe("en");
  expect(document.body).not.toHaveTextContent(/[ğışĞİŞ]/u, { normalizeWhitespace: true });
  expect(saved()).toEqual([{ language: "en" }]);
});

test("değerler ve sayılar dile göre yazılır", () => {
  expect(t('"{name}" silinsin mi?', { name: "{x}" })).toBe('"{x}" silinsin mi?');
  expect(formatDuration(1500)).toBe("1,5 sn");
  useLanguage.setState({ language: "en" });
  expect(t('"{name}" silinsin mi?', { name: "$&" })).toBe('Delete "$&"?');
  expect([formatDuration(1500), formatBytes(1536)]).toEqual(["1.5 s", "1.5 KB"]);
});

test("çeviriler aynı yer tutucuları kullanır", () => {
  const names = (text: string) => [...text.matchAll(/\{\w+\}/g)].map(String).toSorted();
  for (const [turkish, english] of Object.entries(en)) expect(names(english), turkish).toEqual(names(turkish));
});
