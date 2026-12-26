import { Plus, Trash2 } from "lucide-react";
import type { ReactNode } from "react";
import { currentLanguage, t } from "../../shared/i18n";
import { TemplateInput } from "../environments/TemplateInput";

interface Row {
  enabled: boolean;
  key: string;
}

interface RowListProps<T extends Row> {
  /** Erişilebilir adlarda kullanılır: "Header 1 adı". */
  noun: string;
  rows: T[];
  empty: T;
  onChange: (rows: T[]) => void;
  /** Satırın altında gösterilecek uyarı. */
  warn?: (row: T) => string | null;
  renderValue: (row: T, label: string, update: (patch: Partial<T>) => void) => ReactNode;
}

/** Açılıp kapatılabilen anahtar-değer satırları. */
export function RowList<T extends Row>({ noun, rows, empty, onChange, warn, renderValue }: RowListProps<T>) {
  const updateRow = (index: number, patch: Partial<T>) =>
    onChange(rows.map((row, at) => (at === index ? { ...row, ...patch } : row)));

  return (
    <div className="flex flex-col items-start gap-2">
      {rows.map((row, index) => {
        const label = `${noun} ${index + 1}`;
        const warning = row.enabled ? (warn?.(row) ?? null) : null;
        return (
          // Satırların kalıcı kimliği yok; içerik tamamen denetimli olduğu için sıra yeterli.
          <div key={index} className="flex w-full flex-col gap-1">
            <div className="flex w-full items-center gap-2">
              <input
                type="checkbox"
                aria-label={t("{label} etkin", { label })}
                className="size-4 accent-accent"
                checked={row.enabled}
                onChange={(event) => updateRow(index, { enabled: event.target.checked } as Partial<T>)}
              />
              <TemplateInput
                aria-label={t("{label} adı", { label })}
                placeholder={t("Ad")}
                className="control flex-1 font-mono"
                autoComplete="off"
                spellCheck={false}
                value={row.key}
                onChange={(event) => updateRow(index, { key: event.target.value } as Partial<T>)}
              />
              {renderValue(row, label, (patch) => updateRow(index, patch))}
              <button
                type="button"
                aria-label={t("{label} sil", { label })}
                className="rounded p-1.5 text-muted outline-accent hover:text-ink focus-visible:outline-2"
                onClick={() => onChange(rows.filter((_, at) => at !== index))}
              >
                <Trash2 aria-hidden className="size-4" />
              </button>
            </div>
            {warning !== null && (
              <p role="status" className="pl-6 text-warn">
                {row.key}: {warning}
              </p>
            )}
          </div>
        );
      })}
      <button type="button" className="button" onClick={() => onChange([...rows, empty])}>
        <Plus aria-hidden className="size-4" />
        {t("{noun} ekle", { noun: currentLanguage() === "en" ? noun.toLowerCase() : noun })}
      </button>
    </div>
  );
}
