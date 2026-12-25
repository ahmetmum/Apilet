import { Braces } from "lucide-react";
import { useState } from "react";
import { t } from "../../shared/i18n";
import { deleteEnvironment, type Environment, listVariables, type VariableRecord } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { confirm } from "../../shared/ui/dialogs";
import { Menu } from "../../shared/ui/Menu";
import { EnvironmentDialog } from "./EnvironmentDialog";
import { useEnvironments } from "./store";
import { VariablesDialog } from "./VariablesDialog";

const NONE = "";

/** Ortam seçici ve değişkenler düğmesi. */
export function EnvironmentBar() {
  const { workspaceId, environments, activeId, select, load } = useEnvironments();
  const [editing, setEditing] = useState<{ environment: Environment | null } | null>(null);
  const [variables, setVariables] = useState<VariableRecord[] | null>(null);
  const active = environments.find(({ id }) => id === activeId) ?? null;
  if (workspaceId === null) return null;

  const remove = async (environment: Environment) => {
    const accepted = await confirm({
      title: t('"{name}" silinsin mi?', { name: environment.name }),
      text: t("Ortam bütün workspace'lerden kalkar, ona özel değişkenler de silinir. Bu işlem geri alınamaz."),
      action: t("Sil"),
    });
    if (!accepted) return;
    await deleteEnvironment(environment.id);
    await load(workspaceId, null);
  };

  return (
    <div className="flex min-w-0 items-center gap-1.5">
      <span
        aria-hidden
        className="size-3 rounded-full border border-line"
        style={active ? { backgroundColor: active.color } : undefined}
      />
      <select
        aria-label={t("Ortam")}
        className="control w-40"
        style={active ? { borderColor: active.color } : undefined}
        value={active?.id ?? NONE}
        onChange={(event) =>
          void attempt(() => select(event.target.value === NONE ? null : event.target.value))
        }
      >
        <option value={NONE}>{t("Ortam yok")}</option>
        {environments.map(({ id, name }) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
      </select>
      <Menu
        label={t("Ortam işlemleri")}
        items={[
          { label: t("Yeni ortam…"), onSelect: () => setEditing({ environment: null }) },
          { label: t("Düzenle…"), disabled: !active, onSelect: () => setEditing({ environment: active }) },
          {
            label: t("Sil…"),
            danger: true,
            disabled: !active,
            onSelect: () => void attempt(async () => active && remove(active)),
          },
        ]}
      />
      <button
        type="button"
        className="button"
        onClick={() => void attempt(async () => setVariables(await listVariables(workspaceId)))}
      >
        <Braces aria-hidden className="size-4" />
        {t("Değişkenler")}
      </button>
      {editing && <EnvironmentDialog environment={editing.environment} onClose={() => setEditing(null)} />}
      {variables && (
        <VariablesDialog workspaceId={workspaceId} initial={variables} onClose={() => setVariables(null)} />
      )}
    </div>
  );
}
