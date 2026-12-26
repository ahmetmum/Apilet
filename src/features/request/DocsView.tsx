import { BookOpen } from "lucide-react";
import type { ReactNode } from "react";
import { statusColor } from "../../shared/format";
import { t } from "../../shared/i18n";
import type { FieldDocs, ParameterPlace, RequestDocs, ResponseDocs } from "../../shared/ipc";
import { EmptyState } from "../../shared/ui/EmptyState";

const placeName = (place: ParameterPlace) =>
  ({ path: t("Yol"), query: t("URL parametresi"), header: "Header", cookie: "Cookie" })[place];

/** İçe aktarılan belgeyi gösterir. Metinler biçimlendirilmeden, olduğu gibi yazılır. */
export function DocsView({ docs }: { docs: RequestDocs | null }) {
  if (docs === null) {
    return (
      <EmptyState
        icon={BookOpen}
        title={t("Belge yok")}
        description={t("OpenAPI veya Swagger'dan aktarılan isteklerin açıklama ve yanıt örnekleri burada görünür.")}
      />
    );
  }
  return (
    <div className="flex flex-col gap-5 select-text">
      <Description text={docs.description} />
      {docs.parameters.length > 0 && (
        <Section title={t("Parametreler")}>
          <FieldTable rows={docs.parameters.map(({ place, field }) => ({ field, place: placeName(place) }))} />
        </Section>
      )}
      {(docs.body.length > 0 || docs.body_description !== "") && (
        <Section title={t("Gövde")}>
          <Description text={docs.body_description} />
          <FieldTable rows={docs.body.map((field) => ({ field }))} />
        </Section>
      )}
      {docs.responses.length > 0 && (
        <Section title={t("Yanıtlar")}>
          {docs.responses.map((response, index) => (
            <Response key={response.status} response={response} open={index === 0} />
          ))}
        </Section>
      )}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="flex flex-col gap-2">
      <h3 className="font-semibold">{title}</h3>
      {children}
    </section>
  );
}

const Description = ({ text }: { text: string }) =>
  text === "" ? null : <p className="max-w-prose break-words whitespace-pre-wrap">{text}</p>;

function Response({ response, open }: { response: ResponseDocs; open: boolean }) {
  const { status, description, media_type, example, generated, fields } = response;
  const code = Number.parseInt(status, 10);
  const summary = (
    <>
      <span className={`font-mono font-semibold ${Number.isNaN(code) ? "" : statusColor(code * (code < 10 ? 100 : 1))}`}>
        {status}
      </span>{" "}
      {description}
    </>
  );
  if (example === "" && fields.length === 0) {
    return <p className="rounded-md border border-line px-3 py-2 whitespace-pre-wrap">{summary}</p>;
  }
  return (
    <details open={open} className="rounded-md border border-line px-3 py-2">
      <summary className="cursor-pointer whitespace-pre-wrap outline-accent focus-visible:outline-2">{summary}</summary>
      <div className="mt-2 flex flex-col gap-2">
        {example !== "" && (
          <>
            <p className="text-muted">
              {generated ? t("Şemadan üretilen örnek") : t("Belgedeki örnek")} · {media_type}
            </p>
            <pre
              tabIndex={0}
              aria-label={t("{status} yanıt örneği", { status })}
              className="max-h-72 overflow-auto rounded-md border border-line bg-page p-2 font-mono outline-accent focus-visible:outline-2"
            >
              {example}
            </pre>
          </>
        )}
        <FieldTable rows={fields.map((field) => ({ field }))} />
      </div>
    </details>
  );
}

function FieldTable({ rows }: { rows: { field: FieldDocs; place?: string }[] }) {
  if (rows.length === 0) return null;
  return (
    <table className="w-full table-fixed text-left">
      <thead className="text-muted">
        <tr>
          <th className="w-1/3 py-1 pr-4 font-normal">{t("Ad")}</th>
          <th className="w-1/4 py-1 pr-4 font-normal">{t("Tür")}</th>
          <th className="py-1 font-normal">{t("Açıklama")}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(({ field, place }, index) => (
          <tr key={index} className="border-t border-line align-top">
            <th scope="row" className="py-1.5 pr-4 font-mono font-medium break-words">
              {field.name}
              {field.required && <span className="ml-2 font-sans text-[11px] text-warn">{t("zorunlu")}</span>}
              {place !== undefined && <span className="block font-sans text-[11px] text-muted">{place}</span>}
            </th>
            <td className="py-1.5 pr-4 font-mono break-words">
              {field.kind}
              {field.format !== "" && <span className="text-muted"> ({field.format})</span>}
            </td>
            <td className="py-1.5 break-words whitespace-pre-wrap">
              {field.description}
              {field.allowed.length > 0 && (
                <span className="block text-muted">
                  {t("İzin verilen değerler: {values}", { values: field.allowed.join(", ") })}
                </span>
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
