import { useMemo } from "react";
import { t } from "../../shared/i18n";
import type { Body, FieldDocs, MultipartPart } from "../../shared/ipc";
import { CodeEditor } from "../../shared/ui/CodeEditor";
import { FileInput } from "../../shared/ui/FileInput";
import { TemplateInput } from "../environments/TemplateInput";
import { useDescribeVariable } from "../environments/store";
import { FieldList } from "./FieldList";
import { RowList } from "./RowList";
import { checkJson, checkText } from "./validation";

const types = (): { value: Body["type"]; label: string }[] => [
  { value: "none", label: t("Yok") },
  { value: "json", label: "JSON" },
  { value: "text", label: t("Metin") },
  { value: "form", label: "Form (urlencoded)" },
  { value: "multipart", label: "Multipart" },
];

const SHOWN_WARNINGS = 3;
const EMPTY_PART: MultipartPart = { enabled: true, key: "", value: { type: "text", text: "" } };

/** Tür değişince metin JSON ile düz metin arasında korunur. */
function convert(body: Body, type: Body["type"]): Body {
  const text = "text" in body ? body.text : "";
  switch (type) {
    case "none":
      return { type };
    case "json":
    case "text":
      return { type, text };
    case "form":
      return { type, fields: [] };
    case "multipart":
      return { type, parts: [] };
  }
}

interface BodyEditorProps {
  body: Body;
  /** Belgede tanımlı gövde alanları. */
  docs: FieldDocs[];
  onChange: (body: Body) => void;
}

export function BodyEditor({ body, docs, onChange }: BodyEditorProps) {
  const describe = useDescribeVariable();
  const json = body.type === "json" ? body.text : null;
  const warnings = useMemo(() => (json === null ? [] : checkJson(docs, json)), [docs, json]);
  return (
    <div className="flex h-full flex-col gap-3">
      <select
        aria-label={t("Gövde türü")}
        className="control self-start"
        value={body.type}
        onChange={(event) => onChange(convert(body, event.target.value as Body["type"]))}
      >
        {types().map(({ value, label }) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
      {(body.type === "json" || body.type === "text") && (
        <div className="min-h-0 flex-1">
          <CodeEditor
            label={t("İstek gövdesi")}
            language={body.type}
            value={body.text}
            describeVariable={describe}
            onChange={(text) => onChange({ ...body, text })}
          />
        </div>
      )}
      {warnings.length > 0 && (
        <ul role="status" aria-label={t("Gövde uyarıları")} className="shrink-0 text-warn">
          {warnings.slice(0, SHOWN_WARNINGS).map(({ path, message }) => (
            <li key={path}>
              <span className="font-mono">{path}</span>: {message}
            </li>
          ))}
          {warnings.length > SHOWN_WARNINGS && (
            <li>{t("{count} uyarı daha var", { count: warnings.length - SHOWN_WARNINGS })}</li>
          )}
        </ul>
      )}
      {body.type === "form" && (
        <FieldList noun={t("Alan")} fields={body.fields} docs={docs} onChange={(fields) => onChange({ ...body, fields })} />
      )}
      {body.type === "multipart" && (
        <RowList
          noun={t("Parça")}
          rows={body.parts}
          empty={EMPTY_PART}
          onChange={(parts) => onChange({ ...body, parts })}
          warn={({ key, value }) => {
            const field = docs.find(({ name }) => name === key.trim());
            return field && value.type === "text" ? checkText(field, value.text) : null;
          }}
          renderValue={({ value }, label, update) => (
            <>
              <select
                aria-label={t("{label} türü", { label })}
                className="control"
                value={value.type}
                onChange={(event) =>
                  update({
                    value:
                      event.target.value === "file"
                        ? { type: "file", path: "" }
                        : { type: "text", text: "" },
                  })
                }
              >
                <option value="text">{t("Metin")}</option>
                <option value="file">{t("Dosya")}</option>
              </select>
              {value.type === "file" ? (
                <FileInput
                  label={t("{label} dosyası", { label })}
                  path={value.path}
                  onChange={(path) => update({ value: { type: "file", path } })}
                />
              ) : (
                <TemplateInput
                  aria-label={t("{label} değeri", { label })}
                  placeholder={t("Değer")}
                  className="control flex-2 font-mono"
                  autoComplete="off"
                  spellCheck={false}
                  value={value.text}
                  onChange={(event) => update({ value: { type: "text", text: event.target.value } })}
                />
              )}
            </>
          )}
        />
      )}
    </div>
  );
}
