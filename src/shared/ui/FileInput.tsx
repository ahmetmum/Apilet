import { useState } from "react";
import { t } from "../i18n";
import { errorMessage, pickFile } from "../ipc";

interface FileInputProps {
  label: string;
  path: string;
  onChange: (path: string) => void;
}

export function FileInput({ label, path, onChange }: FileInputProps) {
  const [error, setError] = useState<string | null>(null);
  const pick = () =>
    pickFile().then(
      (picked) => {
        setError(null);
        if (picked !== null) onChange(picked);
      },
      (reason: unknown) => setError(errorMessage(reason)),
    );
  return (
    <div className="flex min-w-0 flex-2 items-center gap-2">
      <input
        aria-label={label}
        placeholder={t("Dosya yolu")}
        className="control flex-1 font-mono"
        autoComplete="off"
        spellCheck={false}
        value={path}
        onChange={(event) => onChange(event.target.value)}
      />
      <button type="button" className="button" onClick={() => void pick()}>
        {t("Seç…")}
      </button>
      {error !== null && <span role="alert">{error}</span>}
    </div>
  );
}
