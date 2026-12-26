import { ArrowRight } from "lucide-react";
import type { ReactNode } from "react";
import { t } from "../../shared/i18n";

/** Henüz koleksiyonu ve geçmişi olmayan workspace'te genel akışı gösterir. */
export function FlowGuide() {
  const steps = [
    {
      title: t("İsteği hazırlayın"),
      text: t("Adresi yazın, cURL yapıştırın veya workspace menüsünden Swagger ya da Postman dosyası aktarın."),
      art: <RequestArt />,
    },
    {
      title: t("Değişkenleri tanımlayın"),
      text: t("Sunucu adresi ve token gibi değerleri ortama göre değiştirin. Bu adım isteğe bağlıdır."),
      art: <VariablesArt />,
    },
    {
      title: t("Gönderin"),
      text: t("Yanıtın gövdesi, header'ları ve süresi bu alanda görünür."),
      art: <ResponseArt />,
    },
    {
      title: t("Kaydedin"),
      text: t("Ctrl+S isteği koleksiyona ekler; sonra soldan açarsınız."),
      art: <CollectionArt />,
    },
  ];
  return (
    <div className="@container flex min-h-0 flex-1 overflow-auto p-6">
      <ol aria-label={t("Genel akış")} className="m-auto grid max-w-4xl grid-cols-2 gap-x-10 gap-y-6 @2xl:grid-cols-4">
        {steps.map(({ title, text, art }, index) => (
          <li key={title} className="relative flex flex-col items-center text-center">
            {index > 0 && (
              <ArrowRight aria-hidden className="absolute top-9 -left-7 hidden size-4 text-muted @2xl:block" />
            )}
            <svg aria-hidden viewBox="0 0 144 88" className="mb-3 w-36 max-w-full">
              <rect x="1" y="1" width="142" height="86" rx="8" className="fill-page stroke-line" />
              {art}
            </svg>
            <p className="font-medium">
              {index + 1}. {title}
            </p>
            <p className="mt-1 text-muted">{text}</p>
          </li>
        ))}
      </ol>
    </div>
  );
}

const Bar = ({ x, y, width, className = "fill-line" }: { x: number; y: number; width: number; className?: string }) => (
  <rect x={x} y={y} width={width} height="6" rx="3" className={className} />
);

const Code = ({ x, y, className, children }: { x: number; y: number; className: string; children: ReactNode }) => (
  <text x={x} y={y} fontSize="10" className={`font-mono font-semibold ${className}`}>
    {children}
  </text>
);

function RequestArt() {
  return (
    <>
      <rect x="12" y="14" width="120" height="20" rx="4" className="fill-panel stroke-line" />
      <Code x={18} y={27.5} className="fill-accent">
        GET
      </Code>
      <Bar x={44} y={21} width={76} />
      <Bar x={12} y={48} width={34} />
      <Bar x={54} y={48} width={62} />
      <Bar x={12} y={64} width={26} />
      <Bar x={54} y={64} width={44} />
    </>
  );
}

function VariablesArt() {
  return (
    <>
      <Code x={36} y={26} className="fill-accent">
        {"{{baseUrl}}"}
      </Code>
      <path d="M72 34v8M72 42H40v8M72 42h32v8" className="fill-none stroke-muted" />
      {[12, 76].map((x, index) => (
        <g key={x}>
          <rect x={x} y="50" width="56" height="22" rx="4" className="fill-panel stroke-line" />
          <circle cx={x + 11} cy="61" r="3.5" className={index === 0 ? "fill-ok" : "fill-warn"} />
          <Bar x={x + 20} y={58} width={28} />
        </g>
      ))}
    </>
  );
}

function ResponseArt() {
  return (
    <>
      <rect x="96" y="12" width="36" height="18" rx="4" className="fill-accent" />
      <path d="M109 16.5l10 4.5-10 4.5 2-4.5z" className="fill-on-accent" />
      <Bar x={12} y={18} width={76} />
      <path d="M1 40h142" className="stroke-line" />
      <Code x={12} y={56} className="fill-ok">
        200 OK
      </Code>
      <Bar x={12} y={66} width={88} />
    </>
  );
}

function CollectionArt() {
  return (
    <>
      <path d="M14 16h7l3 3h9v10H14z" strokeLinejoin="round" className="fill-none stroke-muted" />
      <Bar x={40} y={20} width={56} />
      <rect x="20" y="36" width="112" height="16" rx="4" className="fill-selected" />
      <Bar x={28} y={41} width={18} className="fill-accent" />
      <Bar x={52} y={41} width={64} className="fill-muted" />
      <Bar x={28} y={61} width={18} className="fill-accent" />
      <Bar x={52} y={61} width={48} />
    </>
  );
}
