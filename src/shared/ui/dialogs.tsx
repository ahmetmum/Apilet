import { useState } from "react";
import { create } from "zustand";
import { Modal } from "./Modal";

interface ConfirmOptions {
  title: string;
  text: string;
  action: string;
}

interface PromptOptions {
  title: string;
  label: string;
  action: string;
  initial?: string;
}

type Open =
  | { kind: "confirm"; options: ConfirmOptions; resolve: (accepted: boolean) => void }
  | { kind: "prompt"; options: PromptOptions; resolve: (value: string | null) => void };

const useDialog = create<{ open: Open | null }>()(() => ({ open: null }));

const close = () => useDialog.setState({ open: null });

/** Geri alınamayan bir iş için onay ister. */
export const confirm = (options: ConfirmOptions) =>
  new Promise<boolean>((resolve) => useDialog.setState({ open: { kind: "confirm", options, resolve } }));

/** Ad sorar; vazgeçilirse `null` döner. */
export const prompt = (options: PromptOptions) =>
  new Promise<string | null>((resolve) => useDialog.setState({ open: { kind: "prompt", options, resolve } }));

export function DialogHost() {
  const open = useDialog((state) => state.open);
  if (open?.kind === "confirm") {
    const finish = (accepted: boolean) => {
      close();
      open.resolve(accepted);
    };
    return (
      <Modal
        title={open.options.title}
        confirmLabel={open.options.action}
        danger
        onConfirm={() => finish(true)}
        onCancel={() => finish(false)}
      >
        <p>{open.options.text}</p>
      </Modal>
    );
  }
  if (open?.kind === "prompt") {
    return (
      <PromptModal
        options={open.options}
        onFinish={(value) => {
          close();
          open.resolve(value);
        }}
      />
    );
  }
  return null;
}

function PromptModal({ options, onFinish }: { options: PromptOptions; onFinish: (value: string | null) => void }) {
  const [value, setValue] = useState(options.initial ?? "");
  return (
    <Modal
      title={options.title}
      confirmLabel={options.action}
      confirmDisabled={value.trim() === ""}
      onConfirm={() => onFinish(value.trim())}
      onCancel={() => onFinish(null)}
    >
      <label className="flex flex-col gap-1.5">
        <span className="text-muted">{options.label}</span>
        <input
          autoFocus
          className="control"
          autoComplete="off"
          value={value}
          onFocus={(event) => event.target.select()}
          onChange={(event) => setValue(event.target.value)}
        />
      </label>
    </Modal>
  );
}
