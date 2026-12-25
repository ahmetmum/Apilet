import { create } from "zustand";
import type { Language } from "../ipc";
import { en } from "./en";

/** Arayüzdeki Türkçe metin. Anahtar kendisidir; İngilizcesi `en.ts` içinde yoksa derlenmez. */
export type Text = keyof typeof en;

/** Kökte dinlenir; dil değişince bütün arayüz yeniden çizilir. */
export const useLanguage = create<{ language: Language }>()(() => ({ language: "tr" }));

export const currentLanguage = () => useLanguage.getState().language;

/** Metnin geçerli dildeki karşılığı; `{ad}` yerlerine verilen değerler yazılır. */
export function t(text: Text, values: Record<string, string | number> = {}): string {
  const pattern: string = currentLanguage() === "en" ? en[text] : text;
  return pattern.replace(/\{(\w+)\}/g, (placeholder, name: string) => String(values[name] ?? placeholder));
}
