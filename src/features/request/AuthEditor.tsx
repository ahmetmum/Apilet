import { t } from "../../shared/i18n";
import type { ApiKeyPlacement, Auth } from "../../shared/ipc";
import { LabeledRow } from "../../shared/ui/LabeledRow";
import { TemplateInput } from "../environments/TemplateInput";

const types = (): { value: Auth["type"]; label: string }[] => [
  { value: "none", label: t("Yok") },
  { value: "basic", label: "Basic" },
  { value: "bearer", label: "Bearer" },
  { value: "api_key", label: "API key" },
  { value: "kerberos", label: "Kerberos" },
];

function initial(type: Auth["type"]): Auth {
  switch (type) {
    case "none":
      return { type };
    case "basic":
      return { type, username: "", password: "" };
    case "bearer":
      return { type, token: "" };
    case "api_key":
      return { type, name: "X-API-Key", value: "", placement: "header" };
    case "kerberos":
      return { type, spn: null, delegate: false };
  }
}

interface TextRowProps {
  label: string;
  value: string;
  secret?: boolean;
  placeholder?: string;
  onChange: (value: string) => void;
}

function TextRow({ label, value, secret = false, placeholder, onChange }: TextRowProps) {
  return (
    <LabeledRow label={label}>
      <TemplateInput
        type={secret ? "password" : "text"}
        className="control font-mono"
        placeholder={placeholder}
        autoComplete="off"
        spellCheck={false}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </LabeledRow>
  );
}

interface AuthEditorProps {
  auth: Auth;
  onChange: (auth: Auth) => void;
}

export function AuthEditor({ auth, onChange }: AuthEditorProps) {
  return (
    <div className="flex flex-col gap-3">
      <LabeledRow label={t("Yöntem")}>
        <select
          className="control"
          value={auth.type}
          onChange={(event) => onChange(initial(event.target.value as Auth["type"]))}
        >
          {types().map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </LabeledRow>
      {auth.type === "basic" && (
        <>
          <TextRow
            label={t("Kullanıcı adı")}
            value={auth.username}
            onChange={(username) => onChange({ ...auth, username })}
          />
          <TextRow
            label={t("Parola")}
            secret
            value={auth.password}
            onChange={(password) => onChange({ ...auth, password })}
          />
        </>
      )}
      {auth.type === "bearer" && (
        <TextRow label="Token" secret value={auth.token} onChange={(token) => onChange({ ...auth, token })} />
      )}
      {auth.type === "api_key" && (
        <>
          <TextRow label={t("Ad")} value={auth.name} onChange={(name) => onChange({ ...auth, name })} />
          <TextRow label={t("Değer")} secret value={auth.value} onChange={(value) => onChange({ ...auth, value })} />
          <LabeledRow label={t("Yer")}>
            <select
              className="control"
              value={auth.placement}
              onChange={(event) => onChange({ ...auth, placement: event.target.value as ApiKeyPlacement })}
            >
              <option value="header">Header</option>
              <option value="query">{t("URL parametresi")}</option>
            </select>
          </LabeledRow>
        </>
      )}
      {auth.type === "kerberos" && (
        <>
          <p className="text-muted">{t("Mevcut Windows oturumu kullanılır; parola istenmez.")}</p>
          <TextRow
            label="SPN"
            placeholder="HTTP/<host>"
            value={auth.spn ?? ""}
            onChange={(spn) => onChange({ ...auth, spn: spn === "" ? null : spn })}
          />
          <LabeledRow label={t("Delegasyona izin ver")}>
            <input
              type="checkbox"
              className="size-4 accent-accent"
              checked={auth.delegate}
              onChange={(event) => onChange({ ...auth, delegate: event.target.checked })}
            />
          </LabeledRow>
          {auth.delegate && (
            <p className="text-warn">{t("Sunucu, kimliğinizle başka servislere erişebilir. Yalnızca güvendiğiniz sunucuda açın.")}</p>
          )}
        </>
      )}
    </div>
  );
}
