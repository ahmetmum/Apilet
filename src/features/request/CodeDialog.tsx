import { useEffect, useState } from "react";
import { t } from "../../shared/i18n";
import { type CodeTarget, errorMessage, formatCode, type RequestSpec } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useTabs } from "./store";

const LANGUAGES: { name: string; methods: { target: CodeTarget; name: string }[] }[] = [
  { name: "cURL", methods: [{ target: "curl", name: "Bash" }] },
  {
    name: "C#",
    methods: [
      { target: "csharp_httpclient", name: "HttpClient" },
      { target: "csharp_restsharp", name: "RestSharp" },
      { target: "csharp_flurl", name: "Flurl" },
    ],
  },
  {
    name: "Java",
    methods: [
      { target: "java_httpclient", name: "HttpClient" },
      { target: "java_okhttp", name: "OkHttp" },
      { target: "java_apache", name: "Apache HttpClient 5" },
    ],
  },
  {
    name: "Python",
    methods: [
      { target: "python_requests", name: "requests" },
      { target: "python_httpx", name: "httpx" },
      { target: "python_aiohttp", name: "aiohttp" },
    ],
  },
  {
    name: "Node.js",
    methods: [
      { target: "node_fetch", name: "fetch" },
      { target: "node_axios", name: "axios" },
      { target: "node_got", name: "got" },
    ],
  },
];

/** Pencere kapanıp açılınca son seçim korunur. */
let lastTarget: CodeTarget = "curl";

/** İsteğin seçilen dildeki karşılığını gösterir ve panoya kopyalar; sırlar istenmedikçe maskelidir. */
export function CodeDialog({ spec, onClose }: { spec: RequestSpec; onClose: () => void }) {
  const [target, setTarget] = useState(lastTarget);
  const [includeSecrets, setIncludeSecrets] = useState(false);
  const [code, setCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const language = LANGUAGES.find(({ methods }) => methods.some((method) => method.target === target));

  useEffect(() => {
    let current = true;
    lastTarget = target;
    setCode(null);
    setError(null);
    formatCode(spec, target, useTabs.getState().workspaceId, includeSecrets).then(
      (text) => current && setCode(text),
      (reason: unknown) => current && setError(errorMessage(reason)),
    );
    return () => {
      current = false;
    };
  }, [spec, target, includeSecrets]);

  const copy = () =>
    void attempt(async () => {
      if (code === null) return;
      await navigator.clipboard.writeText(code);
      onClose();
    });

  return (
    <Modal
      title={t("cURL veya koda dönüştür")}
      confirmLabel={t("Kopyala")}
      confirmDisabled={code === null}
      wide
      onConfirm={copy}
      onCancel={onClose}
    >
      <div className="flex flex-wrap gap-2">
        <select
          aria-label={t("Kod dili")}
          className="control"
          value={language?.name}
          onChange={(event) => {
            const first = LANGUAGES.find(({ name }) => name === event.target.value)?.methods[0];
            if (first) setTarget(first.target);
          }}
        >
          {LANGUAGES.map(({ name }) => (
            <option key={name}>{name}</option>
          ))}
        </select>
        <select
          aria-label={t("Kod yöntemi")}
          className="control"
          value={target}
          onChange={(event) => setTarget(event.target.value as CodeTarget)}
        >
          {language?.methods.map((method) => (
            <option key={method.target} value={method.target}>
              {method.name}
            </option>
          ))}
        </select>
      </div>
      {error === null ? (
        <textarea
          readOnly
          aria-label={t("Üretilen kod")}
          rows={18}
          className="control resize-y font-mono whitespace-pre"
          value={code ?? ""}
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
      {target === "curl" && (
        <p className="text-muted">{t("Komut Bash yazımındadır: Linux, macOS, WSL ve Git Bash'te çalışır.")}</p>
      )}
    </Modal>
  );
}
