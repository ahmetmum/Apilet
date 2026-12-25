import type { Language } from "../../shared/ipc";

interface LanguageSwitcherProps {
  value: Language;
  onChange: (language: Language) => void;
}

/** Adları çevrilmez; yanlış dilde kalan kullanıcı da kendi dilini bulabilir. */
export function LanguageSwitcher({ value, onChange }: LanguageSwitcherProps) {
  return (
    <select
      aria-label="Dil / Language"
      title="Dil / Language"
      className="control"
      value={value}
      onChange={(event) => onChange(event.target.value as Language)}
    >
      <option value="tr">Türkçe</option>
      <option value="en">English</option>
    </select>
  );
}
