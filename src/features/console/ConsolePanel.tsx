import { formatDuration, formatTime, statusColor } from "../../shared/format";
import { t } from "../../shared/i18n";
import type { ConsoleHop, HopTimings, ResponseHeader } from "../../shared/ipc";
import { useConsole } from "./store";

const phaseLabels = (): [keyof HopTimings, string][] => [
  ["dns_ms", "DNS"],
  ["connect_ms", t("Bağlantı")],
  ["tls_ms", "TLS"],
  ["wait_ms", t("Bekleme")],
  ["download_ms", t("İndirme")],
];

export function ConsolePanel() {
  const { entries, clear } = useConsole();
  return (
    <section aria-label={t("Konsol")} className="flex h-64 shrink-0 flex-col border-t border-line bg-panel">
      <div className="flex items-center justify-between border-b border-line px-3 py-1.5">
        <h2 className="font-semibold">{t("Konsol")}</h2>
        <button type="button" className="button py-1" disabled={entries.length === 0} onClick={() => void clear()}>
          {t("Temizle")}
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-2 font-mono text-[12px] select-text">
        {entries.length === 0 && <p className="p-2 font-sans text-muted">{t("Bu oturumda henüz istek gönderilmedi.")}</p>}
        {entries.toReversed().map((entry) => (
          <article key={entry.id} className="border-b border-line py-1">
            <p className="px-2 text-[11px] text-muted">{formatTime(entry.started_at)}</p>
            {entry.hops.map((hop, index) => (
              <Hop key={index} hop={hop} />
            ))}
            {entry.error !== null && <p className="px-2 py-1 text-danger-ink">{entry.error}</p>}
          </article>
        ))}
      </div>
    </section>
  );
}

function Hop({ hop }: { hop: ConsoleHop }) {
  const { timings } = hop;
  const phases = phaseLabels().flatMap(([key, label]) => {
    const value = timings[key];
    return typeof value === "number" ? [`${label} ${formatDuration(value)}`] : [];
  });
  return (
    <details>
      <summary className="cursor-pointer rounded px-2 py-1 break-all outline-accent hover:bg-selected focus-visible:outline-2">
        <span className={`font-semibold ${hop.status === null ? "text-danger-ink" : statusColor(hop.status)}`}>
          {hop.status ?? "—"}
        </span>{" "}
        {hop.method} {hop.url}
        <span className="block pl-4 font-sans text-muted">
          {timings.reused ? [t("Açık bağlantı kullanıldı"), ...phases].join(" · ") : phases.join(" · ")}
        </span>
      </summary>
      <div className="grid grid-cols-2 gap-4 py-2 pl-6">
        <Headers title={t("Giden header'lar")} headers={hop.request_headers} />
        <Headers title={`${t("Gelen header'lar")} ${hop.http_version ?? ""}`} headers={hop.response_headers} />
      </div>
    </details>
  );
}

function Headers({ title, headers }: { title: string; headers: ResponseHeader[] }) {
  return (
    <div>
      <h3 className="mb-1 font-sans font-medium text-muted">{title}</h3>
      {headers.map(({ name, value }, index) => (
        <p key={index} className="break-all">
          <span className="text-accent">{name}:</span> {value}
        </p>
      ))}
    </div>
  );
}
