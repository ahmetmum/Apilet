import { t } from "../../shared/i18n";
import type { Field, FieldDocs } from "../../shared/ipc";
import { TemplateInput } from "../environments/TemplateInput";
import { RowList } from "./RowList";
import { checkText } from "./validation";

const EMPTY: Field = { enabled: true, key: "", value: "" };

interface FieldListProps {
  noun: string;
  fields: Field[];
  /** Belgede tanımlı alanlar; değerin türü bunlara göre denetlenir. */
  docs?: FieldDocs[];
  /** Header adlarında büyük küçük harf ayrılmaz. */
  ignoreCase?: boolean;
  onChange: (fields: Field[]) => void;
}

export function FieldList({ noun, fields, docs = [], ignoreCase = false, onChange }: FieldListProps) {
  const clean = (name: string) => (ignoreCase ? name.trim().toLowerCase() : name.trim());
  return (
    <RowList
      noun={noun}
      rows={fields}
      empty={EMPTY}
      onChange={onChange}
      warn={({ key, value }) => {
        const field = docs.find(({ name }) => clean(name) === clean(key));
        return field ? checkText(field, value) : null;
      }}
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
