import { useState } from "react";
import { createEnvironment, type Environment, updateEnvironment } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { Modal } from "../../shared/ui/Modal";
import { useEnvironments } from "./store";

const COLORS = [
  { value: "#15803d", label: "Yeşil" },
  { value: "#1d4ed8", label: "Mavi" },
  { value: "#7e22ce", label: "Mor" },
  { value: "#c2410c", label: "Turuncu" },
  { value: "#b91c1c", label: "Kırmızı" },
  { value: "#64748b", label: "Gri" },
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
      title={environment ? "Ortamı düzenle" : "Yeni ortam"}
      confirmLabel="Kaydet"
      confirmDisabled={name.trim() === ""}
      onConfirm={() => void attempt(save)}
      onCancel={onClose}
    >
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">Ad</span>
        <input autoFocus className="control" value={name} onChange={(event) => setName(event.target.value)} />
      </label>
      <fieldset className="flex gap-2">
        <legend className="mb-1.5 text-muted">Renk</legend>
        {COLORS.map(({ value, label }) => (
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
