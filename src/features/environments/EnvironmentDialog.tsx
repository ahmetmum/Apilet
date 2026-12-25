import { useState } from "react";
import { t } from "../../shared/i18n";
import { createEnvironment, type Environment, updateEnvironment } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useEnvironments } from "./store";

const colors = () => [
  { value: "#15803d", label: t("Yeşil") },
  { value: "#1d4ed8", label: t("Mavi") },
  { value: "#7e22ce", label: t("Mor") },
  { value: "#c2410c", label: t("Turuncu") },
  { value: "#b91c1c", label: t("Kırmızı") },
  { value: "#64748b", label: t("Gri") },
];

interface EnvironmentDialogProps {
  /** Verilmezse yeni ortam oluşturulur ve seçilir. */
  environment: Environment | null;
  onClose: () => void;
}

export function EnvironmentDialog({ environment, onClose }: EnvironmentDialogProps) {
  const { select } = useEnvironments.getState();
  const [name, setName] = useState(environment?.name ?? "");
  const [color, setColor] = useState(environment?.color ?? "#15803d");

  const save = async () => {
    let id = environment?.id;
    if (id === undefined) id = await createEnvironment(name, color);
    else await updateEnvironment(id, name, color);
    await select(id);
    onClose();
  };

  return (
    <Modal
      title={environment ? t("Ortamı düzenle") : t("Yeni ortam")}
      confirmLabel={t("Kaydet")}
      confirmDisabled={name.trim() === ""}
      onConfirm={() => void attempt(save)}
      onCancel={onClose}
    >
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">{t("Ad")}</span>
        <input autoFocus className="control" value={name} onChange={(event) => setName(event.target.value)} />
      </label>
      <fieldset className="flex gap-2">
        <legend className="mb-1.5 text-muted">{t("Renk")}</legend>
        {colors().map(({ value, label }) => (
          <label
            key={value}
            title={label}
            className="rounded-full border-2 border-transparent p-0.5 has-checked:border-ink has-focus-visible:outline-2 has-focus-visible:outline-accent"
          >
            <input
              type="radio"
              name="environment-color"
              aria-label={label}
              className="sr-only"
              checked={color === value}
              onChange={() => setColor(value)}
            />
            <span aria-hidden className="block size-5 rounded-full" style={{ backgroundColor: value }} />
          </label>
        ))}
      </fieldset>
    </Modal>
  );
}
