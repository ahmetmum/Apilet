import type { ReactNode } from "react";

/** Etiketi solda, denetimi sağda olan ayar satırı. */
export function LabeledRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="grid grid-cols-[10rem_minmax(0,28rem)] items-center gap-3">
      <span className="text-muted">{label}</span>
      {children}
    </label>
  );
}
