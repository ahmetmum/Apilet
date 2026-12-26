**Türkçe** | [English](ROADMAP.en.md)

# Apilet Yol Haritası

## 1. Klasör yapısı

```
crates/
  client-core/      # modeller, değişken çözümleme, hata tipleri
  client-http/      # HttpEngine, Reqwest uygulaması, yönlendirme, iptal
  client-auth/      # Basic, Bearer, API key, Kerberos (SSPI)
  client-storage/   # rusqlite, migration'lar, repository'ler, sır şifreleme
src-tauri/          # Tauri komutları, uygulama durumu, paketleme
src/
  app/              # yerleşim, tema, kısayollar
  features/
    workspaces/  collections/  request/  response/
    environments/  history/  settings/
  shared/
    i18n/           # t() ve İngilizce sözlük
    ipc/            # tek invoke noktası ve üretilen tipler
    ui/             # ortak bileşenler
```

Bağımlılık yönü: `src-tauri` -> `client-http`, `client-auth`, `client-storage` -> `client-core`.

## 2. Temel kararlar

| Konu | Karar |
|---|---|
| Ana veri kaynağı | SQLite, WAL modunda, ayrı bir yazıcı thread'i |
| Kimlikler | UUID v7, TEXT |
| İstek içeriği | `spec_json`; içinde `version` alanı var |
| Büyük yanıt | 1 MB üstü geçici dosyaya akar, UI parça parça okur |
| Yönlendirme | Reqwest'inki kapalı; zinciri biz izleriz |
| TLS | Windows sertifika deposu, isteğe bağlı ek CA dosyası; doğrulama istek başına kapatılabilir |
| Sırlar | AES-256-GCM; ana anahtar işletim sisteminin kasasında |
| WebView2 | İki paket: normal (`embedBootstrapper`, eksikse Microsoft'tan iner) ve çevrimdışı (`offlineInstaller`) |
| Dil | Türkçe ve İngilizce, yeni bağımlılık olmadan. Kaynak metin Türkçedir: React'te `t("…")` ve `shared/i18n/en.ts`, Rust'ta `tr!("…", "…")` |
| HTML önizleme | Script'i kapalı, sandbox'lı iframe |

### Değişken önceliği

Yüksekten düşüğe:

1. Workspace, seçili ortama özel
2. Workspace, tüm ortamlar
3. Global, seçili ortama özel
4. Global, tüm ortamlar

Kapalı değişken yok sayılır, alt katmandaki değer geçerli olur. Bir değer başka
değişkene başvurabilir; döngü varsa hata verilir. Çözülemeyen değişkenler
topluca listelenir ve istek gönderilmez.

### Sırlar

Windows Credential Manager kayıt başına 2560 bayt kabul eder; uzun JWT'ler sığmaz.
Bu yüzden orada yalnızca bir ana anahtar durur. Sırlar bu anahtarla AES-256-GCM
kullanılarak şifrelenir ve `secrets` tablosunda tutulur. Her kayıtta yeni nonce kullanılır.

### Kerberos

- Mevcut Windows oturumu kullanılır, parola istenmez.
- SSPI `Negotiate` paketi; bağlantı HTTP/1.1'e sabitlenir.
- Varsayılan SPN `HTTP/<host>`, istek bazında değiştirilebilir.
- Üretilen token gönderilmeden önce denetlenir; `NTLMSSP` içeriyorsa istek durdurulur.
- Delegasyon varsayılan olarak kapalıdır.
- Channel binding için arayüzde yer ayrılır.
- Windows dışında "desteklenmiyor" hatası döner.

## 3. Veritabanı şeması

```sql
CREATE TABLE environments (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  color TEXT,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE workspaces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  active_environment_id TEXT REFERENCES environments(id) ON DELETE SET NULL
);

CREATE TABLE collections (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE folders (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE requests (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  method TEXT NOT NULL,
  url TEXT NOT NULL,
  spec_json TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE secrets (
  id TEXT PRIMARY KEY,
  nonce BLOB NOT NULL,
  ciphertext BLOB NOT NULL
);

-- workspace_id NULL: global. environment_id NULL: tüm ortamlar.
CREATE TABLE variables (
  id TEXT PRIMARY KEY,
  workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
  environment_id TEXT REFERENCES environments(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  value TEXT,
  secret_id TEXT REFERENCES secrets(id),
  enabled INTEGER NOT NULL DEFAULT 1,
  CHECK ((value IS NULL) <> (secret_id IS NULL))
);

CREATE TABLE tabs (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  request_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  draft_json TEXT,
  is_active INTEGER NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE history (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  request_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  request_json TEXT NOT NULL,
  status INTEGER,
  error TEXT,
  duration_ms INTEGER,
  size_bytes INTEGER,
  response_headers_json TEXT,
  body_path TEXT,
  created_at INTEGER NOT NULL
);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- SQLite'ta NULL'lar birbirinden farklı sayıldığı için COALESCE gerekir.
CREATE UNIQUE INDEX ux_variables_scope
  ON variables (COALESCE(workspace_id, ''), COALESCE(environment_id, ''), key);
CREATE INDEX ix_collections_workspace ON collections (workspace_id, sort_order);
CREATE INDEX ix_folders_collection ON folders (collection_id, parent_id, sort_order);
CREATE INDEX ix_requests_collection ON requests (collection_id, folder_id, sort_order);
CREATE INDEX ix_history_workspace ON history (workspace_id, created_at DESC);
```

Her bağlantıda `PRAGMA foreign_keys = ON` çalıştırılır. Sahipsiz kalan `secrets`
kayıtlarını ve geçmişten düşen gövde dosyalarını uygulama temizler.

## 4. Fazlar

### Faz 1: İskelet

- [x] Cargo workspace, dört crate, Tauri 2 ve React projesi
- [x] ts-rs ile tip üretimi ve örnek bir uçtan uca komut
- [x] Migration altyapısı ve ilk şema
- [x] Değişken çözümleme fonksiyonu
- [x] Boş uygulama yerleşimi, koyu ve açık tema
- [x] Sıkı CSP, gerekli en az Tauri izni, pakete gömülü font ve ikonlar
- [x] Çevrimdışı Windows kurulum paketi

**Kabul:**
- Bölüm 2'deki dört katman, kapalı değişken, eksik değişken ve döngü testleri geçiyor.
- Migration boş veritabanında ve ikinci açılışta sorunsuz çalışıyor.
- Paket, interneti kapalı bir Windows makinede kuruluyor ve açılıyor.
- Açılış süresi ve boşta bellek (WebView2 süreçleri dahil) ölçülüp aşağıya yazıldı.

**Durum (2026-12-24):** Üçüncü kriter dışındakiler doğrulandı. Paket üretildi ve
geliştirme makinesinde kurulup açıldı; WebView2'siz ve internetsiz bir makinede
henüz denenmedi. Faz, bu deneme yapılınca biter.

### Faz 2: İstek, yanıt ve Kerberos

- [x] `HttpEngine`, method, URL, parametre ve header
- [x] JSON, metin, form ve multipart gövde
- [x] İptal, timeout, yönlendirme zinciri
- [x] Yanıt: durum, süre, boyut, header, JSON ve ham görünüm
- [x] Büyük yanıtın dosyaya akması ve parçalı okuma
- [x] Proxy, Windows sertifika deposu, ek CA
- [x] Basic, Bearer, API key
- [x] Kerberos: önce küçük bir deneme programı, sonra entegrasyon

**Kabul:**
- Yerel test sunucusuyla başarı, timeout, iptal ve yönlendirme testleri geçiyor.
- Farklı origin'e yönlendirmede `Authorization` gitmiyor.
- 50 MB yanıt arayüzü dondurmuyor.
- Kerberos, domain'e bağlı makinede gerçek bir iç servise karşı `200` dönüyor.
- NTLM'e düşme durumunda istek durup anlaşılır hata veriyor.

Bu fazda kayıt yoktur; kimlik bilgileri yalnızca bellekte tutulur.

**Durum (2026-12-24):** Kerberos'un gerçek bir iç serviste `200` dönmesi dışındaki
kriterler doğrulandı. Geliştirme makinesi domain'e bağlı olmadığı için o deneme
yapılamadı; faz, deneme yapılınca biter. Token üretimi tek başına şöyle denenir:
`cargo run -p client-auth --example negotiate -- HTTP/<host>`.

- 50 MB yanıt (yerel sunucu, release): 0,4 sn'de indi; en uzun kare boşluğu yüklerken
  37 ms, parçalar arasında gezerken 26 ms.
- NTLM'e düşme, domain dışı makinede gerçek SSPI ile denendi: sunucuya hiçbir şey gitmedi.
- Bilinen sınır: sistem vekil ayarındaki otomatik yapılandırma betiği (PAC) desteklenmez.

### Faz 3: Kalıcılık

- [x] Sır şifreleme (kayıttan önce tamamlanır)
- [x] Workspace oluşturma, değiştirme, silme
- [x] Koleksiyon, klasör ve istek ağacı; sürükleyip sıralama
- [x] Sekmeler ve kaydedilmemiş taslakların geri gelmesi
- [x] Geçmiş ve saklama sınırı
- [x] Konsol: oturumdaki isteklerin akışı; her adımda gerçekten giden header'lar ve
      DNS, bağlantı, TLS, bekleme ve indirme süreleri. Yalnızca bellekte tutulur, sırlar maskelenir
- [x] SSL doğrulamasını istek başına kapatma (varsayılan açık)
- [x] JSON yedek alma ve geri yükleme (sırlar hariç)

**Kabul:**
- Uygulama zorla kapatılınca sekmeler ve taslaklar geri geliyor.
- Yedek alıp boş veritabanına yükleyince aynı ağaç oluşuyor.
- Test sırrı veritabanında, geçmişte, logda ve yedekte düz metin olarak bulunmuyor.
- Konsol, yönlendirmeli bir isteğin her adımını giden header'ları ve süreleriyle gösteriyor;
  kimlik bilgileri maskeli görünüyor.

**Durum (2026-12-24):** Dört kabul kriteri de release derlemesinde, gerçek uygulamada
doğrulandı: süreç zorla sonlandırıldı, veri klasöründeki bütün dosyalar sır için tarandı,
yedek boş veritabanına yüklendi. SSL seçeneği sonradan eklendi; otomatik testlerle doğrulandı.
Gerçek uygulamada fareyle sürükleme ve Faz 3 bellek ölçümü henüz yapılmadı.

- Ana anahtar Windows Credential Manager'da (`Apilet`), Linux'ta Secret Service'tedir. Windows'ta grup ilkesi Credential Manager'ı kapatmışsa anahtar, kullanıcı hesabına bağlı şifrelemeyle (DPAPI) veritabanının yanındaki `master.key` dosyasında durur; yönetici yetkisi gerekmez.
  Sırlar AES-256-GCM ile şifrelenir. Kasaya erişilemezse sır içeren kayıt yazılmaz, hata gösterilir.
- Sır sayılan alanlar: auth değerleri, URL'deki kullanıcı bilgisi ve adı sır gibi görünen
  (`token`, `cookie`, `api-key`, `password`...) header, parametre ve form alanları.
- Bilinen sınır: JSON veya metin gövdeye elle yazılan parola tanınamaz; istekle birlikte
  düz metin kaydedilir.
- Bilinen sınır: adı sır gibi görünmeyen header ya da parametredeki değer de düz metindir.
- Geçmişe kimlik bilgisi yazılmaz. 1 MB'a kadar yanıt gövdeleri `bodies/` altında şifrelidir,
  büyükleri kaydedilmez. Varsayılan sınır workspace başına 500 kayıttır.
- Taslaklar 300 ms aralıkla kaydedilir; zorla kapatmada en çok bu kadarı kaybolur.

### Faz 4: Ortamlar ve değişkenler

- [x] Global ortamlar ve renkleri
- [x] Global ve workspace değişkenleri, gizli değişken
- [x] URL, header, gövde ve auth alanlarında `{{degisken}}`
- [x] Üzerine gelince değeri ve geldiği katmanı gösterme
- [x] Seçili ortamın workspace başına hatırlanması

**Kabul:**
- Aynı isimde workspace değeri globali eziyor.
- Çözülemeyen değişkende istek gitmiyor, eksikler listeleniyor.

**Durum (2026-12-24):** Kabul kriterleri otomatik testlerle doğrulandı. Gerçek uygulama
penceresinde henüz denenmedi.

- Değişken adı harf, rakam, nokta, tire ve alt çizgiden oluşur.
- Başvurular vekil adresi, ek CA yolu, form ve multipart alanlarında da çözülür. Kapalı
  satırlar gönderilmediği için oradaki eksik değişken isteği durdurmaz.
- Gizli değerler arayüze gönderilmez; ipucunda, konsolda, geçmişte ve hata metninde maskelenir.
  Adı `token` veya `password` gibi olan değişken, işaretlenmese de gizli kaydedilir.
- `Bearer {{token}}` gibi yalnızca başvuru içeren alan sır sayılmaz; geçmişte ve yedekte görünür.
- Geçmişe isteğin çözülmemiş hali yazılır; kayıt sonradan açılıp gönderilirse o anki değerler kullanılır.
- Yedek biçimi 2. sürüme geçti (ortamlar ve değişkenler); 1. sürüm yedekler de yüklenir.
  Gizli değişkenler değersiz gelir ve değerleri girilene kadar onları kullanan istek gönderilmez.

### Faz 5: İçe ve dışa aktarma

- [x] OpenAPI 3.x ve Swagger 2.0; dosyadan veya iç ağ adresinden
- [x] cURL yapıştırma ve cURL olarak kopyalama
- [x] Postman Collection v2.1
- [x] `Ctrl+K` ile arama
- [x] Tek koleksiyonu sırsız dosyaya aktarma ve geri alma (2026-12-25, istek üzerine eklendi)
- [x] İsteği C#, Java, Python ve Node.js koduna dönüştürme (2026-12-26, istek üzerine eklendi)
- [x] Belge sekmesi: OpenAPI/Swagger açıklamaları, alan türleri ve yanıt örnekleri (2026-12-26, istek üzerine eklendi)
- [x] Belgedeki türe uymayan değerde uyarı (2026-12-26, istek üzerine eklendi)

**Kabul:**
- Gerçek bir iç servisin `swagger.json` dosyasından çalışan koleksiyon oluşuyor.
- Desteklenmeyen Postman alanları (script gibi) sessizce atılmıyor, raporlanıyor.

**Durum (2026-12-24):** Kod tamam. İkinci kriter otomatik testlerle doğrulandı. Birinci
kriter yalnızca yerel bir test sunucusuyla denendi (adresten alma, içe aktarma, isteği
gönderme); gerçek bir iç servisin `swagger.json` dosyasıyla deneme bekliyor. Gerçek
uygulama penceresinde denenmedi, Faz 5 bellek ve açılış ölçümü yapılmadı.

- Yalnızca JSON okunur; YAML ve HTML için açık hata verilir. Yeni bağımlılık eklenmedi.
- Aktarılamayan her şey (script, desteklenmeyen kimlik doğrulama, dış `$ref`, açıklama)
  içe aktarma sonunda listelenir. Dış `$ref` adresleri kendiliğinden okunmaz.
- Koleksiyon dosyası (`apilet-collection`, sürüm 1) kullanılan değişkenlerin seçili ortamdaki
  değerlerini taşır. Sırlar ve bilgisayardaki dosya yolları yazılmaz, içe aktarırken bildirilir.
- Sunucu adresi `baseUrl` değişkenine yazılır. Var olan değişkenler değişmez; ad başka
  değerle kullanılıyorsa `baseUrl2` gibi yeni ad verilir.
- Örneği olmayan yol parametresi `{{id}}` olarak kalır; değeri girilmeden istek gitmez.
- Token ve parolalar boş gizli değişken olarak eklenir.
- cURL komutu URL kutusuna yapıştırılır (Bash ve cmd yazımı). Kopyalanan komut Bash
  içindir; sırlar, açıkça istenmedikçe maskelidir.
- Kod üretimi `client-core/src/codegen` içindedir; her dilde üç yöntem vardır. Değişkenler çözülür,
  sırlar açıkça istenmedikçe maskelidir. Yöntemin desteklemediği ayar (ör. Java'da ek CA dosyası)
  kodun başına yorum olarak yazılır.
- Üretilen kodlar 14 örnek istekle gerçekten çalıştırıldı (.NET 11, Java 23, Python 3.15,
  Node.js 26) ve yerel sunucuya ulaşan istekler karşılaştırıldı. Kerberos kodu denenmedi.
- Belge, isteğin `docs_json` sütununda durur (migration 0002). Koleksiyon dosyası ve yedekle
  taşınır. Salt okunurdur; biçimlendirme (Markdown) yorumlanmaz. Bir gövdede en çok 200 alan,
  yanıt başına en çok 64 KB örnek saklanır. Önceden aktarılmış isteklerde belge yoktur.
- Yazılı örneği olmayan yanıtta örnek şemadan üretilir ve böyle olduğu gösterilir.
- Tür uyarısı URL parametresi, header, form ve JSON gövdede çalışır; göndermeyi engellemez.
  Değişken başvurusu içeren ve boş değerler denetlenmez, yol parametreleri de denetlenmez.
- Belge ve etiketlerin genel açıklamaları ile Postman açıklamaları aktarılmaz, bildirilir.
- Belge sekmesi örnek veriyle tarayıcıda gözden geçirildi; gerçek uygulama penceresinde denenmedi.
- `Ctrl+K` açık workspace'te ad, yöntem, adres ve klasör yolunda arar.

### Arayüz dili

- [x] İngilizce arayüz ve üst çubukta dil seçici (2026-12-25, istek üzerine eklendi)

- İlk açılışta sistem dili Türkçeyse Türkçe, değilse İngilizce seçilir ve kaydedilir.
- Rust'ın ürettiği hata ve içe aktarma mesajları da seçili dildedir. Ekranda duran eski bir
  mesaj, dil değişince çevrilmez.
- Kullanıcının verdiği adlar ve dosya biçimleri dilden etkilenmez.
- Sözlükte karşılığı olmayan metin derleme hatası verir.
- İki dil, arayüzün örnek veriyle çalışan halinde tarayıcıda gözden geçirildi; gerçek uygulama
  penceresinde denenmedi.

### Pencere ölçüsü

- [x] Pencere kapatıldığı ölçüde ve ekranın ortasında açılır (2026-12-26, istek üzerine eklendi)

- Büyütülmüş kapatılan pencere büyütülmüş açılır; küçültülünce önceki ölçüsüne döner.
- Konum saklanmaz. Kayıtlı ölçü ekrana sığmıyorsa pencere ekrana göre küçültülür.
- Ölçü `settings` tablosunda `window` anahtarında durur; şema değişmedi.
- Saklama mantığı test edildi; gerçek uygulama penceresinde denenmedi.

### İlk açılış

- [x] Yanıt alanında genel akışı gösteren dört adımlı çizim (2026-12-26, istek üzerine eklendi)

- Yalnızca koleksiyonu ve geçmişi olmayan workspace'te görünür; ilk istek veya koleksiyonla kalkar.
- Çizim koddadır ve tema renklerini kullanır; dış dosya yüklenmez.
- Örnek veriyle tarayıcıda gözden geçirildi; gerçek uygulama penceresinde denenmedi.

### Yükleme görünümü

- [x] Yanıt beklenirken ve gövde yüklenirken skeleton (2026-12-26, istek üzerine eklendi)

- 0,25 saniyeden kısa beklemede görünmez; hareketi azalt ayarı açıksa sabit durur.
- Yerel veritabanından gelen listelerde kullanılmaz.

### Ayarlar ve yapay zekâ

- [x] Ayarlar penceresi ve isteğe bağlı, OpenAI uyumlu model sunucusu (2026-12-26, istek üzerine eklendi)

- Adres girilmedikçe yapay zekâ düğmeleri görünmez. Sunucuya yalnızca kullanıcı düğmeye basınca bağlanılır.
- "Neden oldu?" hata mesajını veya 4xx/5xx yanıtı açıklatır. "Örnek veri üret" belgeye göre parametre ve
  gövde önerir; öneri, kullanıcı uygulamadan isteğe yazılmaz ve istek kendiliğinden gönderilmez.
- Gidecek metin önce gösterilir. Sır değişkenleri, kimlik bilgileri ve adı sır çağrıştıran alanlar maskelenir;
  adı sıradan olan bir alandaki sır tanınamaz. Yanıt gövdesinin en fazla ilk 8.000 karakteri eklenir.
- Erişim anahtarı diğer sırlar gibi şifreli saklanır ve arayüze geri verilmez.
- Gerçek bir model sunucusuyla denenmedi; akış sahte bir OpenAI uyumlu sunucuyla test edildi.

### Veri klasörü

- [x] Ayarlar'dan bütün verilerin duracağı klasörü seçme (2026-12-26, istek üzerine eklendi)

- Veritabanı, `bodies/` ve varsa `master.key` birlikte taşınır; geçişten önce kopya denetlenir. Eski veritabanı
  silinmez, `apilet-old-<zaman>.db` adıyla eski klasörde kalır.
- Seçilen klasörde veritabanı varsa üzerine yazılmaz ve birleştirilmez; o veritabanı açılır.
- Seçim, varsayılan klasördeki `data-folder.txt` dosyasında durur. Seçilen klasöre ulaşılamazsa boş veritabanı
  oluşturulmaz, açık hata gösterilir. 0.9.0 ve öncesi bu dosyayı okumaz; varsayılan klasörü kullanır.
- Ağ klasörü kabul edilmez: SQLite'ın WAL kipi ağ üzerinde güvenilir değildir.

### Kurulum paketleri

- [x] Küçük normal paket ve ayrı çevrimdışı paket (2026-12-26, istek üzerine eklendi)

- Normal paket yaklaşık 6 MB'tır. WebView2 yoksa pakete gömülü Microsoft kurucusu onu indirir.
  Bu bağlantıyı uygulama değil, kullanıcının çalıştırdığı kurulum programı yapar.
- WebView2 kurulamazsa kurulum durur ve Microsoft'un indirme sayfasını açmayı önerir; sayfa
  yalnızca kullanıcı onaylarsa açılır (`src-tauri/windows/hooks.nsh`).
- Çevrimdışı paket `src-tauri/tauri.offline.conf.json` ile üretilir ve hiçbir şey indirmez.
- Yönlendirme mesajı deneme kurucusuyla sınandı; WebView2'siz bir bilgisayarda kurulum denenmedi.

### Sonrası

mTLS, cookie yönetimi, assertion'lar, WebSocket, gRPC, NTLM, script.

## 5. Hedefler ve ölçümler

Hedefler başlangıç tahminidir; Faz 1 ölçümünden sonra güncellenir.

| Ölçüm | Hedef | Faz 1 | Faz 3 | Faz 5 |
|---|---|---|---|---|
| Pencerenin açılması | < 1 sn | 0,65-0,86 sn | | |
| Boşta toplam bellek | < 200 MB | 66 MB özel / 302 MB toplam | | |
| Yalnızca Rust süreci | < 30 MB | 4 MB özel / 24 MB toplam | | |

Faz 1 ölçümü: release derlemesi, Windows 10 (19045), WebView2 159, 6 açılış,
açılıştan 20 sn sonra bellek. Süre, süreç başlangıcından pencerenin görünmesine kadardır;
bilgisayar yeniden başlatıldıktan sonraki ilk açılış ölçülmedi. "Özel", süreçlerin
paylaşılmayan belleğidir; "toplam" working set toplamıdır ve süreçler arasında paylaşılan
sayfaları birden çok sayar. Kurulum paketi 288 MB'tır; çoğu çevrimdışı WebView2'dir.

### Bilinen istisna: WebView2 bağlantısı

WebView2'nin ana süreci açılışta Microsoft'a ait adreslere 443 portundan bağlanıyor.
Bağlantı Chromium'un ağ katmanından geçmiyor; kaynağı büyük olasılıkla Microsoft oturum
bileşenidir (`oneauth.dll`). InPrivate profil, `msLazyLoadOneAuthInWebView` ve oturumla
ilgili özelliklerin kapatılması denendi, hiçbiri durdurmadı. "Yalnızca kullanıcının
başlattığı istekler" kuralının istisnası olarak 2026-12-24'te kabul edildi. Vekil araması ve arayüzün dış ad çözümlemesi kapatıldı.
Kesin engel için `msedgewebview2.exe` güvenlik duvarında kısıtlanabilir; bu, aynı
WebView2'yi kullanan diğer uygulamaları da etkiler.

## 6. Geliştirme ortamı

- Windows, Rust (MSVC), Visual Studio C++ Build Tools, Node.js LTS
- İlk derlemede crates.io, npm ve Tauri'nin NSIS/WebView2 indirmeleri için internet
  veya iç ayna gerekir. Çevrimdışı olan kurulan uygulamadır, derleme süreci değil.
