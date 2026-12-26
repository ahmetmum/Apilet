import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { AiSettings } from "../../shared/ipc";
import { RequestPanel } from "../request/RequestPanel";
import { useActiveTab, useTabs } from "../request/store";
import { ResponsePanel } from "../response/ResponsePanel";
import { SettingsDialog } from "../settings/SettingsDialog";
import { useAi } from "./store";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const settings: AiSettings = { url: "http://model/v1", model: "yerel", verify_tls: true, has_key: true, key: null };

type Handlers = Record<string, (args: Record<string, unknown>) => unknown>;
const handle = (handlers: Handlers) =>
  invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    const handler = handlers[command];
    if (!handler) throw new Error(`beklenmeyen komut: ${command}`);
    return handler(args);
  });
const args = (command: string) => invoke.mock.calls.find(([name]) => name === command)?.[1];

function Panels() {
  const tab = useActiveTab();
  return (
    tab && (
      <>
        <RequestPanel tab={tab} onSave={() => {}} />
        <ResponsePanel tab={tab} />
      </>
    )
  );
}

const fail = () => {
  const { tabs } = useTabs.getState();
  useTabs.setState({ tabs: tabs.map((tab) => ({ ...tab, error: { code: "network", message: "ulaşılamadı" } })) });
};

beforeEach(() => {
  invoke.mockReset();
  useTabs.setState({ workspaceId: "w", tabs: [], activeId: null });
  useTabs.getState().add();
  useAi.setState({ settings });
});

test("model sunucusu girilmediyse yapay zekâ düğmeleri görünmez", () => {
  useAi.setState({ settings: null });
  fail();
  render(<Panels />);
  expect(screen.getByText("ulaşılamadı")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Neden oldu?" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Örnek veri üret" })).toBeNull();
});

test("hata, gösterilen metin onaylanınca modele sorulur", async () => {
  handle({ ai_prompt: () => "GİDEN METİN", ai_explain: () => "Sunucu kapalı olabilir." });
  fail();
  render(<Panels />);
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Neden oldu?" }));
  expect(await screen.findByDisplayValue("GİDEN METİN")).toBeVisible();
  expect(args("ai_prompt")).toMatchObject({ task: { type: "explain_error", message: "ulaşılamadı" }, workspaceId: "w" });
  expect(args("ai_explain")).toBeUndefined();

  await user.type(screen.getByRole("textbox", { name: "Not (isteğe bağlı)" }), "vpn");
  await user.click(screen.getByRole("button", { name: "Modele gönder" }));
  expect(await screen.findByText("Sunucu kapalı olabilir.")).toBeVisible();
  expect(args("ai_explain")).toMatchObject({ prompt: "GİDEN METİN", note: "vpn" });
});

test("üretilen veri ancak uygulanınca isteğe yazılır", async () => {
  handle({
    ai_prompt: () => "istem",
    ai_fill: () => ({
      params: [{ enabled: true, key: "sayfa", value: "2" }],
      body: { type: "json", text: '{"tutar": 5}' },
    }),
  });
  render(<Panels />);
  const spec = () => useTabs.getState().tabs[0]?.spec;
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Örnek veri üret" }));
  await screen.findByDisplayValue("istem");
  await user.click(screen.getByRole("button", { name: "Modele gönder" }));
  expect(await screen.findByDisplayValue('{"tutar": 5}')).toBeVisible();
  expect(spec()?.params).toEqual([]);
  await user.click(screen.getByRole("button", { name: "İsteğe uygula" }));
  expect(spec()).toMatchObject({ params: [{ key: "sayfa", value: "2" }], body: { text: '{"tutar": 5}' } });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("pencere kapanınca süren soru iptal edilir, hata yeniden denenebilir", async () => {
  let attempts = 0;
  handle({
    ai_prompt: () => "istem",
    ai_explain: () => {
      attempts += 1;
      if (attempts === 1) throw { code: "ai", message: "Model sunucusu 500 döndürdü." };
      return new Promise(() => {});
    },
    cancel_request: () => null,
  });
  fail();
  render(<Panels />);
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Neden oldu?" }));
  await screen.findByDisplayValue("istem");
  await user.click(screen.getByRole("button", { name: "Modele gönder" }));
  expect(await screen.findByText("Model sunucusu 500 döndürdü.")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Modele gönder" }));
  await user.click(screen.getByRole("button", { name: "Vazgeç" }));
  const last = invoke.mock.calls.filter(([name]) => name === "ai_explain").at(-1)?.[1] as { id: string };
  await waitFor(() => expect(args("cancel_request")).toEqual({ id: last.id }));
});

test("ayarlar bağlantıyı dener, kayıtlı anahtarı göstermeden saklar", async () => {
  handle({ get_data_folders: () => null, list_ai_models: () => ["a", "b"], save_ai_settings: () => null, get_ai_settings: () => settings });
  const close = vi.fn();
  render(<SettingsDialog onClose={close} />);
  const user = userEvent.setup();
  expect(screen.getByLabelText("Erişim anahtarı")).toHaveValue("");
  const model = screen.getByLabelText("Model");
  await user.clear(model);
  expect(screen.getByRole("button", { name: "Kaydet" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Bağlantıyı dene ve modelleri getir" }));
  expect(await screen.findByRole("status")).toHaveTextContent("a, b");
  expect(model).toHaveValue("a");
  await user.click(screen.getByRole("button", { name: "Kaydet" }));
  await waitFor(() => expect(close).toHaveBeenCalled());
  expect(args("save_ai_settings")).toEqual({ settings: { ...settings, model: "a" } });
});
