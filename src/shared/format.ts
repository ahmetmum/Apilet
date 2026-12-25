import { currentLanguage, t } from "./i18n";

const formats = (locale: string) => ({
  number: new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }),
  time: new Intl.DateTimeFormat(locale, { dateStyle: "short", timeStyle: "medium" }),
});
const FORMATS = { tr: formats("tr-TR"), en: formats("en-GB") };

const formatNumber = (value: number) => FORMATS[currentLanguage()].number.format(value);

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${formatNumber(bytes / 1024)} KB`;
  return `${formatNumber(bytes / 1024 ** 2)} MB`;
}

export function formatDuration(ms: number): string {
  return ms < 1000 ? `${formatNumber(ms)} ms` : t("{seconds} sn", { seconds: formatNumber(ms / 1000) });
}

export const formatTime = (unixMs: number) => FORMATS[currentLanguage()].time.format(unixMs);

export function statusColor(status: number): string {
  if (status < 300) return "text-ok";
  return status < 500 ? "text-warn" : "text-danger-ink";
}
