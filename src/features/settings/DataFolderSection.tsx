import { useEffect, useState } from "react";
import { t } from "../../shared/i18n";
import { type DataFolder, type DataFolders, getDataFolders, pickDataFolder } from "../../shared/ipc";
import { attempt } from "../../shared/notice";

interface DataFolderSectionProps {
  /** Seçilmiş, henüz uygulanmamış klasör. */
  selected: DataFolder | null;
  disabled: boolean;
  onSelect: (folder: DataFolder | null) => void;
}

/** Verilerin durduğu klasör. Seçim, pencere kaydedilince uygulanır. */
export function DataFolderSection({ selected, disabled, onSelect }: DataFolderSectionProps) {
  const [folders, setFolders] = useState<DataFolders | null>(null);
  useEffect(() => void attempt(getDataFolders).then((found) => found && setFolders(found)), []);
  if (!folders) return null;

  const { current, default: standard } = folders;
  const select = (folder: DataFolder) => onSelect(folder.path === current.path ? null : folder);
  const pick = () =>
    void attempt(async () => {
      const folder = await pickDataFolder();
      if (folder) select(folder);
    });

  return (
    <>
      <h3 className="font-semibold">{t("Veri klasörü")}</h3>
      <p className="text-muted">
        {t("Bütün workspace'ler, koleksiyonlar, ortamlar ve geçmiş bu klasörde durur.")}
      </p>
      <p className="rounded-md border border-line px-3 py-2 font-mono break-all select-text">
        {(selected ?? current).path}
      </p>
      <div className="flex flex-wrap gap-2">
        <button type="button" className="button" disabled={disabled} onClick={pick}>
          {t("Klasör seç…")}
        </button>
        {(selected ?? current).path !== standard.path && (
          <button type="button" className="button" disabled={disabled} onClick={() => select(standard)}>
            {t("Varsayılan klasöre dön")}
          </button>
        )}
      </div>
      {selected !== null && (
        <p role="status" className="rounded-md bg-selected px-3 py-2">
          {selected.has_data
            ? t("Bu klasörde Apilet verisi var. Kaydedince o veriler açılır; şimdiki verileriniz yerinde kalır, birleştirilmez.")
            : current.has_data
              ? t("Kaydedince bütün veriler bu klasöre taşınır. Eski veritabanı, yedek olarak apilet-old adıyla eski klasörde kalır.")
              : t("Şimdiki klasöre ulaşılamıyor. Kaydedince bu klasörde boş bir veritabanı açılır.")}
        </p>
      )}
    </>
  );
}
