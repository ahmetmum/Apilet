import { useId, useState } from "react";
import { t } from "../../shared/i18n";
import {
  type AiSettings,
  changeDataFolder,
  type DataFolder,
  errorMessage,
  listAiModels,
  saveAiSettings,
} from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { reloadApp } from "../../shared/reload";
import { LabeledRow } from "../../shared/ui/LabeledRow";
import { Modal } from "../../shared/ui/Modal";
import { useAi } from "../ai/store";
import { flushTabs } from "../request/persistence";
import { DataFolderSection } from "./DataFolderSection";

const EMPTY: AiSettings = { url: "", model: "", verify_tls: true, has_key: false, key: null };

export function SettingsDialog({ onClose }: { onClose: () => void }) {
  const [initial] = useState(() => useAi.getState().settings ?? EMPTY);
  const [draft, setDraft] = useState(initial);
  const [folder, setFolder] = useState<DataFolder | null>(null);
  const [models, setModels] = useState<string[]>([]);
  const [message, setMessage] = useState<{ text: string; failed: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const modelList = useId();
  const hasUrl = draft.url.trim() !== "";
  const change = (patch: Partial<AiSettings>) => setDraft((current) => ({ ...current, ...patch }));

  const save = async () => {
    setBusy(true);
    await attempt(async () => {
      // Veritabanı açılamadığında da klasör seçilebilsin diye değişmeyen ayar yazılmaz.
      if (draft !== initial) {
        await saveAiSettings(draft);
        await useAi.getState().load();
      }
      if (folder) {
        await flushTabs();
        await changeDataFolder(folder.path);
        reloadApp();
      }
      onClose();
    });
    setBusy(false);
  };

  const fetchModels = async () => {
    setBusy(true);
    setMessage(null);
    try {
      const found = await listAiModels(crypto.randomUUID(), draft);
      setModels(found);
      setDraft((current) => (current.model.trim() === "" ? { ...current, model: found[0] ?? "" } : current));
      setMessage({ text: t("Bağlantı kuruldu. Modeller: {names}", { names: found.join(", ") }), failed: false });
    } catch (error) {
      setMessage({ text: errorMessage(error), failed: true });
    }
    setBusy(false);
  };

  return (
    <Modal
      title={t("Uygulama ayarları")}
      confirmLabel={folder === null ? t("Kaydet") : folder.has_data ? t("Kaydet ve klasörü aç") : t("Kaydet ve taşı")}
      confirmDisabled={busy || (hasUrl && draft.model.trim() === "")}
      wide
      onConfirm={() => void save()}
      onCancel={() => !busy && onClose()}
    >
      <h3 className="font-semibold">{t("Yapay zekâ (isteğe bağlı)")}</h3>
      <p className="text-muted">
        {t(
          "Kurumunuzdaki OpenAI uyumlu bir model sunucusunu kullanır. Yalnızca siz istediğinizde bağlanır. Adresi boş bırakırsanız kapanır.",
        )}
      </p>
      <LabeledRow label={t("Sunucu adresi")}>
        <input
          autoFocus
          className="control font-mono"
          placeholder={t("https://sunucu/v1")}
          autoComplete="off"
          spellCheck={false}
          value={draft.url}
          onChange={(event) => change({ url: event.target.value })}
        />
      </LabeledRow>
      <LabeledRow label={t("Erişim anahtarı")}>
        <input
          type="password"
          className="control font-mono"
          placeholder={draft.has_key ? t("Kayıtlı; değiştirmek için yazın") : t("Gerekmiyorsa boş bırakın")}
          autoComplete="off"
          value={draft.key ?? ""}
          onChange={(event) => change({ key: event.target.value === "" ? null : event.target.value })}
        />
      </LabeledRow>
      {draft.has_key && (
        <button type="button" className="button self-start" onClick={() => change({ has_key: false, key: null })}>
          {t("Kayıtlı anahtarı kaldır")}
        </button>
      )}
      <LabeledRow label={t("Model")}>
        <input
          className="control font-mono"
          list={modelList}
          autoComplete="off"
          spellCheck={false}
          value={draft.model}
          onChange={(event) => change({ model: event.target.value })}
        />
      </LabeledRow>
      <datalist id={modelList}>
        {models.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={draft.verify_tls}
          onChange={(event) => change({ verify_tls: event.target.checked })}
        />
        {t("SSL sertifikasını doğrula")}
      </label>
      <button
        type="button"
        className="button self-start"
        disabled={busy || !hasUrl}
        onClick={() => void fetchModels()}
      >
        {busy ? t("Bağlanılıyor…") : t("Bağlantıyı dene ve modelleri getir")}
      </button>
      {message !== null && (
        <p
          role={message.failed ? "alert" : "status"}
          className={`max-h-32 overflow-auto rounded-md px-3 py-2 select-text ${message.failed ? "bg-danger text-danger-ink" : "bg-selected"}`}
        >
          {message.text}
        </p>
      )}
      <hr className="border-line" />
      <DataFolderSection selected={folder} disabled={busy} onSelect={setFolder} />
    </Modal>
  );
}
