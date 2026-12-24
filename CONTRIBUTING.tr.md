[English](CONTRIBUTING.md) | Türkçe

# Sayfix'e katkıda bulunma

Bu rehber Sayfix'i derlemeyi, test etmeyi ve değiştirmeyi, ayrıca temel teknik seçimlerin nedenlerini anlatır.

## Kurulum

Kararlı Rust sürümü (edition 2024), bir C++ derleyicisi, CMake ve `curl` gerekir. Debian veya Ubuntu'da:

```bash
sudo apt-get install -y cmake g++ curl libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

Sürümü sabitlenmiş PDFium dosyalarını bir kez indir, sonra derleyip çalıştır:

```bash
./scripts/fetch-pdfium.sh
cargo run -p sayfix
```

- `fetch-pdfium.sh` SHA-256 özetlerini denetler ve dosyaları `vendor/pdfium/` klasörüne açar (git izlemez).
- İlk derleme Tesseract ve Leptonica'yı da indirip derler; bu biraz sürer. `tesseract-rs` bunları `~/.tesseract-rs` klasöründe saklar.
- OCR, CMake ve C++ derleyicisi olmadan hızlıca denemek için `--no-default-features` ekle:

```bash
cargo run -p sayfix --no-default-features
```

Ağ yalnızca derleme sırasında kullanılır. Uygulamanın kendisi hiçbir zaman bağlanmaz.

## Proje yapısı

| Yol | İçerik |
|---|---|
| `core/` | `sayfix-core`: arayüze bağlı olmayan tüm PDF işlemleri. Bütünleşik testler `core/tests/` altındadır. |
| `app/` | `sayfix`: egui/eframe masaüstü uygulaması. |
| `assets/fonts/` | Gömülü yazı tipleri ve lisansları. |
| `design/icons/` | `design/make_icons.py` ile üretilen SVG ikonlar. Uygulamanın içine derlenir. |
| `docs/FEATURES.md`, `docs/FEATURES.tr.md` | Seçenekleri, sınır durumları ve kabul ölçütleriyle özellik tablosu (İngilizce ve Türkçe). |
| `docs/buttons/` | README dosyalarındaki indirme butonları; `design/make_buttons.py` ile üretilir. |
| `licenses/upstream/` | Yayımlanan paketlerin içermediği lisans metinleri. |
| `scripts/` | PDFium indirme, sürüm derleme, lisans listesi. |
| `tests/fixtures/` | Testlerin kullandığı örnek belgeler; aynı klasördeki `make_fixtures.py` ile üretilir. |

## Mimari ve nedenleri

- **OpenGL (`glow`) ile egui/eframe.** Sistem WebView'i veya gömülü tarayıcı gerekmez; uygulama tek dosya olarak dağıtılabilir.
- **Okuma ve çizim için PDFium.** Paylaşımlı kitaplık sıkıştırılıp programın içine gömülür. İlk kullanımda önbellek klasörüne açılır ve her yüklemeden önce SHA-256 özeti denetlenir. Güvenilir bir hazır statik kitaplık yoktur.
- **PDF yapısını değiştirmek için lopdf.** Birleştirme, bölme, formlar, belge bilgileri ve AES-256 şifreleme bununla yapılır. lopdf bir dosyayı okuyamazsa Onar aracı PDFium'u dener.
- **OCR için Tesseract.** Statik bağlanır; Türkçe ve İngilizce modeller gömülüdür.
- **Kendi DOCX, XLSX ve PPTX okuyucularımız.** Ofis yazılımı gerekmez. Metin seçilebilir kalır, karmaşık yerleşimler sadeleşir.
- **Üretilen metin için gömülü Noto Sans.** Metin, alt kümelenmiş yazı tipi ve Unicode eşlemesiyle yazılır. Böylece Türkçe harfler doğru görünür, aranır ve kopyalanır.
- **XDG portalı ile `rfd`.** Dosya pencereleri Linux'ta GTK'ya bağlanmadan çalışır.

### İş parçacıkları

- Uzun işlemler `Task` (`app/src/task.rs`) ile çalışır; ilerleme ve iptal için `sayfix_core::Job` kullanılır. Döngülerin içinde düzenli olarak `job.check()?` çağır.
- `RenderService` (`app/src/render_service.rs`) açık PDFium belgelerini tek bir iş parçacığında tutar. Yalnızca istenen sayfaları çizer.

### İmzalar

`core/src/signature.rs` imzaları çevrimdışı denetler. İmzalı dosyadaki imzasız boşluk, imza nesnesinin `/Contents` değeriyle birebir aynı olmalıdır. Ayrıştırılmış belge bu değerin dosyadaki yerini bilmediği için `core/src/syntax.rs` onu ham dosyada bulur. `attack-*.pdf` dosyalarını kullanan testleri koru.

### Sansürleme

`core/src/redact.rs` işaretli her sayfayı resme dönüştürür; sayfa içeriğini, notları ve form alanlarını bu resimle değiştirir. Metnin üstüne siyah kutu çizmek metni dosyada bırakırdı. Bu modülü değiştirirsen, silinen metni çıktının bütün akışlarında arayan testleri koru.

## Güvenlik kuralları

Açılan her dosyayı güvenilmez kabul et. Değişiklikler şu kuralları korumalıdır:

- Uygulama ağa bağlanmaz ve telemetri göndermez.
- PDF içindeki JavaScript hiç çalışmaz, bağlantılar kendiliğinden açılmaz.
- Parolalar ayarlara, geçmişe veya günlüklere yazılmaz.
- Çıktı önce geçici bir dosyaya yazılır, sonra yeniden adlandırılır (`output::write_atomic`). Girdi dosyalarının üzerine hiç yazılmaz, var olan bir hedef için kullanıcının onayı gerekir.
- Ofis arşivleri yalnızca bellekte ve `core/src/office/package.rs` içindeki sınırlarla okunur: 128 MB arşiv, 4000 girdi, XML parçası başına 16 MB, diğer parçalar için 64 MB, toplam 512 MB açılmış boyut ve 1 MB'tan büyük parçalarda 200:1 sıkıştırma oranı.
- Testler dışında `unwrap`, `expect` ve `panic!` yasaktır. Bunun yerine `Error` döndür.

## Yeni araç ekleme

1. İşlemi `core/src/` içinde yaz ve `core/tests/` içinde test et. Yalnızca çağrının başarılı olduğunu değil, çıktı dosyasını da denetle.
2. `app/src/tools.rs` dosyasına bir `Tool` değeri ve `TOOLS` kaydı ekle: kimlik, kategori, İngilizce ve Türkçe ad, açıklama ve anahtar sözcükler. Oradaki testte sayıları güncelle.
3. İkonu `design/make_icons.py` dosyasına ekle, betiği çalıştır ve kimliği `app/src/theme.rs` içindeki `icons!` listesine yaz.
4. `app/src/toolpanel.rs` dosyasında düğme yazısını (`action_label`), seçenekleri (`options_ui`) ve işi (`start` veya `single_pdf_job`) ekle.
5. `README.md`, `README.tr.md`, `docs/FEATURES.md` ve `docs/FEATURES.tr.md` içindeki araç tablolarını güncelle.

## Arayüz kuralları

- Görünen her metni çift olarak yaz: `t("Open", "Aç")`. Türkçe metinlerde "sen" dilini kullan.
- Düğmeler yapılacak işi söyler: "Birleştir", "Filigran ekle". Hata iletileri sırada ne yapılacağını anlatır.
- Renkleri `app/src/theme.rs` içindeki `Palette` ve `cat()` üzerinden al. Kategori rengi üzerindeki yazı her zaman `INK` olur; beyaz yazı WCAG AA karşıtlığına ulaşmaz.
- Anlamı yalnızca renkle verme. Tıklanabilir alanlar en az 32 px yüksekliğindedir.
- İki temayı ve dar pencereyi denetle. Ana ekranın yerleşimi 1180 mantıksal pikselde değişir.
- egui `Frame`, içinde bulunduğu satırın yerleşimini devralır. İçeriğini `ui.vertical` ile sar, sağa hizalamak için `theme::split_row` kullan.

## Testler ve denetimler

Pull request açmadan önce bunları çalıştır. CI da aynı denetimleri yapar; bağımlılık denetimleri, bağımlılıklar değişince ve haftada bir çalışır:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo audit --deny unsound --deny yanked
```

`cargo deny` ve `cargo audit` Rust ile birlikte gelmez; `cargo install --locked cargo-deny cargo-audit` ile kurulur. GitHub'da ayrıca CodeQL kodu tarar; Dependabot haftalık güncellemeler ve güvenlik düzeltmeleri için pull request açar.

Yok sayılan iki uyarı güvenlik açığı değil, bakımı bırakılmış paketlerdir. Gerekçeleri `deny.toml` dosyasındadır.

### Arayüzü denetleme

Bu ortam değişkenleri bir ekranı açar ve elle işlem yapmadan ekran görüntüsü kaydeder. Tanımlanmadıkça hiçbir etkileri yoktur.

| Değişken | Etkisi |
|---|---|
| `SAYFIX_SCREEN` | Kimliği verilen aracı veya `settings`, `about`, `history`, `licenses`, `notices`, `viewer` ekranını açar. |
| `SAYFIX_SHOT` | Bu yola bir PNG kaydeder, sonra uygulamayı kapatır. |
| `SAYFIX_SHOT_FRAMES` | Ekran görüntüsünden önce beklenecek kare sayısı (varsayılan 60). |
| `SAYFIX_AUTORUN` | `run` dosya yüklenince aracı başlatır, `preview` önizlemesini gösterir. Yalnızca `SAYFIX_SHOT` ile birlikte çalışır. |
| `SAYFIX_EDIT_MODE`, `SAYFIX_APPLY_AT` | `redact`, PDF Düzenle'yi sansürleme kipinde açar; bir kare numarası, düzenleyicideki değişiklikleri o karede uygular. Yalnızca `SAYFIX_SHOT` ile birlikte çalışır. |
| `SAYFIX_OUT` | İlk çıktı dosyasını, dosya henüz yoksa bu yola yazar. Yalnızca `SAYFIX_SHOT` ile birlikte çalışır. |
| `SAYFIX_DRAG` | `x1,y1,x2,y2[,tık]` fareyi sürükler (veya ilk noktaya 2 ya da 3 kez tıklar), sonra kopyalar. Yalnızca `SAYFIX_SHOT` ile birlikte çalışır. |
| `SAYFIX_CONFIG_DIR`, `SAYFIX_CACHE_DIR` | Başka ayar ve önbellek klasörleri kullanır. |

Kendi ayarların ve dosya geçmişin görüntüye girmesin diye geçici klasör kullan:

```bash
SAYFIX_CONFIG_DIR=$(mktemp -d) SAYFIX_SCREEN=compress SAYFIX_SHOT=shot.png \
  cargo run -p sayfix -- tests/fixtures/report.pdf
```

## Sürüm derleme

```bash
./scripts/build-release.sh
./scripts/build-release.sh --windows
```

Sonuçlar lisans dosyalarıyla birlikte `dist/` klasörüne yazılır.

`v*` etiketi gönderildiğinde CI iki programı da derler ve sağlama toplamlarıyla birlikte taslak bir sürüm hazırlar. Taslağı yayımlamak elle yapılan bir adımdır.

- **Linux:** C++ çalışma zamanı statik bağlanır. Program, en az derlendiği bilgisayardaki glibc sürümünü ister; bu yüzden CI, Ubuntu 22.04 kapsayıcısında derler (glibc 2.35) ve program daha yeni bir sürüm isterse hata verir.
- **Linux'ta Windows için:** `g++-mingw-w64-x86-64` paketini kur ve `rustup target add x86_64-pc-windows-gnu` komutunu çalıştır. Betik POSIX iş parçacığı modelini seçer, Tesseract için gereken bayrakları ve bağlantıları ekler. Ek DLL gerekmez.
- **Windows'ta:** CI, MSVC ve statik C çalışma zamanı ile derler.

## Bağımlılıklar ve lisanslar

- Sayfix GPL-3.0-or-later lisanslıdır; bu yüzden her bağımlılık bu lisansla uyumlu olmalıdır. İzin verici lisanslar (MIT, Apache-2.0, BSD ve benzerleri), MPL-2.0 ve "or later" biçimindeki GPL ve LGPL sürümleri kullanılabilir.
- `GPL-2.0-only` uyumlu değildir. AGPL bağımlılıklar proje tercihi olarak kullanılmaz.
- Bunu `cargo deny check`, `deny.toml` içindeki listeyle denetler.
- Bağımlılıkları değiştirdikten sonra `python3 -I scripts/third-party.py` komutunu çalıştır. Betik `THIRD_PARTY_LICENSES.md` ve `THIRD_PARTY_NOTICES.txt` dosyalarını yeniler, tam lisans metni olmayan bir bileşen bulursa durur. Bu durumda metni `licenses/upstream/` klasörüne ekle.
- Bu iki dosyayı elle düzenleme.

## Pull request gönderme

- Her pull request tek bir konuya odaklansın; kullanıcı için neyin değiştiğini anlat.
- Bir pull request, ancak "Build and test" iş akışındaki `linux` ve `windows` işleri başarıyla bitince `main` dalına birleştirilebilir.
- Değişen davranış için test ekle veya var olanı güncelle.
- Kullanıcının fark edeceği değişiklikleri `CHANGELOG.md` içinde "Unreleased", `CHANGELOG.tr.md` içinde "Yayımlanmadı" başlığının altına yaz.
- Güvenlik açıklarını herkese açık issue veya pull request ile bildirme; [SECURITY.tr.md](SECURITY.tr.md) dosyasını izle.
- Bir belgenin iki dildeki sürümünü birlikte güncelle.
- Kişisel belgeleri test dosyası olarak ekleme. Yenilerini `tests/fixtures/make_fixtures.py` dosyasına ekle; böylece her örnek dosya yeniden üretilebilir. Betik Python 3 ve OpenSSL 3.4 veya yenisini ister.
- Katkılar, projenin geri kalanı gibi GPL-3.0-or-later ile lisanslanır.
