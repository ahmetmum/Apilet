import { useEffect, useState } from "react";
import { t } from "../../shared/i18n";
import { errorMessage, formatCurl, type RequestSpec } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useTabs } from "./store";

/** İsteğin cURL karşılığını gösterir ve panoya kopyalar; sırlar istenmedikçe maskelidir. */
export function CurlDialog({ spec, onClose }: { spec: RequestSpec; onClose: () => void }) {
  const [includeSecrets, setIncludeSecrets] = useState(false);
  const [command, setCommand] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    setCommand(null);
    formatCurl(spec, useTabs.getState().workspaceId, includeSecrets).then(
      (text) => current && setCommand(text),
      (reason: unknown) => current && setError(errorMessage(reason)),
    );
    return () => {
      current = false;
    };
  }, [spec, includeSecrets]);

  const copy = () =>
    void attempt(async () => {
      if (command === null) return;
      await navigator.clipboard.writeText(command);
      onClose();
    });

  return (
    <Modal
      title={t("cURL olarak kopyala")}
      confirmLabel={t("Kopyala")}
      confirmDisabled={command === null}
      wide
      onConfirm={copy}
      onCancel={onClose}
    >
      {error === null ? (
        <textarea
          readOnly
          aria-label={t("cURL komutu")}
          rows={12}
          className="control resize-y font-mono whitespace-pre"
          value={command ?? ""}
        />
      ) : (
        <p role="alert" className="text-danger-ink">
          {error}
        </p>
      )}
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={includeSecrets}
          onChange={(event) => setIncludeSecrets(event.target.checked)}
        />
        {t("Parola ve token değerlerini açık yaz")}
      </label>
      <p className="text-muted">{t("Komut Bash yazımındadır: Linux, macOS, WSL ve Git Bash'te çalışır.")}</p>
    </Modal>
  );
}
