import { useEnvironments } from "../features/environments/store";
import { useLanguage } from "../shared/i18n";
import { getLanguage, type Language, setLanguage } from "../shared/ipc";
import { attempt } from "../shared/notice";

function show(language: Language) {
  useLanguage.setState({ language });
  document.documentElement.lang = language;
}

/** Kayıtlı dili uygular; ilk açılışta sistem diline göre seçer ve kaydeder. */
export async function loadLanguage() {
  // Veritabanı açılamadıysa hatayı workspace açılırken uygulama gösterir.
  const stored = await getLanguage().catch(() => null);
  const language = stored ?? (navigator.language.toLowerCase().startsWith("tr") ? "tr" : "en");
  show(language);
  if (stored === null) await setLanguage(language).catch(() => undefined);
}

export async function changeLanguage(language: Language) {
  show(language);
  await attempt(async () => {
    await setLanguage(language);
    // Değişken ipuçlarındaki hata metinleri Rust'tan gelir.
    const { workspaceId, activeId, load } = useEnvironments.getState();
    if (workspaceId !== null) await load(workspaceId, activeId);
  });
}
