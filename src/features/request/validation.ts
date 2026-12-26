import { t } from "../../shared/i18n";
import type { FieldDocs } from "../../shared/ipc";
import { findReferences } from "../../shared/template";

/** Bundan uzun gövde yazarken denetlenmez. */
const MAX_BODY = 200_000;

/** Belgedeki türe uymayan metin için uyarı; değişkenli veya boş değer denetlenmez. */
export function checkText({ kind, allowed }: FieldDocs, text: string): string | null {
  if (text.trim() === "" || findReferences(text).length > 0) return null;
  const type = kind.replace(/(\[\])+$/, "");
  const values = (type === kind ? [text] : text.split(",")).map((value) => value.trim());
  if (allowed.length > 0) return values.every((value) => allowed.includes(value)) ? null : allowedText(allowed);
  const pattern = {
    integer: /^[+-]?\d+$/,
    number: /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i,
    boolean: /^(true|false)$/,
  }[type];
  return !pattern || values.every((value) => pattern.test(value)) ? null : expected(type);
}

export interface BodyWarning {
  path: string;
  message: string;
}

/** JSON gövdede belgedeki türe uymayan alanlar. Bozuk JSON'da boş döner. */
export function checkJson(fields: FieldDocs[], text: string): BodyWarning[] {
  if (fields.length === 0 || text.length > MAX_BODY) return [];
  let root: unknown;
  try {
    // Tırnaksız `{{ad}}` başvurusu JSON değildir; denetlenmemesi için null sayılır.
    root = JSON.parse(text.replace(/"(?:[^"\\]|\\.)*"|\{\{[^{}\n]+\}\}/g, (part) => (part.startsWith("{{") ? "null" : part)));
  } catch {
    return [];
  }
  const known = new Map(fields.map((field) => [field.name, field]));
  const warnings: BodyWarning[] = [];
  // `name` belgedeki yol (`satir[].adet`), `path` gösterilen yoldur (`satir[0].adet`).
  const visit = (value: unknown, name: string, path: string) => {
    if (Array.isArray(value)) {
      value.forEach((item, index) => visit(item, `${name}[]`, `${path}[${index}]`));
    } else if (typeof value === "object" && value !== null) {
      for (const [key, child] of Object.entries(value)) {
        const childName = name === "" ? key : `${name}.${key}`;
        const childPath = path === "" ? key : `${path}.${key}`;
        const field = known.get(childName);
        const message = field ? checkValue(field, field.kind, child) : null;
        if (message !== null) warnings.push({ path: childPath, message });
        else visit(child, childName, childPath);
      }
    }
  };
  visit(root, "", "");
  return warnings;
}

function checkValue(field: FieldDocs, kind: string, value: unknown): string | null {
  if (value === null || (typeof value === "string" && findReferences(value).length > 0)) return null;
  if (kind.endsWith("[]")) {
    if (!Array.isArray(value)) return expected("array");
    for (const item of value) {
      const message = checkValue(field, kind.slice(0, -2), item);
      if (message !== null) return message;
    }
    return null;
  }
  const fits = {
    integer: Number.isInteger(value),
    number: typeof value === "number",
    boolean: typeof value === "boolean",
    string: typeof value === "string",
    object: typeof value === "object" && !Array.isArray(value),
  }[kind];
  if (fits === false) return expected(kind);
  return field.allowed.length === 0 || field.allowed.includes(String(value)) ? null : allowedText(field.allowed);
}

const allowedText = (allowed: string[]) => t("İzin verilen değerler: {values}", { values: allowed.join(", ") });

function expected(type: string): string | null {
  switch (type) {
    case "integer":
      return t("Tam sayı bekleniyor");
    case "number":
      return t("Sayı bekleniyor");
    case "boolean":
      return t("true veya false bekleniyor");
    case "string":
      return t("Metin bekleniyor");
    case "array":
      return t("Liste bekleniyor");
    case "object":
      return t("Nesne bekleniyor");
    default:
      return null;
  }
}
