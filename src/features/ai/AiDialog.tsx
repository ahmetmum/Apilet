import { useEffect, useRef, useState } from "react";
import { t } from "../../shared/i18n";
import {
  type AiFill,
  type AiTask,
  aiExplain,
  aiFill,
  aiPrompt,
  cancelRequest,
  errorMessage,
} from "../../shared/ipc";
import { Modal } from "../../shared/ui/Modal";
import { Skeleton } from "../../shared/ui/Skeleton";
import { useConsole } from "../console/store";
import { type Tab, useTabs } from "../request/store";

interface AiDialogProps {
  tab: Tab;
  task: AiTask;
  onClose: () => void;
}

type Answer = { kind: "text"; text: string } | { kind: "fill"; fill: AiFill };

/** Modele gidecek metni gösterir, onaylanınca gönderir. Öneri ancak "Uygula" ile isteğe yazılır. */
export function AiDialog({ tab, task, onClose }: AiDialogProps) {
  const [prompt, setPrompt] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const running = useRef<string | null>(null);
  const fills = task.type === "fill";
  const docs = tab.saved?.docs ?? null;

  useEffect(() => {
    let current = true;
    aiPrompt(task, tab.spec, docs, useTabs.getState().workspaceId).then(
      (text) => current && setPrompt(text),
      (reason: unknown) => current && setError(errorMessage(reason)),
    );
    return () => {
      current = false;
      // Kapatılan pencerenin sorusu arkada sürmesin.
      if (running.current !== null) void cancelRequest(running.current);
      running.current = null;
    };
    // Pencere açıkken istek değişmez.
  }, []);

  const ask = async () => {
    if (prompt === null || busy) return;
    const id = crypto.randomUUID();
    running.current = id;
    setBusy(true);
    setError(null);
    try {
      const next: Answer = fills
        ? { kind: "fill", fill: await aiFill(id, prompt, note, tab.spec, docs) }
        : { kind: "text", text: await aiExplain(id, prompt, note) };
      if (running.current === id) setAnswer(next);
    } catch (reason) {
      if (running.current === id) setError(errorMessage(reason));
    }
    if (running.current === id) {
      running.current = null;
      setBusy(false);
    }
    void useConsole.getState().refresh();
  };

  const confirm = () => {
    if (answer === null) return void ask();
    if (answer.kind === "fill") useTabs.getState().update(answer.fill);
    onClose();
  };

  return (
    <Modal
      title={fills ? t("Örnek veri üret") : t("Neden oldu?")}
      confirmLabel={
        busy ? t("Yanıt bekleniyor…") : answer === null ? t("Modele gönder") : fills ? t("İsteğe uygula") : t("Tamam")
      }
      confirmDisabled={busy || prompt === null}
      informative={answer?.kind === "text"}
      wide
      onConfirm={confirm}
      onCancel={onClose}
    >
      {answer === null ? (
        <>
          <label className="flex flex-col gap-1.5">
            <span className="text-muted">{t("Not (isteğe bağlı)")}</span>
            <input
              autoFocus
              className="control"
              autoComplete="off"
              placeholder={fills ? t("Örnek: iptal edilmiş, üç satırlı bir sipariş") : t("Örnek: dün çalışıyordu")}
              disabled={busy}
              value={note}
              onChange={(event) => setNote(event.target.value)}
            />
          </label>
          {busy ? (
            <Skeleton />
          ) : (
            <label className="flex flex-col gap-1.5">
              <span className="text-muted">
                {t("Modele gidecek metin. Bilinen parola ve token'lar maskelenir; göndermeden önce göz atın.")}
              </span>
              <textarea readOnly rows={9} className="control resize-y font-mono" value={prompt ?? ""} />
            </label>
          )}
        </>
      ) : answer.kind === "text" ? (
        <p className="max-h-96 overflow-auto whitespace-pre-wrap select-text">{answer.text}</p>
      ) : (
        <FillPreview fill={answer.fill} />
      )}
      {answer !== null && (
        <p className="text-muted">{t("Yapay zekâ yanlış yazabilir; kullanmadan önce denetleyin.")}</p>
      )}
      {error !== null && (
        <p role="alert" className="rounded-md bg-danger px-3 py-2 text-danger-ink select-text">
          {error}
        </p>
      )}
    </Modal>
  );
}

function FillPreview({ fill: { params, body } }: { fill: AiFill }) {
  const rows =
    body.type === "form"
      ? body.fields.map(({ key, value }) => `${key}=${value}`)
      : body.type === "multipart"
        ? body.parts.flatMap(({ key, value }) => (value.type === "text" ? [`${key}=${value.text}`] : []))
        : null;
  const bodyText = "text" in body ? body.text : (rows?.join("\n") ?? "");
  return (
    <>
      {params.length > 0 && (
        <Preview label={t("Parametreler")} rows={4} text={params.map(({ key, value }) => `${key}=${value}`).join("\n")} />
      )}
      {bodyText !== "" && <Preview label={t("Gövde")} rows={9} text={bodyText} />}
    </>
  );
}

function Preview({ label, rows, text }: { label: string; rows: number; text: string }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="text-muted">{label}</span>
      <textarea readOnly rows={rows} className="control resize-y font-mono" value={text} />
    </label>
  );
}
