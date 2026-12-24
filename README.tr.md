[English](README.md) | Türkçe

# Sayfix

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-GPL--3.0--or--later-blue" alt="Lisans: GPL-3.0-or-later" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/actions/workflows/build.yml"><img src="https://github.com/dinler03/sayfix/actions/workflows/build.yml/badge.svg" alt="Derleme ve test" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/releases/latest/download/sayfix-windows-x64.exe"><img src="docs/buttons/download-windows-tr.svg" alt="Windows için indir" height="40" align="middle"></a>
  <a href="https://github.com/dinler03/sayfix/releases/latest/download/sayfix-linux-x64"><img src="docs/buttons/download-linux-tr.svg" alt="Linux için indir" height="40" align="middle"></a>
</p>

**Bilgisayarında gizli kalan PDF araçları.** Sayfix, Windows ve Linux için bir masaüstü PDF uygulamasıdır. Tek dosyadır, tamamen çevrimdışı çalışır, Türkçe ve İngilizce arayüzü vardır.

![Beş kategoride 39 aracı gösteren Sayfix ana ekranı](docs/screenshots/tr/home-light.png)

## Ekran görüntüleri

| | |
|---|---|
| ![Ana ekran, koyu tema](docs/screenshots/tr/home-dark.png)<br>Ana ekran, koyu tema | ![PDF görüntüleyici](docs/screenshots/tr/viewer.png)<br>PDF görüntüleyici |
| ![PDF Birleştir](docs/screenshots/tr/merge.png)<br>PDF Birleştir | ![PDF Sıkıştır sonucu](docs/screenshots/tr/compress.png)<br>PDF Sıkıştır sonucu |
| ![Excel'den PDF](docs/screenshots/tr/excel-to-pdf.png)<br>Excel'den PDF | ![Excel dosyasından oluşan PDF](docs/screenshots/tr/excel-result.png)<br>Excel dosyasından oluşan PDF |
| ![PDF Düzenle](docs/screenshots/tr/edit.png)<br>PDF Düzenle | ![Doldurulabilir Form](docs/screenshots/tr/make-fillable.png)<br>Alanları algılanmış doldurulabilir form |
| ![Fatura](docs/screenshots/tr/invoice.png)<br>Fatura | ![Ayarlar](docs/screenshots/tr/settings.png)<br>Ayarlar |

## Gizlilik

- Hiçbir dosya veya veri bilgisayarından çıkmaz. Uygulama internete bağlanmaz ve telemetri göndermez.
- PDF içindeki JavaScript hiç çalışmaz (PDFium, V8 olmadan derlenmiştir). Bağlantılar kendiliğinden açılmaz.
- Parolalar diske veya günlüklere yazılmaz.
- Çıktı geçmişi yalnızca dosyanın konumunu, boyutunu, aracı ve zamanı tutar. En fazla 50 kayıt saklanır; Ayarlar'dan kapatabilir veya silebilirsin.
- Açtığın veya bir araca eklediğin son 12 PDF'nin konumu "Son dosyalar" listesi için saklanır. Ayarlar > Son dosyalar ve araçlar bölümünden silebilirsin.
- Ayarlar, çıktı geçmişi, son dosyalar ve araçlar, son kullanılan klasör ve güvenilen sertifikaların `~/.config/sayfix` veya `%APPDATA%\Sayfix` klasöründedir.

## Araçlar (39)

| Kategori | Araçlar |
|---|---|
| Düzenleme (14) | PDF Görüntüle, PDF Birleştir, PDF Böl, PDF Düzenle, Doldurulabilir Form, PDF İmzala, Filigran, Sayfa Sil, Sayfa Numarası, Sayfa Sırala, Sayfa Döndür, Sayfa Ayıkla, Kırp, Üst/Alt Bilgi |
| Dönüştürme (9) | PDF Oluştur, Görselden PDF, PDF'den Görsel, PDF'den Word, Word'den PDF, Excel'den PDF, PowerPoint'ten PDF, Metin Çıkar / OCR, Görsel Çıkar |
| İyileştirme (6) | PDF Sıkıştır, PDF Düzleştir, PDF Onar, PDF Karşılaştır, Boş Sayfa Sil, Toplu İşlem |
| Güvenlik (7) | İmza Doğrula, Parola Koy, Parola Kaldır, Belge Bilgisi, Gizli Bilgileri Sil, Yorumları Sil, Temizle |
| Oluşturma (3) | Fatura, Makbuz, Teklif |

- Metin Çıkar, metin katmanını okur veya OCR kullanır (Türkçe ve İngilizce). "Okunacak sayfa" değerini artırmazsan OCR ilk 10 sayfayı okur.
- Parola Koy, AES-256 ile şifreler.
- Toplu İşlem, 13 işlemden birini çok sayıda dosyada çalıştırır ve sonuçları ZIP dosyası olarak kaydeder.
- PDF Düzenle sansürleme de yapar: işaretlenen içerik yalnızca örtülmez, dosyadan silinir.

Kabul ölçütleriyle birlikte tüm özellik listesi [docs/FEATURES.tr.md](docs/FEATURES.tr.md) dosyasındadır. Mimari ve geliştirme kuralları [CONTRIBUTING.tr.md](CONTRIBUTING.tr.md), sürümlerdeki değişiklikler [CHANGELOG.tr.md](CHANGELOG.tr.md) dosyasındadır. Güvenlik açığı bildirmek için [SECURITY.tr.md](SECURITY.tr.md) dosyasına bak.

## Bilinen sınırlar

- **Word → PDF:** Metin, satır sonu, sekme, tablo (hücre metni ve çizgileri), sayfa sonu, kalın yazı, yazı boyutu, renk ve hizalama korunur. Özgün yazı tipleri (yerine Noto Sans kullanılır), italik, görseller, metin kutuları, üst/alt bilgiler ve dipnotlar korunmaz. Numaralı listelerde numara yerine madde işareti görünür.
- **Excel → PDF:**
  - Korunanlar: sayı ve tarih biçimleriyle hücre değerleri, sütun genişlikleri ve satır yükseklikleri (metin sığmıyorsa büyütülür), birleşik hücreler, dolgular, kenarlıklar, kalın yazı, yazı boyutu, renk, hizalama, yazdırma alanı ve sayfa sonları.
  - Korunmayanlar: özgün yazı tipleri (yerine Noto Sans kullanılır), italik, grafikler, resimler, koşullu biçimlendirme, tablo stilleri, yorumlar, üst/alt bilgiler ve her sayfada yinelenen başlık satırları.
  - Tek hücredeki çok uzun metin, Excel'in en büyük satır yüksekliğinde kesilir.
  - Makrolu kitaplar (.xlsm) da açılır, ama makrolar hiç çalışmaz.
  - Formüller hesaplanmaz, son kaydedilen sonuç gösterilir. Eski .xls dosyaları ve açılış parolası olan kitaplar okunamaz.
  - Ondalık ayırıcı ve ay adları arayüz dilini izler.
- **PowerPoint → PDF:** Sayfalar slaydın kendi en-boy oranını kullanır. Metin, şekil, resim (PNG/JPEG/GIF/BMP/TIFF/WebP), tablo (metin ve çizgiler), düz arka plan ve şablon süsleri çizilir. Elips ve çizgi dışındaki şekiller dikdörtgen olur. Tema yazı tipleri, yalnızca şeklin tema stilinden gelen dolgu ve çizgiler, italik, tablo hücresi dolguları, geçişli dolgular, döndürme, grafikler, SmartArt, EMF/WMF resimler, notlar ve animasyonlar aktarılmaz.
- **PDF → Word:** Yalnızca metin aktarılır (her satır bir paragraf, sayfa sonları korunur). Yerleşim ve görseller aktarılmaz.
- **Mevcut metni düzenleme:** Seçilen satır arka plan rengindeki bir kutuyla örtülür ve yeni metin üstüne yazılır. Eski metin dosyada gizli kalır, bu yüzden metin araması onu hâlâ bulabilir. Metni kalıcı olarak silmek için Sansürle'yi kullan.
- **Sansürleme:** İşaretli sayfalar resme dönüşür; bu yüzden dosya büyür ve yakınlaştırınca o sayfalar daha az net görünür. Sayfanın geri kalanı OCR ile aranabilir kalır, ama OCR hata yapabilir. Yer imleri ve belge özellikleri değişmez.
- **Parola korumalı PDF'ler:** Parolayı girince üzerlerinde çalışabilirsin, ama değiştirilen dosya parolasız kaydedilir. Yeniden parola koymak için Parola Koy'u kullan.
- **Kırpma:** Kesilen kenarlar yalnızca gizlenir. İçerikleri dosyada kalır ve başka bir program onları yeniden gösterebilir. İçeriği kalıcı olarak silmek için Sansürle'yi kullan.
- **Görüntüleyicide metin seçme:** Taranmış sayfalarda metin katmanı olmadığı için seçim yapılamaz. Görüntüleyici, PDF'deki "kopyalamaya izin verme" ayarını uygulamaz.
- **PDF İmzala:** Çizdiğin, yazdığın veya görselden seçtiğin görünür bir imza ekler. Bu, sertifika tabanlı bir dijital imza değildir.
- **İmza doğrulama:**
  - Güven zinciri, Ayarlar'da eklediğin kök sertifikalara göre değerlendirilir.
  - Uygulama çevrimdışı olduğu için iptal durumu (CRL/OCSP) kontrol edilmez.
  - Zaman damgaları doğrulanmaz.
  - RSA (PKCS#1 v1.5) ve ECDSA P-256/P-384 imzaları desteklenir. RSA-PSS gibi başka bir algoritma kullanan imza, bozulmamış olsa bile geçersiz görünür.
- **Alan algılama:** Öneriler çizgilerden, kutulardan ve "Etiket:" metinlerinden üretilir. Her öneriyi gözden geçir.
- **PDF Karşılaştır:** Yalnızca sayfaların metni karşılaştırılır. Görsellerdeki veya yerleşimdeki değişiklikler bildirilmez.
- **Dosya boyutu:** 1 GB'tan büyük dosyalar açılamaz. Office dosyalarında sınır 128 MB'tır.

## İndirme

Bu bağlantılar her zaman son sürümü indirir. Her platform için tek bir dosya vardır:

- [`sayfix-linux-x64`](https://github.com/dinler03/sayfix/releases/latest/download/sayfix-linux-x64): glibc 2.35 veya yenisini ister (örneğin Ubuntu 22.04). Bağlandığı diğer tek kitaplık, her masaüstü Linux'ta bulunan libgcc_s'dir. Ayrıca OpenGL destekli bir masaüstü ve dosya pencereleri için bir XDG masaüstü portalı (veya zenity) gerekir. X11 ve Wayland desteklenir. Çalıştırılabilir yapıp aç: `chmod +x sayfix-linux-x64 && ./sayfix-linux-x64`.
- [`sayfix-windows-x64.exe`](https://github.com/dinler03/sayfix/releases/latest/download/sayfix-windows-x64.exe): Kurulum gerekmez. Dosya dijital imzalı olmadığı için Windows uyarı gösterebilir.
- [`SHA256SUMS.txt`](https://github.com/dinler03/sayfix/releases/latest/download/SHA256SUMS.txt): İki dosyanın doğrulama özetleri.

Her sürümdeki değişiklikler [CHANGELOG.tr.md](CHANGELOG.tr.md) dosyasındadır.

PDFium kitaplığı ve OCR modelleri dosyanın içine gömülüdür. İlk gerektiklerinde kullanıcının önbellek klasörüne (`~/.cache/sayfix` veya `%LOCALAPPDATA%\Sayfix`) açılırlar. PDFium'un SHA-256 özeti her yüklemeden önce denetlenir.

Komut satırından PDF açmak için: `./sayfix-linux-x64 dosya.pdf` veya `.\sayfix-windows-x64.exe dosya.pdf`. Linux'ta `--version` sürümü, `--help` kısa bir yardım metnini yazdırır.

## Klavye kısayolları

| Kısayol | İşlev |
|---|---|
| Ctrl+O | Dosya aç veya ekle |
| Ctrl+K veya Ctrl+F | Araç ara |
| Ctrl+, | Ayarlar |
| Esc | Araçlara dön |
| Ctrl+Enter | Aracı çalıştır (PDF Düzenle, Doldurulabilir Form ve PDF İmzala dışında) |
| Ctrl+S | Sonuç tek dosyaysa kaydet |
| Ctrl+P | Yazdır (görüntüleyici) |
| Ctrl + / Ctrl − veya Ctrl + fare tekerleği | Yakınlaştır ve uzaklaştır (görüntüleyici) |
| PgUp / PgDn, ← / →, Home / End | Sayfalar arasında gezin (görüntüleyici) |
| Ctrl+A / Ctrl+C | Tüm metni seç / seçimi kopyala (görüntüleyici) |
| Ctrl+Z / Ctrl+Y | Geri al / yinele (düzenleyiciler) |
| Del veya Backspace | Seçili öğeyi sil (düzenleyiciler) |
| Ok tuşları | Seçili öğeyi taşı (düzenleyiciler); Shift ile 10 pt |

Yazdırma:

- **Linux:** Dosyayı CUPS `lp` komutuyla varsayılan yazıcıya gönderir.
- **Windows:** Sistemin yazdırma penceresini (GDI) kullanır.

## Kaynaktan derleme

Kararlı Rust (edition 2024), bir C/C++ derleyicisi, **CMake** (Tesseract için) ve internet bağlantısı gerekir. Bağlantı yalnızca **derleme sırasında** PDFium dosyalarını, Tesseract kaynaklarını ve OCR modellerini indirmek için kullanılır. Debian ve Ubuntu için sistem paketleri [CONTRIBUTING.tr.md](CONTRIBUTING.tr.md#kurulum) dosyasındadır.

```bash
./scripts/fetch-pdfium.sh              # sürümü sabit PDFium dosyaları, SHA-256 denetimli
cargo test --workspace                 # tüm testler
cargo run -p sayfix                    # geliştirme sürümü
./scripts/build-release.sh             # dist/sayfix-linux-x64 (statik C++ çalışma zamanı)
./scripts/build-release.sh --windows   # dist/sayfix-windows-x64.exe, MinGW ile çapraz derleme
```

- **Linux'ta Windows için:** Önce `sudo apt install g++-mingw-w64-x86-64` ile MinGW'yi, `rustup target add x86_64-pc-windows-gnu` ile Rust hedefini kur.
- **OCR'sız hızlı derleme:** `cargo build -p sayfix --no-default-features`
- **Windows'ta (MSVC), Git Bash içinde:** Önce `./scripts/fetch-pdfium.sh`, sonra `RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p sayfix` komutunu çalıştır. [CI iş akışı](.github/workflows/build.yml) aynı ayarları kullanır.
- **Denetimler:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check`, `cargo audit --deny unsound --deny yanked`

## Mimari

- `core/` (`sayfix-core`): Arayüzden bağımsız PDF işlemleri.
  - PDF yapısı: lopdf
  - Çizim ve metin: PDFium (pdfium-render)
  - OCR: Tesseract (tesseract-rs)
  - Ofis dosyaları: kendi ayrıştırıcıları
  - Yazı tipi gömme: Noto Sans
- `app/` (`sayfix`): egui/eframe arayüzü.
  - Uzun işlemler ilerleme ve iptal desteğiyle arka plan iş parçacığında çalışır.
  - Çıktı önce geçici bir dosyaya yazılır, sonra yerine taşınır.
  - Girdi dosyalarının üzerine hiç yazılmaz.

## Lisans

Copyright (C) 2026 dinler03

Sayfix özgür yazılımdır ve **GPL-3.0-or-later** (GNU Genel Kamu Lisansı, sürüm 3 veya sonrası) ile lisanslanmıştır. Tam metin [LICENSE](LICENSE) dosyasındadır.

Bu program yararlı olması umuduyla, ancak HİÇBİR GARANTİ VERİLMEDEN dağıtılır; SATILABİLİRLİK veya BELİRLİ BİR AMACA UYGUNLUK için örtük garanti bile yoktur. Ayrıntılar için lisans metnine bak.

- Üçüncü taraf bileşenlerin listesi: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)
- Tam lisans metinleri ve telif bildirimleri: [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)
- Uygulamanın içinde: Ayarlar > Hakkında > Lisansları göster veya üst çubuktaki Hakkında düğmesi
