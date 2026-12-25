import { type ReactNode, useEffect, useId, useRef } from "react";
import { t } from "../i18n";
import { useNotice } from "../notice";

interface ModalProps {
  title: string;
  confirmLabel: string;
  danger?: boolean;
  confirmDisabled?: boolean;
  wide?: boolean;
  /** Yalnızca bilgi veren pencerede "Vazgeç" gösterilmez. */
  informative?: boolean;
  children: ReactNode;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Tarayıcının kendi `<dialog>` öğesi; odak kapanı ve Esc desteği hazır gelir. */
export function Modal({ title, confirmLabel, danger, confirmDisabled, wide, informative, children, onConfirm, onCancel }: ModalProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const notice = useNotice((state) => state.message);
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      aria-labelledby={titleId}
      className={`m-auto ${wide ? "w-[56rem]" : "w-96"} max-w-[calc(100vw-2rem)] rounded-lg border border-line bg-page p-5 text-ink shadow-xl backdrop:bg-black/40`}
      onCancel={(event) => {
        event.preventDefault();
        onCancel();
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target instanceof HTMLInputElement && !confirmDisabled) onConfirm();
      }}
    >
      <h2 id={titleId} className="mb-3 text-sm font-semibold">
        {title}
      </h2>
      <div className="flex flex-col gap-3">{children}</div>
      {/* Uygulamanın üstündeki bildirim, açık pencerenin arkasında kalır. */}
      {notice !== null && (
        <p role="alert" className="mt-3 rounded-md bg-danger px-3 py-2 text-danger-ink">
          {notice}
        </p>
      )}
      <div className="mt-5 flex justify-end gap-2">
        {!informative && (
          <button type="button" className="button" onClick={onCancel}>
            {t("Vazgeç")}
          </button>
        )}
        <button
          type="button"
          className={`button ${danger ? "border-danger-ink text-danger-ink" : "button-primary"}`}
          disabled={confirmDisabled}
          onClick={onConfirm}
        >
          {confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
