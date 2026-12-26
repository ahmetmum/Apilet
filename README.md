<p align="right"><b>Türkçe</b> | <a href="README.en.md">English</a></p>

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="Apilet logosu">
</p>

<h1 align="center">Apilet</h1>

<p align="center">
  Postman'e hafif, tamamen çevrimdışı çalışan masaüstü alternatif.<br>
  Hesap yok, oturum yok, senkronizasyon yok, telemetri yok.
</p>

![Apilet: koleksiyonlar, ortam seçici, istek ve yanıt](docs/ekran.jpg)

![Apilet: isteği C# koduna dönüştürme penceresi, token maskeli](docs/ekran-kod.jpg)

![Apilet: Swagger'dan gelen açıklama ve alan türlerini gösteren Belge sekmesi](docs/ekran-belge.jpg)

<sub>0.10.0 arayüzü, örnek veriyle. Sırasıyla ana ekran, isteği koda dönüştürme penceresi ve Belge sekmesi. Arayüz Türkçe ve İngilizcedir; dil, üst çubuktan seçilir.</sub>

## Neden Apilet?

- **Veriniz bilgisayarınızda kalır.** Uygulama yalnızca sizin başlattığınız istekleri yapar; güncelleme denetimi ve uzak kaynak yoktur. Tek istisna aşağıdaki [WebView2 notudur](#bilinen-sınırlar).
- **Kurumsal ağlara uygundur.** Windows oturumuyla Kerberos, Windows sertifika deposu, ek CA dosyası ve vekil sunucu desteği vardır.
- **Sırlar şifrelidir.** Token ve parolalar AES-256-GCM ile saklanır, ana anahtar işletim sisteminin kasasında durur.

## Özellikler

| Alan | Neler var |
|---|---|
| İstek | Parametre, header, JSON, metin, form ve multipart gövde |
| Kimlik doğrulama | Basic, Bearer, API key, Kerberos |
| Düzen | Workspace, koleksiyon, klasör, sekme, geçmiş, `Ctrl+K` ile arama |
| Değişkenler | `{{degisken}}`, renkli ortamlar, global ve workspace katmanları, gizli değişken |
| İçe aktarma | Apilet koleksiyonu, OpenAPI 3.x, Swagger 2.0 (JSON), Postman Collection v2.1, cURL |
| Belge | OpenAPI ve Swagger'dan gelen açıklamalar, alan türleri ve yanıt örnekleri; türe uymayan değerde uyarı |
| Dışa aktarma | Tek koleksiyon, bütün veriler için JSON yedek; sırlar yazılmaz |
| Kod üretme | cURL, C# (HttpClient, RestSharp, Flurl), Java (HttpClient, OkHttp, Apache HttpClient 5), Python (requests, httpx, aiohttp), Node.js (fetch, axios, got); sırlar istenmedikçe maskeli |
| Veri klasörü | Bütün verilerin duracağı klasör Ayarlar'dan seçilir |
| Yapay zekâ (isteğe bağlı) | Kendi OpenAI uyumlu sunucunuzla hata açıklama ve örnek istek verisi üretme; adres girilmedikçe kapalı |
| Dil | Türkçe ve İngilizce arayüz; ilk açılışta sistem dili kullanılır |
| İnceleme | Her adımın header'larını ve sürelerini gösteren, sırları maskeleyen konsol |

## İndirme

Apilet 0.10.0, Windows 64 bit:

| Paket | Boyut | Ne zaman |
|---|---|---|
| [Normal kurulum](https://github.com/ahmetmum/Apilet/releases/download/v0.10.0/Apilet_0.10.0_x64-setup.exe) | yaklaşık 6 MB | İnternet varsa. WebView2 yalnızca bilgisayarda yoksa Microsoft'tan indirilip kurulur |
| [Çevrimdışı kurulum](https://github.com/ahmetmum/Apilet/releases/download/v0.10.0/Apilet_0.10.0_x64-offline-setup.exe) | yaklaşık 290 MB | İnternet yoksa. WebView2 paketin içindedir |

Windows 11'de ve güncel Windows 10'ların çoğunda WebView2 hazır gelir; o zaman normal kurulum da hiçbir şey indirmez. WebView2 kurulamazsa kurulum durur ve isterseniz Microsoft'un indirme sayfasını açar.

Paket imzalı değildir; Windows SmartScreen uyarı gösterebilir. SHA-256 değeri ve sürüm notları [Releases](https://github.com/ahmetmum/Apilet/releases/tag/v0.10.0) sayfasındadır.

## Kaynaktan derleme

Gerekenler: Windows, [Rust](https://rustup.rs) (MSVC), Visual Studio C++ Build Tools, Node.js LTS.

```
npm ci
npx tauri dev
```

Kurulum paketi:

```
npx tauri build                                                  # normal, yaklaşık 6 MB
npx tauri build --config src-tauri/tauri.offline.conf.json       # çevrimdışı, yaklaşık 290 MB
```

Paket `target/release/bundle/nsis/` altında oluşur. İki komut da aynı dosya adını kullanır; ikisini de üretecekseniz ilkini taşıyın. Derleme sırasında internet gerekir; kurulan uygulama internetsiz çalışır.

## Kontroller

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
npm test
```

## Mimari

HTTP trafiğinin tamamı Rust'tan geçer; arayüz yalnızca Tauri komutlarını çağırır.

```
crates/
  client-core/      modeller, değişken çözümleme, içe aktarma
  client-http/      istek gönderme, yönlendirme, iptal
  client-auth/      Basic, Bearer, API key, Kerberos
  client-storage/   SQLite, sır şifreleme, yedek
src-tauri/          ince komut katmanı ve paketleme
src/                React arayüzü
```

Teknolojiler: Rust, Tauri 2, Reqwest, SQLite, React, TypeScript, Tailwind, CodeMirror 6. Tasarım kararları [ROADMAP.md](ROADMAP.md) içindedir.

## Bilinen sınırlar

- Şu an yalnızca Windows'ta deneniyor. Mimari çapraz platformdur, ancak Linux derlemesi henüz denenmedi.
- Kerberos'un gerçek bir etki alanı servisine karşı denemesi sürüyor.
- NTLM bilerek desteklenmez; sunucu isterse açık hata gösterilir.
- WebView2'nin kendisi açılışta Microsoft adreslerine bağlanabiliyor. Ayrıntısı [ROADMAP.md](ROADMAP.md#bilinen-istisna-webview2-bağlantısı) içindedir.

## Belgeler

- [Wiki](https://github.com/ahmetmum/Apilet/wiki): Türkçe ve İngilizce kullanım sayfaları
- [Teknik kılavuz](docs/kilavuz.html) ([English](docs/guide.html)): mimari, topoloji, kurulum ve kullanım. Dosyayı indirip tarayıcıda açın.
- [Yol haritası](ROADMAP.md): tasarım kararları, veritabanı şeması ve fazlar

## Lisans

[MIT](LICENSE)
