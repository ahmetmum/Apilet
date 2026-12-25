import { t } from "../../shared/i18n";
import type { Field } from "../../shared/ipc";
import { Tabs } from "../../shared/ui/Tabs";
import { AuthEditor } from "./AuthEditor";
import { BodyEditor } from "./BodyEditor";
import { FieldList } from "./FieldList";
import { OptionsEditor } from "./OptionsEditor";
import { type Tab, useTabs } from "./store";
import { UrlBar } from "./UrlBar";

const activeCount = (fields: Field[]) =>
  fields.filter((field) => field.enabled && field.key.trim() !== "").length;

export function RequestPanel({ tab, onSave }: { tab: Tab; onSave: () => void }) {
  const { spec } = tab;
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
              <FieldList noun={t("Parametre")} fields={spec.params} onChange={(params) => update({ params })} />
            ),
          },
          {
            value: "headers",
            label: t("Header'lar"),
            count: activeCount(spec.headers),
            content: <FieldList noun="Header" fields={spec.headers} onChange={(headers) => update({ headers })} />,
          },
          {
            value: "body",
            label: t("Gövde"),
            // Düzenleyicinin geri alma geçmişi sekmeler arasında karışmasın.
            content: <BodyEditor key={tab.id} body={spec.body} onChange={(body) => update({ body })} />,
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
        ]}
      />
    </section>
  );
}
