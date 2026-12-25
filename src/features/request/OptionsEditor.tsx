import { t } from "../../shared/i18n";
import type { Proxy, RequestOptions } from "../../shared/ipc";
import { FileInput } from "../../shared/ui/FileInput";
import { LabeledRow } from "../../shared/ui/LabeledRow";
import { TemplateInput } from "../environments/TemplateInput";

const MAX_U32 = 4_294_967_295;

const toCount = (text: string) => Math.min(MAX_U32, Math.max(0, Math.trunc(Number(text)) || 0));

interface OptionsEditorProps {
  options: RequestOptions;
  onChange: (options: RequestOptions) => void;
}

export function OptionsEditor({ options, onChange }: OptionsEditorProps) {
  const update = (patch: Partial<RequestOptions>) => onChange({ ...options, ...patch });
  return (
    <div className="flex flex-col gap-3">
      <LabeledRow label={t("Zaman aşımı (ms)")}>
        <input
          type="number"
          min={0}
          title={t("0: sınırsız")}
          className="control"
          value={options.timeout_ms}
          onChange={(event) => update({ timeout_ms: toCount(event.target.value) })}
        />
      </LabeledRow>
      <LabeledRow label={t("Yönlendirmeleri izle")}>
        <input
          type="checkbox"
          className="size-4 accent-accent"
          checked={options.follow_redirects}
          onChange={(event) => update({ follow_redirects: event.target.checked })}
        />
      </LabeledRow>
      <LabeledRow label={t("En çok yönlendirme")}>
        <input
          type="number"
          min={0}
          className="control"
          disabled={!options.follow_redirects}
          value={options.max_redirects}
          onChange={(event) => update({ max_redirects: toCount(event.target.value) })}
        />
      </LabeledRow>
      <LabeledRow label={t("Vekil sunucu")}>
        <select
          className="control"
          value={options.proxy.type}
          onChange={(event) => {
            const type = event.target.value as Proxy["type"];
            update({ proxy: type === "custom" ? { type, url: "" } : { type } });
          }}
        >
          <option value="system">{t("Sistem ayarı")}</option>
          <option value="none">{t("Kullanma")}</option>
          <option value="custom">{t("Özel")}</option>
        </select>
      </LabeledRow>
      {options.proxy.type === "custom" && (
        <LabeledRow label={t("Vekil adresi")}>
          <TemplateInput
            className="control font-mono"
            placeholder={t("http://vekil:8080")}
            autoComplete="off"
            spellCheck={false}
            value={options.proxy.url}
            onChange={(event) => update({ proxy: { type: "custom", url: event.target.value } })}
          />
        </LabeledRow>
      )}
      <LabeledRow label={t("SSL doğrulaması")}>
        <input
          type="checkbox"
          className="size-4 accent-accent"
          checked={options.verify_tls}
          onChange={(event) => update({ verify_tls: event.target.checked })}
        />
      </LabeledRow>
      {!options.verify_tls && (
        <p className="text-warn">
          {t("Sunucunun sertifikası denetlenmez; gönderdiğiniz token ve parolalar araya giren biri tarafından okunabilir.")}
        </p>
      )}
      <div className="grid grid-cols-[10rem_minmax(0,28rem)] items-center gap-3">
        <span className="text-muted">{t("Ek CA dosyası")}</span>
        <FileInput
          label={t("Ek CA dosyası")}
          path={options.extra_ca_path ?? ""}
          onChange={(path) => update({ extra_ca_path: path === "" ? null : path })}
        />
      </div>
    </div>
  );
}
