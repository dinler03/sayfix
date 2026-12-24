[English](CHANGELOG.md) | Türkçe

# Değişiklik günlüğü

Sayfix'in her sürümündeki önemli değişiklikler. Biçim [Keep a Changelog](https://keepachangelog.com/tr-TR/1.1.0/) düzenini, sürüm numaraları [Anlamsal Sürümleme](https://semver.org/lang/tr/) kurallarını izler.

## [Yayımlanmadı]

## [0.1.3] - 2026-12-24

### Değişti

- Bütün bağımlılıklar uyumlu son sürümlerine güncellendi; arayüz (egui 0.38.1) ve PDF motoru (PDFium 8230) dahil.
- Sürüm dosyaları artık yayımlanmadan önce denetlenir: Linux dosyası Ubuntu 22.04 LTS üzerinde derlenir ve en çok glibc 2.35 ister, Windows dosyası Visual C++ çalışma dosyalarına gerek duymaz.

## [0.1.2] - 2026-12-17

### Eklendi

- Üst çubukta Hakkında düğmesi: sürüm, lisans ve proje sayfasının adresi ile onu tarayıcıda açan düğme. Aynı bilgiler Ayarlar'da da görünür. Sayfix'in kendisi yine hiçbir bağlantı kurmaz.

## [0.1.1] - 2026-12-17

### Eklendi

- Excel'den PDF: `.xlsx` çalışma kitaplarını sayı biçimleri, renkleri, kenarlıkları ve birleşik hücreleriyle çevirir.

## [0.1.0] - 2026-12-17

İlk sürüm.

### Eklendi

- Beş grupta 38 PDF aracı: Düzenleme (14), Dönüştürme (8), İyileştirme (6), Güvenlik (7) ve Oluşturma (3). Tam liste [docs/FEATURES.tr.md](docs/FEATURES.tr.md) dosyasındadır.
- Küçük resimler, yakınlaştırma, metin seçme ve yazdırma özellikli PDF görüntüleyici.
- İşaretlenen içeriği dosyadan silen sansürleme.
- Modelleri gömülü, Türkçe ve İngilizce OCR.
- Eklediğin kök sertifikalara göre çevrimdışı imza doğrulama.
- Türkçe ve İngilizce arayüz, açık ve koyu tema.
- Linux ve Windows (x64) için tek dosyalık programlar.

### Bilinen sınırlar

- Windows sürümü henüz çalıştırılarak denenmedi.
- Diğer sınırlar [README](README.tr.md#bilinen-sınırlar) dosyasındadır.

[Yayımlanmadı]: https://github.com/dinler03/sayfix/compare/v0.1.3...HEAD
[0.1.3]: https://github.com/dinler03/sayfix/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/dinler03/sayfix/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/dinler03/sayfix/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/dinler03/sayfix/releases/tag/v0.1.0
