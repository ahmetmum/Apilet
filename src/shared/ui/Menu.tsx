import { Ellipsis } from "lucide-react";
import { DropdownMenu } from "radix-ui";

export interface MenuItem {
  label: string;
  danger?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export function Menu({ label, items }: { label: string; items: MenuItem[] }) {
  return (
    // `modal`, sayfaya CSP'nin engellediği satır içi bir stil ekler.
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger
        aria-label={label}
        className="rounded p-1 text-muted outline-accent hover:bg-selected hover:text-ink focus-visible:outline-2"
      >
        <Ellipsis aria-hidden className="size-4" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          className="z-10 min-w-44 rounded-md border border-line bg-page p-1 text-ink shadow-lg"
        >
          {items.map((item) => (
            <DropdownMenu.Item
              key={item.label}
              disabled={item.disabled}
              onSelect={item.onSelect}
              className={`cursor-default rounded px-2 py-1.5 outline-none data-disabled:opacity-50 data-highlighted:bg-selected ${
                item.danger ? "text-danger-ink" : ""
              }`}
            >
              {item.label}
            </DropdownMenu.Item>
          ))}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
