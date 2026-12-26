import { t } from "../../shared/i18n";
import type { Field, ParameterPlace, RequestDocs } from "../../shared/ipc";
import { Tabs } from "../../shared/ui/Tabs";
import { AuthEditor } from "./AuthEditor";
import { BodyEditor } from "./BodyEditor";
import { DocsView } from "./DocsView";
import { FieldList } from "./FieldList";
import { OptionsEditor } from "./OptionsEditor";
import { type Tab, useTabs } from "./store";
import { UrlBar } from "./UrlBar";

const activeCount = (fields: Field[]) =>
  fields.filter((field) => field.enabled && field.key.trim() !== "").length;

const documented = (docs: RequestDocs | null, wanted: ParameterPlace) =>
  docs?.parameters.flatMap(({ place, field }) => (place === wanted ? [field] : []));

const NO_FIELDS: RequestDocs["body"] = [];

export function RequestPanel({ tab, onSave }: { tab: Tab; onSave: () => void }) {
  const { spec } = tab;
  const docs = tab.saved?.docs ?? null;
  const { update } = useTabs.getState();
  return (
    <section aria-label={t("İstek")} className="flex min-h-0 flex-col border-b border-line">
      <UrlBar tab={tab} onSave={onSave} />
      {tab.secretsLost && (
        <p role="alert" className="mx-3 mb-2 rounded-md bg-danger px-3 py-2 text-danger-ink">
          {t("Bu isteğin parola ve token gibi alanları çözülemedi; yeniden girmeniz gerekiyor.")}
        </p>
      )}
      <Tabs
        label={t("İstek bölümleri")}
        items={[
          {
            value: "params",
            label: t("Parametreler"),
            count: activeCount(spec.params),
            content: (
              <FieldList
                noun={t("Parametre")}
                fields={spec.params}
                docs={documented(docs, "query")}
                onChange={(params) => update({ params })}
              />
            ),
          },
          {
            value: "headers",
            label: t("Header'lar"),
            count: activeCount(spec.headers),
            content: (
              <FieldList
                noun="Header"
                fields={spec.headers}
                docs={documented(docs, "header")}
                ignoreCase
                onChange={(headers) => update({ headers })}
              />
            ),
          },
          {
            value: "body",
            label: t("Gövde"),
            // Düzenleyicinin geri alma geçmişi sekmeler arasında karışmasın.
            content: (
              <BodyEditor
                key={tab.id}
                body={spec.body}
                docs={docs?.body ?? NO_FIELDS}
                onChange={(body) => update({ body })}
              />
            ),
          },
          {
            value: "auth",
            label: t("Kimlik doğrulama"),
            content: <AuthEditor auth={spec.auth} onChange={(auth) => update({ auth })} />,
          },
          {
            value: "options",
            label: t("Ayarlar"),
            content: <OptionsEditor options={spec.options} onChange={(options) => update({ options })} />,
          },
          { value: "docs", label: t("Belge"), content: <DocsView key={tab.id} docs={docs} /> },
        ]}
      />
    </section>
  );
}
