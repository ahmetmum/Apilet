import { FileUp } from "lucide-react";
import { useRef, useState } from "react";
import { cancelRequest, type ImportSummary, importFile, importUrl } from "../../shared/ipc";
import { attempt, useNotice } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useConsole } from "../console/store";
import { useEnvironments } from "../environments/store";
import { useLibrary } from "./store";

/** Apilet koleksiyonu, OpenAPI, Swagger ve Postman belgelerini açık workspace'e ekler. */
export function ImportDialog({ workspaceId, onClose }: { workspaceId: string; onClose: () => void }) {
  const [url, setUrl] = useState("");
  const [verifyTls, setVerifyTls] = useState(true);
  const [kerberos, setKerberos] = useState(false);
  const [busy, setBusy] = useState(false);
  const [summary, setSummary] = useState<ImportSummary | null>(null);
  const download = useRef<string | null>(null);

  const run = async (work: () => Promise<ImportSummary | null>) => {
    useNotice.getState().dismiss();
    setBusy(true);
    await attempt(async () => {
      const result = await work();
      if (!result) return;
      setSummary(result);
      await useLibrary.getState().refreshTree();
      const { load, activeId } = useEnvironments.getState();
      await load(workspaceId, activeId);
    });
    setBusy(false);
  };

  const fromUrl = () =>
    void run(async () => {
      const id = crypto.randomUUID();
      download.current = id;
      try {
        return await importUrl(id, workspaceId, { url, verifyTls, kerberos });
      } finally {
        download.current = null;
        void useConsole.getState().refresh();
      }
    });

  const cancel = () => {
    if (download.current !== null) void cancelRequest(download.current);
    onClose();
  };

  if (summary) return <Summary summary={summary} onClose={onClose} />;
  return (
    <Modal
      title="İçe aktar"
      confirmLabel={busy ? "Alınıyor…" : "Adresten al"}
      confirmDisabled={busy || url.trim() === ""}
      onConfirm={fromUrl}
      onCancel={cancel}
    >
      <p className="text-muted">Apilet koleksiyonu, OpenAPI 3.x, Swagger 2.0 (JSON) veya Postman Collection v2.1</p>
      <button
        type="button"
        className="button justify-center"
        disabled={busy}
        onClick={() => void run(() => importFile(workspaceId))}
      >
        <FileUp aria-hidden className="size-4" />
        Dosya seç…
      </button>
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">veya belgenin adresi</span>
        <input
          autoFocus
          className="control font-mono"
          placeholder="https://sunucu/swagger/v1/swagger.json"
          autoComplete="off"
          spellCheck={false}
          value={url}
          onChange={(event) => setUrl(event.target.value)}
        />
      </label>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={kerberos} onChange={(event) => setKerberos(event.target.checked)} />
        Windows oturumuyla giriş yap (Kerberos)
      </label>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={!verifyTls} onChange={(event) => setVerifyTls(!event.target.checked)} />
        Belgeyi alırken SSL sertifikasını doğrulama
      </label>
    </Modal>
  );
}

function Summary({ summary, onClose }: { summary: ImportSummary; onClose: () => void }) {
  const { name, request_count, variables, notes } = summary;
  return (
    <Modal title="İçe aktarıldı" confirmLabel="Tamam" informative wide={notes.length > 0} onConfirm={onClose} onCancel={onClose}>
      <p>
        "{name}" koleksiyonuna {request_count} istek eklendi.
      </p>
      {variables.length > 0 && (
        <p>
          Eklenen değişkenler: <span className="font-mono">{variables.join(", ")}</span>
        </p>
      )}
      {notes.length > 0 && (
        <>
          <h3 className="font-semibold">Aktarılamayanlar ve dikkat edilecekler ({notes.length})</h3>
          <ul
            aria-label="Aktarım notları"
            className="max-h-80 list-disc overflow-y-auto rounded-md border border-line py-2 pr-3 pl-7 select-text"
          >
            {notes.map((note) => (
              <li key={note} className="break-words">
                {note}
              </li>
            ))}
          </ul>
        </>
      )}
    </Modal>
  );
}
