import { useState } from "react";
import { t } from "../../shared/i18n";
import { saveVariables, type VariableRecord } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { RowList } from "../request/RowList";
import { useEnvironments } from "./store";

const ALL = "";

interface VariablesDialogProps {
  workspaceId: string;
  initial: VariableRecord[];
  onClose: () => void;
}

/** Bütün kapsamlar tek taslakta düzenlenir ve birlikte kaydedilir. */
export function VariablesDialog({ workspaceId, initial, onClose }: VariablesDialogProps) {
  const { environments, activeId, load } = useEnvironments();
  const [records, setRecords] = useState(initial);
  const [global, setGlobal] = useState(false);
  const [environmentId, setEnvironmentId] = useState<string | null>(null);

  const inScope = (record: VariableRecord) => record.global === global && record.environment_id === environmentId;
  const empty: VariableRecord = {
    id: "",
    global,
    environment_id: environmentId,
    key: "",
    value: "",
    secret: false,
    enabled: true,
  };
  const save = async () => {
    // Adı da değeri de yazılmamış satır yok sayılır.
    await saveVariables(
      workspaceId,
      records.filter(({ key, value }) => key.trim() !== "" || (value ?? "") !== ""),
    );
    await load(workspaceId, activeId);
    onClose();
  };

  return (
    <Modal title={t("Değişkenler")} confirmLabel={t("Kaydet")} wide onConfirm={() => void attempt(save)} onCancel={onClose}>
      <div className="flex gap-3">
        <label className="flex flex-1 flex-col gap-1.5">
          <span className="text-muted">{t("Kapsam")}</span>
          <select
            className="control"
            value={global ? "global" : "workspace"}
            onChange={(event) => setGlobal(event.target.value === "global")}
          >
            <option value="workspace">{t("Bu workspace")}</option>
            <option value="global">Global</option>
          </select>
        </label>
        <label className="flex flex-1 flex-col gap-1.5">
          <span className="text-muted">{t("Geçerli olduğu ortam")}</span>
          <select
            className="control"
            value={environmentId ?? ALL}
            onChange={(event) => setEnvironmentId(event.target.value === ALL ? null : event.target.value)}
          >
            <option value={ALL}>{t("Tüm ortamlar")}</option>
            {environments.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <p className="text-muted">
        {t(
          "Aynı adda workspace değeri globali, ortama özel değer de tüm ortamlar için olanı ezer. Adı token veya parola gibi olan değişkenler kendiliğinden gizli kaydedilir.",
        )}
      </p>
      <div className="max-h-[50vh] overflow-auto p-0.5">
        <RowList
          key={`${String(global)}-${environmentId}`}
          noun={t("Değişken")}
          rows={records.filter(inScope)}
          empty={empty}
          onChange={(rows) =>
            setRecords([
              ...records.filter((record) => !inScope(record)),
              ...rows.map((row) => (row.id === "" ? { ...row, id: crypto.randomUUID() } : row)),
            ])
          }
          renderValue={(record, label, update) => (
            <>
              <input
                aria-label={t("{label} değeri", { label })}
                type={record.secret ? "password" : "text"}
                placeholder={record.secret && record.value === null ? t("Kayıtlı; değiştirmek için yazın") : t("Değer")}
                className="control flex-2 font-mono"
                autoComplete="off"
                spellCheck={false}
                value={record.value ?? ""}
                onChange={(event) => update({ value: event.target.value })}
              />
              <label className="flex items-center gap-1.5 text-muted">
                <input
                  type="checkbox"
                  aria-label={t("{label} gizli", { label })}
                  className="size-4 accent-accent"
                  checked={record.secret}
                  onChange={(event) => update({ secret: event.target.checked })}
                />
                {t("Gizli")}
              </label>
            </>
          )}
        />
      </div>
    </Modal>
  );
}
