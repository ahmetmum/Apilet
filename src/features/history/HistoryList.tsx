import { History } from "lucide-react";
import { useEffect, useState } from "react";
import { formatTime, statusColor } from "../../shared/format";
import { t } from "../../shared/i18n";
import { clearHistory, getHistoryLimit, setHistoryLimit } from "../../shared/ipc";
import { attempt } from "../../shared/notice";
import { confirm } from "../../shared/ui/dialogs";
import { EmptyState } from "../../shared/ui/EmptyState";
import { useTabs } from "../request/store";
import { useLibrary } from "../workspaces/store";
import { useHistory } from "./store";

const LIMITS = [0, 100, 500, 2000];

export function HistoryList() {
  const workspaceId = useLibrary((state) => state.current?.id);
  const { items, refresh } = useHistory();
  const [limit, setLimit] = useState<number | null>(null);

  useEffect(() => {
    void attempt(getHistoryLimit).then((stored) => stored !== undefined && setLimit(stored));
  }, []);
  if (workspaceId === undefined) return null;

  const changeLimit = async (next: number) => {
    const accepted =
      items.length <= next ||
      (await confirm({
        title: t("Eski kayıtlar silinsin mi?"),
        text: t("Her workspace'te en yeni {count} kayıt kalır. Bu işlem geri alınamaz.", { count: next }),
        action: t("Sil"),
      }));
    if (!accepted) return;
    await setHistoryLimit(next);
    setLimit(next);
    await refresh(workspaceId);
  };
  const clear = async () => {
    const accepted = await confirm({
      title: t("Geçmiş temizlensin mi?"),
      text: t("Bu workspace'in bütün geçmişi silinir. Bu işlem geri alınamaz."),
      action: t("Temizle"),
    });
    if (!accepted) return;
    await clearHistory(workspaceId);
    await refresh(workspaceId);
  };

  return (
    <div className="flex h-full flex-col gap-2">
      <div className="flex items-center gap-2">
        <select
          aria-label={t("Geçmiş sınırı")}
          title={t("Workspace başına saklanan kayıt")}
          className="control flex-1"
          disabled={limit === null}
          value={limit ?? 500}
          onChange={(event) => void attempt(() => changeLimit(Number(event.target.value)))}
        >
          {LIMITS.map((value) => (
            <option key={value} value={value}>
              {value === 0 ? t("Geçmiş kapalı") : t("Son {count} kayıt", { count: value })}
            </option>
          ))}
        </select>
        <button type="button" className="button" disabled={items.length === 0} onClick={() => void attempt(clear)}>
          {t("Temizle")}
        </button>
      </div>
      {items.length === 0 ? (
        <EmptyState icon={History} title={t("Geçmiş boş")} description={t("Kimlik bilgileri geçmişe yazılmaz.")} />
      ) : (
        <ul className="min-h-0">
          {items.map((item) => (
            <li key={item.id} className="[contain-intrinsic-size:auto_2.75rem] [content-visibility:auto]">
              <button
                type="button"
                title={item.error ?? item.url}
                className="flex w-full flex-col rounded px-2 py-1 text-left outline-accent hover:bg-selected focus-visible:outline-2"
                onClick={() => void attempt(() => useTabs.getState().openFromHistory(item.id))}
              >
                <span className="flex w-full gap-2">
                  <span className="font-mono text-[11px] leading-5 font-semibold text-accent">{item.method}</span>{" "}
                  <span className="truncate">{item.url}</span>
                </span>
                <span className="flex gap-2 text-[11px] text-muted">
                  {item.status === null ? (
                    <span className="text-danger-ink">{t("Hata")}</span>
                  ) : (
                    <span className={statusColor(item.status)}>{item.status}</span>
                  )}
                  {formatTime(item.created_at)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
