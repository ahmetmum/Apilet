import { Monitor, Moon, Sun } from "lucide-react";
import { t } from "../../shared/i18n";
import type { ThemePreference } from "../../shared/ipc";

const options = (): { value: ThemePreference; label: string; icon: typeof Sun }[] => [
  { value: "system", label: t("Sistem teması"), icon: Monitor },
  { value: "light", label: t("Açık tema"), icon: Sun },
  { value: "dark", label: t("Koyu tema"), icon: Moon },
];

interface ThemeSwitcherProps {
  value: ThemePreference;
  onChange: (theme: ThemePreference) => void;
}

export function ThemeSwitcher({ value, onChange }: ThemeSwitcherProps) {
  return (
    <fieldset className="flex rounded-md border border-line p-0.5">
      <legend className="sr-only">{t("Tema")}</legend>
      {options().map(({ value: option, label, icon: Icon }) => (
        <label
          key={option}
          title={label}
          className="cursor-pointer rounded p-1.5 text-muted hover:text-ink has-checked:bg-selected has-checked:text-ink has-focus-visible:outline-2 has-focus-visible:outline-accent"
        >
          <input
            type="radio"
            name="theme"
            className="sr-only"
            aria-label={label}
            checked={value === option}
            onChange={() => onChange(option)}
          />
          <Icon aria-hidden className="size-4" />
        </label>
      ))}
    </fieldset>
  );
}
