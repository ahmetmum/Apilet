import { useEffect, useState } from "react";
import { t } from "../../shared/i18n";
import { errorMessage, formattedJson, readBody, type ResponseSummary } from "../../shared/ipc";
import { CodeEditor } from "../../shared/ui/CodeEditor";
import { Skeleton } from "../../shared/ui/Skeleton";
import { formatBytes } from "../../shared/format";

interface BodyViewProps {
  id: string;
  response: ResponseSummary;
}

export function BodyView({ id, response }: BodyViewProps) {
  const [mode, setMode] = useState<"json" | "raw">(response.kind === "json" ? "json" : "raw");
  if (response.kind === "empty") return <p className="text-muted">{t("Yanıtın gövdesi boş.")}</p>;
  if (response.kind === "not_stored") {
    return <p className="text-muted">{t("Gövde geçmişe kaydedilmedi ({size}).", { size: formatBytes(response.size_bytes) })}</p>;
  }
  if (response.kind === "binary") {
    return <p className="text-muted">{t("İkili yanıt ({size}); metin olarak gösterilemiyor.", { size: formatBytes(response.size_bytes) })}</p>;
  }
  return (
    <div className="flex h-full flex-col gap-2">
      {response.kind === "json" && (
        <fieldset className="flex gap-4">
          <legend className="sr-only">{t("Gövde görünümü")}</legend>
          {(["json", "raw"] as const).map((value) => (
            <label key={value} className="flex items-center gap-1.5">
              <input
                type="radio"
                name="body-mode"
                className="accent-accent"
                checked={mode === value}
                onChange={() => setMode(value)}
              />
              {value === "json" ? "JSON" : t("Ham")}
            </label>
          ))}
        </fieldset>
      )}
      {mode === "json" ? <JsonBody id={id} /> : <RawBody id={id} size={response.size_bytes} />}
    </div>
  );
}

function JsonBody({ id }: { id: string }) {
  const { value, error } = useLoaded(() => formattedJson(id), id);
  if (error !== null) return <p role="alert">{error}</p>;
  if (value === null) return <Skeleton />;
  return (
    <div className="min-h-0 flex-1">
      <CodeEditor label={t("Yanıt gövdesi")} language="json" value={value} />
    </div>
  );
}

/** Gövdeyi sayfa sayfa gösterir; bellekte tek parça tutulur. */
function RawBody({ id, size }: { id: string; size: number }) {
  // Açık parçaya kadar olan başlangıç konumları; geri dönmek için saklanır.
  const [offsets, setOffsets] = useState([0]);
  const offset = offsets.at(-1) ?? 0;
  const { value, error } = useLoaded(() => readBody(id, offset), `${id}:${offset}`);
  if (error !== null) return <p role="alert">{error}</p>;
  if (value === null) return <Skeleton />;
  const next = value.next_offset;
  return (
    <>
      {(offsets.length > 1 || next !== null) && (
        <div className="flex items-center gap-2">
          <button
            type="button"
            className="button"
            disabled={offsets.length === 1}
            onClick={() => setOffsets(offsets.slice(0, -1))}
          >
            {t("Önceki parça")}
          </button>
          <button
            type="button"
            className="button"
            disabled={next === null}
            onClick={() => next !== null && setOffsets([...offsets, next])}
          >
            {t("Sonraki parça")}
          </button>
          <span className="text-muted">
            {formatBytes(offset)} – {formatBytes(next ?? size)} / {formatBytes(size)}
          </span>
        </div>
      )}
      <div className="min-h-0 flex-1">
        <CodeEditor label={t("Yanıt gövdesi")} language="text" value={value.text} />
      </div>
    </>
  );
}

/** `key` değiştikçe yükler; geç gelen eski sonucu yok sayar. */
function useLoaded<T>(load: () => Promise<T>, key: string) {
  const [state, setState] = useState<{ value: T | null; error: string | null }>({ value: null, error: null });
  useEffect(() => {
    let active = true;
    load().then(
      (value) => active && setState({ value, error: null }),
      (reason: unknown) => active && setState({ value: null, error: errorMessage(reason) }),
    );
    return () => {
      active = false;
    };
    // `load` her çizimde yenidir; neyin yükleneceğini `key` belirler.
  }, [key]);
  return state;
}
