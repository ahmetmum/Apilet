import { Save, Send, X } from "lucide-react";
import { useState } from "react";
import { t } from "../../shared/i18n";
import { parseCurl } from "../../shared/ipc";
import { attempt, notify } from "../../shared/notice";
import { Menu } from "../../shared/ui/Menu";
import { TemplateInput } from "../environments/TemplateInput";
import { CodeDialog } from "./CodeDialog";
import { type Tab, useTabs } from "./store";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

async function openCurl(command: string) {
  const { spec, notes } = await parseCurl(command);
  useTabs.getState().openSpec(spec);
  if (notes.length > 0) notify(t("cURL aktarıldı. {notes}", { notes: notes.join("; ") }));
}

export function UrlBar({ tab: { spec, sendingId }, onSave }: { tab: Tab; onSave: () => void }) {
  const [copying, setCopying] = useState(false);
  const { update, send, cancel } = useTabs.getState();
  return (
    <div className="flex gap-2 p-3">
      <select
        aria-label="Method"
        className="control font-semibold"
        value={spec.method}
        onChange={(event) => update({ method: event.target.value })}
      >
        {/* İçe aktarılan istekte listede olmayan bir method bulunabilir. */}
        {[...new Set([...METHODS, spec.method])].map((method) => (
          <option key={method}>{method}</option>
        ))}
      </select>
      <TemplateInput
        aria-label="URL"
        className="control flex-1 font-mono"
        placeholder={t("https://sunucu/yol veya cURL komutu")}
        autoComplete="off"
        spellCheck={false}
        value={spec.url}
        onChange={(event) => update({ url: event.target.value })}
        onPaste={(event) => {
          const text = event.clipboardData.getData("text");
          if (!/^\s*curl(\.exe)?\s/i.test(text)) return;
          event.preventDefault();
          void attempt(() => openCurl(text));
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") void send();
        }}
      />
      {sendingId === null ? (
        <button
          type="button"
          className="button button-primary w-24"
          disabled={spec.url.trim() === ""}
          onClick={() => void send()}
        >
          <Send aria-hidden className="size-4" />
          {t("Gönder")}
        </button>
      ) : (
        <button type="button" className="button w-24" onClick={cancel}>
          <X aria-hidden className="size-4" />
          {t("İptal")}
        </button>
      )}
      <button type="button" title={t("Kaydet (Ctrl+S)")} className="button" onClick={onSave}>
        <Save aria-hidden className="size-4" />
        {t("Kaydet")}
      </button>
      <Menu
        label={t("İstek işlemleri")}
        items={[
          {
            label: t("cURL veya koda dönüştür…"),
            disabled: spec.url.trim() === "",
            onSelect: () => setCopying(true),
          },
        ]}
      />
      {copying && <CodeDialog spec={spec} onClose={() => setCopying(false)} />}
    </div>
  );
}
