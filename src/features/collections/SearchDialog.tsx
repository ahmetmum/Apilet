import { useEffect, useId, useRef, useState } from "react";
import { t } from "../../shared/i18n";
import { attempt } from "../../shared/notice";
import { useTabs } from "../request/store";
import { useLibrary } from "../workspaces/store";
import { searchTree } from "./search";

/** Açık workspace'in isteklerinde arama; oklarla seçilir, Enter ile açılır. */
export function SearchDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const listId = useId();
  const tree = useLibrary((state) => state.tree);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const hits = searchTree(tree, query);
  const index = Math.min(selected, hits.length - 1);
  const optionId = (at: number) => `${listId}-${at}`;

  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);
  useEffect(() => {
    document.getElementById(`${listId}-${index}`)?.scrollIntoView?.({ block: "nearest" });
  }, [listId, index]);

  const open = (id: string) => {
    onClose();
    void attempt(() => useTabs.getState().openRequest(id));
  };

  return (
    <dialog
      ref={dialog}
      aria-label={t("İstek ara")}
      className="mx-auto mt-24 w-[36rem] max-w-[calc(100vw-2rem)] rounded-lg border border-line bg-page p-2 text-ink shadow-xl backdrop:bg-black/40"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => {
        // Pencerenin dışına, yani arka plana tıklandı.
        if (event.target === dialog.current) onClose();
      }}
    >
      <input
        autoFocus
        role="combobox"
        aria-label={t("Ara")}
        aria-expanded
        aria-controls={listId}
        aria-activedescendant={hits.length > 0 ? optionId(index) : undefined}
        className="control w-full"
        placeholder={t("Ad, adres, yöntem veya klasör")}
        autoComplete="off"
        spellCheck={false}
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setSelected(0);
        }}
        onKeyDown={(event) => {
          const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
          if (step !== undefined && hits.length > 0) {
            event.preventDefault();
            setSelected((index + step + hits.length) % hits.length);
          } else if (event.key === "Enter") {
            const hit = hits[index];
            if (hit) open(hit.request.id);
          }
        }}
      />
      <ul id={listId} role="listbox" aria-label={t("Bulunan istekler")} className="mt-2 max-h-96 overflow-y-auto">
        {hits.map(({ request, path }, at) => (
          <li
            key={request.id}
            id={optionId(at)}
            role="option"
            aria-selected={at === index}
            className="flex cursor-default items-baseline gap-2 rounded px-2 py-1.5 hover:bg-selected aria-selected:bg-selected"
            onClick={() => open(request.id)}
          >
            <span className="font-mono text-[11px] font-semibold text-accent">{request.method}</span>{" "}
            <span className="shrink-0">{request.name}</span>{" "}
            <span className="ml-auto truncate text-muted">{path}</span>
          </li>
        ))}
      </ul>
      {hits.length === 0 && <p className="p-2 text-muted">{t("Eşleşen istek yok.")}</p>}
    </dialog>
  );
}
