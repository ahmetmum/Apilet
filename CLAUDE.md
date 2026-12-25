# Apilet

Postman'e hafif, tamamen çevrimdışı çalışan kişisel bir masaüstü alternatif.
Hesap, oturum, senkronizasyon ve telemetri yok. Önce Windows; mimari çapraz platform.

Ayrıntılı tasarım, şema ve fazlar: `ROADMAP.md`. İşe başlamadan ilgili fazı oku.

## Teknolojiler

- Rust, Tauri 2, Tokio, Reqwest, rusqlite (bundled SQLite)
- React, TypeScript (strict), Vite, Tailwind, Radix, Zustand, CodeMirror 6
- Rust'tan TypeScript'e tip üretimi: ts-rs

## Mimari kurallar

- Bütün HTTP trafiği Rust'tan geçer. React'te `fetch`, `XMLHttpRequest` veya `WebSocket` kullanılmaz.
- `crates/` altındaki hiçbir crate Tauri'ye bağımlı olamaz.
- `src-tauri` yalnızca ince komut katmanıdır; iş mantığı içermez.
- React'te Tauri `invoke` yalnızca `src/shared/ipc` içinden çağrılır.
- IPC tipleri elle yazılmaz, Rust'tan üretilir.
- `client-http`, Reqwest'i `HttpEngine` trait'inin arkasında tutar.
- Kerberos kodu `client-auth` içinde, `NegotiateProvider` trait'inin arkasındadır.

## Değişmez davranışlar

- Uygulama yalnızca kullanıcının başlattığı istekleri yapar. CDN, uzak font, güncelleme kontrolü yok.
- Değişken çakışmasında lokal olan (workspace) her zaman globali ezer.
- Çözülemeyen değişken varsa istek gönderilmez.
- Sırlar düz metin olarak veritabanına, loglara, geçmişe veya dışa aktarılan dosyaya yazılmaz.
- Kimlik bilgisi farklı bir origin'e yönlendirmede taşınmaz.
- NTLM desteklenmez; sessizce NTLM'e düşülmez, açık hata gösterilir.
- Büyük yanıt gövdesi IPC'den bütün olarak geçirilmez.

## Çalışma biçimi

- Tek seferde yalnızca istenen fazda çalış; sonraki fazın özelliklerini ekleme.
- Yeni bir bağımlılık eklemeden önce gerekçesini söyle.
- Çekirdek mantık için test yaz. Faz, kabul kriterleri sağlanmadan bitmiş sayılmaz.
- Yayınlanmış bir migration değiştirilmez, yenisi eklenir.
- Faz bitince `ROADMAP.md` içindeki kutuları işaretle ve ölçüm sonuçlarını yaz.

## Kontroller

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
npm test
```
