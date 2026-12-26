import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { RequestSpec, ResponseSummary } from "../../shared/ipc";
import { ResponsePanel } from "../response/ResponsePanel";
import { RequestPanel } from "./RequestPanel";
import { useActiveTab, useTabs } from "./store";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

type Handlers = Record<string, (args: Record<string, unknown>) => unknown>;

function handle(handlers: Handlers) {
  invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    const handler = handlers[command];
    if (!handler) throw new Error(`beklenmeyen komut: ${command}`);
    return handler(args);
  });
}

const response: ResponseSummary = {
  status: 200,
  status_text: "OK",
  http_version: "HTTP/1.1",
  final_url: "http://a/son",
  headers: [{ name: "x-deneme", value: "1" }],
  redirects: [],
  duration_ms: 12,
  size_bytes: 7,
  kind: "json",
};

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

const sent = (summary: ResponseSummary) => ({ response: summary, history_error: null });

function setup() {
  render(<Panels />);
  return userEvent.setup();
}

const sentSpec = () =>
  (invoke.mock.calls.find(([command]) => command === "send_request")?.[1] as { spec: RequestSpec }).spec;

beforeEach(() => {
  invoke.mockReset();
  useTabs.setState({ workspaceId: null, tabs: [], activeId: null });
  useTabs.getState().add();
});

test("isteği düzenlenen alanlarla gönderir ve yanıtı gösterir", async () => {
  handle({ send_request: () => sent(response), formatted_json: () => '{\n  "a": 1\n}' });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a");
  await user.click(screen.getByRole("button", { name: "Parametre ekle" }));
  await user.type(screen.getByRole("textbox", { name: "Parametre 1 adı" }), "p");
  await user.type(screen.getByRole("textbox", { name: "Parametre 1 değeri" }), "1");
  await user.click(screen.getByRole("tab", { name: "Kimlik doğrulama" }));
  await user.selectOptions(screen.getByRole("combobox", { name: "Yöntem" }), "Bearer");
  const token = screen.getByLabelText("Token");
  expect(token).toHaveAttribute("type", "password");
  await user.type(token, "gizli");
  await user.click(screen.getByRole("button", { name: "Gönder" }));

  expect(await screen.findByText("200 OK")).toBeVisible();
  expect(sentSpec()).toMatchObject({
    url: "http://a",
    params: [{ enabled: true, key: "p", value: "1" }],
    auth: { type: "bearer", token: "gizli" },
  });
  await user.click(screen.getByRole("tab", { name: /^Header'lar \(1\)/ }));
  expect(screen.getByRole("row", { name: "x-deneme 1" })).toBeVisible();
});

test("yanıt beklenirken ve gövde yüklenirken skeleton görünür", async () => {
  let respond: (value: unknown) => void = () => {};
  let format: (value: string) => void = () => {};
  handle({
    send_request: () => new Promise((resolve) => (respond = resolve)),
    formatted_json: () => new Promise((resolve) => (format = resolve)),
  });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a");
  await user.click(screen.getByRole("button", { name: "Gönder" }));
  expect(await screen.findByRole("status")).toHaveTextContent("Yanıt bekleniyor…");
  expect(screen.getByTestId("skeleton")).toBeInTheDocument();

  respond(sent(response));
  expect(await screen.findByText("200 OK")).toBeVisible();
  expect(screen.getByTestId("skeleton")).toBeInTheDocument();
  format('{ "a": 1 }');
  await waitFor(() => expect(screen.queryByTestId("skeleton")).toBeNull());
});

test("süren istek iptal edilir", async () => {
  let reject: (reason: unknown) => void = () => {};
  handle({
    send_request: () => new Promise((_, fail) => (reject = fail)),
    cancel_request: () => reject({ code: "cancelled", message: "İstek iptal edildi" }),
  });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a{Enter}");
  await user.click(await screen.findByRole("button", { name: "İptal" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("İstek iptal edildi");
  const id = (command: string) =>
    (invoke.mock.calls.find(([name]) => name === command)?.[1] as { id: string }).id;
  expect(id("cancel_request")).toBe(id("send_request"));
  expect(screen.getByRole("button", { name: "Gönder" })).toBeEnabled();
});

test("büyük yanıt parça parça gezilir", async () => {
  const offsets: unknown[] = [];
  handle({
    send_request: () => sent({ ...response, kind: "text", size_bytes: 20 }),
    read_body: ({ offset }) => {
      offsets.push(offset);
      return { text: `parça ${String(offset)}`, next_offset: offset === 0 ? 10 : null };
    },
  });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a{Enter}");
  const next = await screen.findByRole("button", { name: "Sonraki parça" });
  await user.click(next);
  await waitFor(() => expect(next).toBeDisabled());
  await user.click(screen.getByRole("button", { name: "Önceki parça" }));
  await waitFor(() => expect(offsets).toEqual([0, 10, 0]));
});

test("yönlendirme zincirini ve bırakılan kimlik bilgisini gösterir", async () => {
  handle({
    send_request: () =>
      sent({
      ...response,
      kind: "empty",
      redirects: [
        { status: 302, method: "GET", url: "http://a/", location: "http://b/", credentials_dropped: true },
      ],
    }),
  });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a{Enter}");
  await user.click(await screen.findByRole("tab", { name: /^Yönlendirmeler/ }));
  const items = within(screen.getByRole("list")).getAllByRole("listitem");
  expect(items).toHaveLength(2);
  expect(items[0]).toHaveTextContent("kimlik bilgisi taşınmadı");
});

test("multipart için dosya seçilir", async () => {
  handle({ pick_file: () => "C:\\veri.txt", send_request: () => sent({ ...response, kind: "empty" }) });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "http://a");
  await user.click(screen.getByRole("tab", { name: "Gövde" }));
  await user.selectOptions(screen.getByRole("combobox", { name: "Gövde türü" }), "Multipart");
  await user.click(screen.getByRole("button", { name: "Parça ekle" }));
  await user.type(screen.getByRole("textbox", { name: "Parça 1 adı" }), "belge");
  await user.selectOptions(screen.getByRole("combobox", { name: "Parça 1 türü" }), "Dosya");
  await user.click(screen.getByRole("button", { name: "Seç…" }));
  await waitFor(() =>
    expect(screen.getByRole("textbox", { name: "Parça 1 dosyası" })).toHaveValue("C:\\veri.txt"),
  );
  await user.click(screen.getByRole("button", { name: "Gönder" }));
  await waitFor(() =>
    expect(sentSpec().body).toEqual({
      type: "multipart",
      parts: [{ enabled: true, key: "belge", value: { type: "file", path: "C:\\veri.txt" } }],
    }),
  );
});

test("SSL doğrulaması istek için kapatılır ve uyarı gösterilir", async () => {
  handle({ send_request: () => sent({ ...response, kind: "empty" }) });
  const user = setup();
  await user.type(screen.getByRole("textbox", { name: "URL" }), "https://a");
  await user.click(screen.getByRole("tab", { name: "Ayarlar" }));
  const verify = screen.getByRole("checkbox", { name: "SSL doğrulaması" });
  expect(verify).toBeChecked();
  await user.click(verify);
  expect(screen.getByText(/sertifikası denetlenmez/)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Gönder" }));
  await waitFor(() => expect(sentSpec().options.verify_tls).toBe(false));
});
