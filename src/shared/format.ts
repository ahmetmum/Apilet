const number = new Intl.NumberFormat("tr-TR", { maximumFractionDigits: 1 });
const time = new Intl.DateTimeFormat("tr-TR", { dateStyle: "short", timeStyle: "medium" });

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${number.format(bytes / 1024)} KB`;
  return `${number.format(bytes / 1024 ** 2)} MB`;
}

export function formatDuration(ms: number): string {
  return ms < 1000 ? `${number.format(ms)} ms` : `${number.format(ms / 1000)} sn`;
}

export const formatTime = (unixMs: number) => time.format(unixMs);

export function statusColor(status: number): string {
  if (status < 300) return "text-ok";
  return status < 500 ? "text-warn" : "text-danger-ink";
}
