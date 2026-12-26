const WIDTHS = ["w-1/12", "w-1/3", "w-1/2", "w-2/5", "w-3/5", "w-1/4"];

/** Metin yüklenirken yerini tutan satırlar. Kısa beklemede göz kırpmasın diye gecikmeli belirir. */
export function Skeleton() {
  return (
    <div aria-hidden data-testid="skeleton" className="skeleton flex flex-col gap-3 overflow-hidden">
      {WIDTHS.map((width) => (
        <div key={width} className={`h-3 shrink-0 rounded bg-selected motion-safe:animate-pulse ${width}`} />
      ))}
    </div>
  );
}
