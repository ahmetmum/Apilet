import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { useNotice } from "../../shared/notice";
import { useAi } from "../ai/store";
import { SettingsDialog } from "./SettingsDialog";

const invoke = vi.hoisted(() => vi.fn());
const reloadApp = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("../../shared/reload", () => ({ reloadApp }));

const standard = { path: "C:\\varsayilan", has_data: true };
const picked = { path: "D:\\veri", has_data: false };

function handle(handlers: Record<string, () => unknown>) {
  invoke.mockImplementation(async (command: string) => {
    const handler = { get_data_folders: () => ({ current: standard, default: standard }), ...handlers }[command];
    if (!handler) throw new Error(`beklenmeyen komut: ${command}`);
    return handler();
  });
}
const called = (command: string) => invoke.mock.calls.filter(([name]) => name === command);

beforeEach(() => {
  invoke.mockReset();
  reloadApp.mockReset();
  useAi.setState({ settings: null });
  useNotice.setState({ message: null });
});

test("seçilen klasör ancak kaydedilince taşınır ve arayüz yenilenir", async () => {
  handle({ pick_data_folder: () => picked, change_data_folder: () => null });
  render(<SettingsDialog onClose={() => {}} />);
  const user = userEvent.setup();
  expect(await screen.findByText(standard.path)).toBeVisible();
  expect(screen.queryByRole("button", { name: "Varsayılan klasöre dön" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Klasör seç…" }));
  expect(await screen.findByText(picked.path)).toBeVisible();
  expect(screen.getByRole("status")).toHaveTextContent("taşınır");
  expect(called("change_data_folder")).toEqual([]);

  await user.click(screen.getByRole("button", { name: "Kaydet ve taşı" }));
  await waitFor(() => expect(reloadApp).toHaveBeenCalled());
  expect(called("change_data_folder")).toEqual([["change_data_folder", { path: picked.path }]]);
  // Değişmeyen yapay zekâ ayarı yazılmaz; veritabanı kapalıyken de klasör seçilebilir.
  expect(called("save_ai_settings")).toEqual([]);
});

test("içinde veri olan klasör için birleştirilmeyeceği söylenir", async () => {
  handle({ pick_data_folder: () => ({ ...picked, has_data: true }) });
  render(<SettingsDialog onClose={() => {}} />);
  await userEvent.click(await screen.findByRole("button", { name: "Klasör seç…" }));
  expect(await screen.findByRole("status")).toHaveTextContent("birleştirilmez");
  expect(screen.getByRole("button", { name: "Kaydet ve klasörü aç" })).toBeEnabled();
});

test("taşıma başarısızsa pencere açık kalır ve hata görünür", async () => {
  handle({
    pick_data_folder: () => picked,
    change_data_folder: () => {
      throw { code: "storage", message: "Diskte yer yok" };
    },
  });
  const close = vi.fn();
  render(<SettingsDialog onClose={close} />);
  await userEvent.click(await screen.findByRole("button", { name: "Klasör seç…" }));
  await userEvent.click(await screen.findByRole("button", { name: "Kaydet ve taşı" }));
  expect(await screen.findByText("Diskte yer yok")).toBeVisible();
  expect(close).not.toHaveBeenCalled();
  expect(reloadApp).not.toHaveBeenCalled();
});
