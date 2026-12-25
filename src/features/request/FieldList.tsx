import { t } from "../../shared/i18n";
import type { Field } from "../../shared/ipc";
import { TemplateInput } from "../environments/TemplateInput";
import { RowList } from "./RowList";

const EMPTY: Field = { enabled: true, key: "", value: "" };

interface FieldListProps {
  noun: string;
  fields: Field[];
  onChange: (fields: Field[]) => void;
}

export function FieldList({ noun, fields, onChange }: FieldListProps) {
  return (
    <RowList
      noun={noun}
      rows={fields}
      empty={EMPTY}
      onChange={onChange}
      renderValue={(field, label, update) => (
        <TemplateInput
          aria-label={t("{label} değeri", { label })}
          placeholder={t("Değer")}
          className="control flex-2 font-mono"
          autoComplete="off"
          spellCheck={false}
          value={field.value}
          onChange={(event) => update({ value: event.target.value })}
        />
      )}
    />
  );
}
