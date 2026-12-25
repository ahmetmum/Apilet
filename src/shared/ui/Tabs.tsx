import { Tabs as Primitive } from "radix-ui";
import type { ReactNode } from "react";

export interface TabItem {
  value: string;
  label: string;
  /** Sekme adının yanında gösterilen sayı; 0 ise gizlenir. */
  count?: number;
  content: ReactNode;
}

interface TabsProps {
  label: string;
  items: TabItem[];
  trailing?: ReactNode;
}

export function Tabs({ label, items, trailing }: TabsProps) {
  return (
    <Primitive.Root defaultValue={items[0]?.value} className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-wrap items-center justify-between gap-x-4 border-b border-line px-3">
        <Primitive.List aria-label={label} className="flex gap-1">
          {items.map(({ value, label: text, count = 0 }) => (
            <Primitive.Trigger
              key={value}
              value={value}
              className="border-b-2 border-transparent px-2 py-2 text-muted outline-accent hover:text-ink focus-visible:outline-2 data-[state=active]:border-accent data-[state=active]:text-ink"
            >
              {count > 0 ? `${text} (${count})` : text}
            </Primitive.Trigger>
          ))}
        </Primitive.List>
        {trailing}
      </div>
      {items.map(({ value, content }) => (
        <Primitive.Content key={value} value={value} className="min-h-0 flex-1 overflow-auto p-3 outline-none">
          {content}
        </Primitive.Content>
      ))}
    </Primitive.Root>
  );
}
