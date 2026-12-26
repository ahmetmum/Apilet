import { Inbox, LoaderCircle, Sparkles } from "lucide-react";
import { useState } from "react";
import { formatBytes, formatDuration, statusColor } from "../../shared/format";
import { t } from "../../shared/i18n";
import type { AiTask, RedirectHop, ResponseHeader, ResponseSummary } from "../../shared/ipc";
import { EmptyState } from "../../shared/ui/EmptyState";
import { Skeleton } from "../../shared/ui/Skeleton";
import { Tabs } from "../../shared/ui/Tabs";
import { AiDialog } from "../ai/AiDialog";
import { useAiReady } from "../ai/store";
import { useHistory } from "../history/store";
import type { Tab } from "../request/store";
import { useLibrary } from "../workspaces/store";
import { BodyView } from "./BodyView";
import { FlowGuide } from "./FlowGuide";

/** Geçmiş okunmadan `false` döner; dolu workspace açılırken akış bir an görünmesin. */
function useUnusedWorkspace() {
  const { current, tree } = useLibrary();
  const history = useHistory();
  return (
    current !== null &&
    history.workspaceId === current.id &&
    history.items.length === 0 &&
    tree.collections.length === 0
  );
}

/** Başarısız sonucu modele anlatan iş; başarılı yanıtta `null`. */
function explainTask({ result, error }: Tab): AiTask | null {
  if (error !== null) return error.code === "cancelled" ? null : { type: "explain_error", message: error.message };
  if (result === null || result.response.status < 400) return null;
  const { status, status_text, headers, redirects } = result.response;
  return {
    type: "explain_response",
    id: result.id,
    status,
    status_text,
    headers,
    credentials_dropped: redirects.some((hop) => hop.credentials_dropped),
  };
}

function ExplainButton({ tab }: { tab: Tab }) {
  const [open, setOpen] = useState(false);
  const ready = useAiReady();
  const task = explainTask(tab);
  if (!ready || task === null) return null;
  return (
    <div className="p-3 pb-0">
      <button type="button" className="button" onClick={() => setOpen(true)}>
        <Sparkles aria-hidden className="size-4" />
        {t("Neden oldu?")}
      </button>
      {open && <AiDialog tab={tab} task={task} onClose={() => setOpen(false)} />}
    </div>
  );
}

export function ResponsePanel({ tab }: { tab: Tab }) {
  const { sendingId, result, error } = tab;
  const unused = useUnusedWorkspace();
  return (
    <section aria-label={t("Yanıt")} className="flex min-h-0 flex-col bg-panel">
      {sendingId === null && <ExplainButton key={result?.id ?? tab.id} tab={tab} />}
      {sendingId !== null ? (
        <div className="flex min-h-0 flex-1 flex-col gap-4 p-3">
          <p role="status" className="flex items-center gap-2 text-muted">
            <LoaderCircle aria-hidden className="size-4 animate-spin" />
            {t("Yanıt bekleniyor…")}
          </p>
          <Skeleton />
        </div>
      ) : error !== null ? (
        <p
          role="alert"
          className={`m-3 rounded-md px-4 py-3 select-text ${
            error.code === "cancelled" ? "bg-selected" : "bg-danger text-danger-ink"
          }`}
        >
          {error.message}
        </p>
      ) : result !== null ? (
        // Yeni yanıtta sekme ve sayfa konumu baştan başlar.
        <Result key={result.id} id={result.id} response={result.response} />
      ) : unused ? (
        <FlowGuide />
      ) : (
        <EmptyState icon={Inbox} title={t("Yanıt yok")} description={t("Gönderilen isteğin yanıtı burada görünecek.")} />
      )}
    </section>
  );
}

function Result({ id, response }: { id: string; response: ResponseSummary }) {
  return (
    <Tabs
      label={t("Yanıt bölümleri")}
      trailing={
        <dl className="flex gap-4 whitespace-nowrap">
          <div className="flex gap-1.5">
            <dt className="text-muted">{t("Durum")}</dt>
            <dd className={`font-semibold ${statusColor(response.status)}`}>
              {response.status} {response.status_text}
            </dd>
          </div>
          <div className="flex gap-1.5">
            <dt className="text-muted">{t("Süre")}</dt>
            <dd>{formatDuration(response.duration_ms)}</dd>
          </div>
          <div className="flex gap-1.5">
            <dt className="text-muted">{t("Boyut")}</dt>
            <dd>{formatBytes(response.size_bytes)}</dd>
          </div>
        </dl>
      }
      items={[
        { value: "body", label: t("Gövde"), content: <BodyView id={id} response={response} /> },
        {
          value: "headers",
          label: t("Header'lar"),
          count: response.headers.length,
          content: <HeaderTable headers={response.headers} />,
        },
        {
          value: "redirects",
          label: t("Yönlendirmeler"),
          count: response.redirects.length,
          content: <RedirectList response={response} />,
        },
      ]}
    />
  );
}

function HeaderTable({ headers }: { headers: ResponseHeader[] }) {
  return (
    <table className="w-full table-fixed text-left font-mono select-text">
      <thead className="sr-only">
        <tr>
          <th>{t("Ad")}</th>
          <th>{t("Değer")}</th>
        </tr>
      </thead>
      <tbody>
        {headers.map(({ name, value }, index) => (
          <tr key={index} className="border-b border-line align-top">
            <th scope="row" className="w-1/3 py-1.5 pr-4 font-medium break-words">
              {name}
            </th>
            <td className="py-1.5 break-words">{value}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function RedirectList({ response }: { response: ResponseSummary }) {
  if (response.redirects.length === 0) return <p className="text-muted">{t("Yönlendirme olmadı.")}</p>;
  return (
    <ol className="flex flex-col gap-3 font-mono select-text">
      {response.redirects.map((hop: RedirectHop, index) => (
        <li key={index} className="break-all">
          <span className="font-semibold text-warn">{hop.status}</span> {hop.method} {hop.url}
          {hop.credentials_dropped && (
            <p className="font-sans text-muted">{t("Hedef farklı origin olduğu için kimlik bilgisi taşınmadı.")}</p>
          )}
        </li>
      ))}
      <li className="break-all">
        <span className={`font-semibold ${statusColor(response.status)}`}>{response.status}</span>{" "}
        {response.final_url}
      </li>
    </ol>
  );
}
