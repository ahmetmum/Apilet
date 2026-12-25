import { Tooltip } from "radix-ui";
import { type ComponentProps, useState } from "react";
import { findReferences } from "../../shared/template";
import { describe, useEnvironments } from "./store";

/** `{{degisken}}` içeren metin alanı; üzerine gelince değerleri ve katmanlarını gösterir. */
export function TemplateInput(props: ComponentProps<"input"> & { value: string }) {
  const [open, setOpen] = useState(false);
  const previews = useEnvironments((state) => state.previews);
  const names = [...new Set(findReferences(props.value).map(({ name }) => name))];
  const items = names.map((name) => ({ name, ...describe(previews, name) }));
  const problem = items.some((item) => item.problem);
  return (
    <Tooltip.Provider delayDuration={200}>
      {/* Başvuru yokken de aynı ağaç kalır; yoksa yazarken odak kaybolur. */}
      <Tooltip.Root open={open && items.length > 0} onOpenChange={setOpen}>
        <Tooltip.Trigger asChild>
          <input {...props} className={`${props.className ?? ""} ${problem ? "border-warn" : ""}`} />
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content
            side="bottom"
            align="start"
            sideOffset={4}
            className="z-10 max-w-lg rounded-md border border-line bg-panel px-3 py-2 text-ink shadow-lg"
          >
            <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1.5">
              {items.map(({ name, text, layer, problem: failed }) => (
                <div key={name} className="contents">
                  <dt className="font-mono text-accent">{name}</dt>
                  <dd>
                    <span className={`font-mono break-all ${failed ? "text-warn" : ""}`}>{text}</span>
                    {layer !== null && <span className="block text-[11px] text-muted">{layer}</span>}
                  </dd>
                </div>
              ))}
            </dl>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Tooltip.Provider>
  );
}
