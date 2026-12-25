import { useEffect, useRef, useState } from "react";
import { errorMessage, getTheme, setTheme, type ThemePreference } from "../shared/ipc";
import { notify } from "../shared/notice";

/** Tema tercihini yükler, uygular ve kaydeder. */
export function useTheme() {
  const [theme, setCurrent] = useState<ThemePreference>("system");
  const changed = useRef(false);

  useEffect(() => {
    getTheme().then(
      // Yükleme bitmeden yapılan seçim ezilmez.
      (stored) => {
        if (!changed.current) setCurrent(stored);
      },
      (reason: unknown) => notify(errorMessage(reason)),
    );
  }, []);

  useEffect(() => {
    // "system" için öznitelik kaldırılır; renkleri `prefers-color-scheme` belirler.
    if (theme === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
  }, [theme]);

  const changeTheme = (next: ThemePreference) => {
    changed.current = true;
    setCurrent(next);
    setTheme(next).catch((reason: unknown) => notify(errorMessage(reason)));
  };

  return { theme, changeTheme };
}
