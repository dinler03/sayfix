[English](FEATURES.md) | Türkçe

# Özellik tablosu

Her aracın girdisi, seçenekleri, sınır durumları ve kabul ölçütleri. Modül adları `core/src/` altındadır. "KÖ" kabul ölçütü demektir; testler `core/tests/` altındadır.

## Düzenleme (14)

| # | Araç | Girdi → Çıktı | Seçenekler | Sınır durumları | Modül | Kabul ölçütü |
|---|---|---|---|---|---|---|
| 1 | Görüntüleme | PDF → ekran | yakınlaştırma, sayfa atlama, küçük resimler, fareyle metin seçip kopyalama (sürükle, çift/üç tık, Shift+tık, Ctrl+A, Ctrl+C, sağ tık menüsü) | şifreli (parola sor), bozuk, 0 sayfa | `render`, app `viewer` | KÖ: 500 sayfalık PDF açılır; yalnızca görünür sayfalar çizilir; şifreli PDF doğru parolayla açılır, yanlışta hata |
| 2 | Birleştirme | N PDF → 1 PDF | sıralama | şifreli girdi (parola sorulur, birleşen dosya parolasızdır), form alanı adı çakışması | `pages::merge` | KÖ: 3+2 sayfa → 5 sayfa, sayfa metinleri sırayla korunur |
| 3 | Bölme | PDF → PDF veya ZIP | her N sayfada bir; seçilen sayfalarda yeni dosya; azami MB; sayfa seçimi | tek parça → tek PDF; sınırı tek başına aşan sayfa hata | `pages::split_*` | KÖ: 5 sayfa / 2 → 3 parça (2,2,1), adlar `<sıra>-pages-<sayfalar>.pdf`; MB modunda her parça ≤ sınır |
| 4 | PDF Düzenleme | PDF → PDF | metin, görsel, dikdörtgen, elips, çizgi, ok; taşı/boyutlandır/sil; geri al/yinele; form doldurma; mevcut metni yeniden yazma; sansürleme (metni seçerek, kelimeye çift tıklayarak veya kutu çizerek; altındaki içerik dosyadan silinir) | döndürülmüş sayfa, izin kısıtlı PDF | `edit`, `redact` | KÖ: eklenen Türkçe metin çıkarılan metinde aynen bulunur; şekiller içerik akışında; form değerleri kaydedilir; yeniden yazılan satırın yeni metni çıkarılabilir; sansürlenen metin çıktının hiçbir akışında bulunmaz, sansürsüz sayfalar değişmez |
| 5 | Doldurulabilir Form | PDF → AcroForm PDF | metin, çok satırlı, onay kutusu, seçenek düğmesi, açılır liste; algılama önerileri | mevcut alanla çakışma | `forms` | KÖ: çıktı `/AcroForm` içerir, 5 tür alan doğru `/FT` ve bayraklarla; algılayıcı çizgi ve kutu içeren test sayfasında ≥1 metin, ≥1 onay kutusu önerir |
| 6 | İmzalama | PDF + çizilmiş/yazılmış/görsel imza → PDF | sayfa, konum, boyut | döndürülmüş sayfa | `edit::apply` | KÖ: hedef sayfada yeni görsel XObject, konum doğru |
| 7 | Filigran | PDF → PDF | metin, boyut, opaklık (0.05–1), açı, renk, konum | 0 sayfa hata | `stamp::watermark` | KÖ: her sayfada filigran metni (Türkçe dahil) çıkarılabilir, ExtGState opaklığı ayarlı |
| 8 | Sayfa Silme | PDF → PDF | sayfa seçimi | hepsini silme reddi | `pages::delete` | KÖ: 5'ten 2,4 silinir → 3 sayfa (1,3,5) |
| 9 | Sayfa Numarası | PDF → PDF | biçim `{n}`/`{total}`, boyut, konum, başlangıç/bitiş | aralık dışı | `stamp::page_numbers` | KÖ: sayfa k'de "k / N" metni çıkarılır, aralık dışında yok |
| 10 | Sayfa Sıralama | PDF → PDF | yeni sıra (sürükle) | geçersiz permütasyon | `pages::reorder` | KÖ: [3,1,2] sırası metinlerle doğrulanır |
| 11 | Döndürme | PDF → PDF | sayfa başına 90/180/270 | mevcut /Rotate'e eklenir | `pages::rotate` | KÖ: /Rotate değerleri beklenen, (eski+yeni) mod 360 |
| 12 | Sayfa Ayıklama | PDF → PDF | sayfa seçimi | boş seçim reddi | `pages::extract` | KÖ: 2,4 → 2 sayfa doğru metin |
| 13 | Kırpma | PDF → PDF | kenar başına %0–45 | döndürülmüş sayfa kenar eşlemesi | `pages::crop` | KÖ: %10 kırpma → CropBox genişlik/yükseklik %80 |
| 14 | Üst/Alt Bilgi | PDF → PDF | üst, alt metin, `{n}`/`{total}`, boyut 8–48, sayfa no | boş alt + sayfa no → "Sayfa {n} / {total}" | `stamp::header_footer` | KÖ: her sayfada üst ve alt metin çıkarılır |

## Dönüştürme (9)

| # | Araç | Girdi → Çıktı | Seçenekler | Sınır durumları | Modül | Kabul ölçütü |
|---|---|---|---|---|---|---|
| 15 | PDF Oluşturma | görseller → PDF | sayfa boyutu (A4/Letter/görsel), yön, kenar boşluğu, sıra, iyileştirme (belge/gri tonlama/orijinal renkler) | EXIF yönü | `convert::images_to_pdf` (sayfa düzeni seçenekleriyle) | KÖ: 2 görsel → 2 sayfa A4, görsel oranı korunur |
| 16 | Görselden PDF | JPG/PNG/WebP/BMP/GIF/TIFF → PDF | sayfa boyutu, yön, kenar | bozuk görsel hata, EXIF | `convert::images_to_pdf` | KÖ: JPEG doğrudan DCT olarak gömülür; PNG saydamlığı SMask |
| 17 | PDF'den Görsel | PDF → PNG/JPG (ZIP) | biçim, DPI (36–600), kalite (JPG), sayfa seçimi | çok sayfa → ZIP | `render::export_images` | KÖ: 3 sayfa → 3 görsel, boyut = sayfa×DPI/72 |
| 18 | PDF'den Word | PDF → DOCX | — | metin yok → hata | `office::pdf_to_docx::convert` | KÖ: DOCX açılır (zip+XML geçerli), metin satırları ve sayfa sonları var |
| 19 | Word'den PDF | DOCX → PDF | — | .doc reddi, 128 MB, 4000 girdi, XML 16 MB, metin yok | `office::docx::to_pdf` | KÖ: metin, satır sonu, sekme, tablo hücre metni, sayfa sonu korunur; Türkçe metin çıkarılabilir |
| 20 | Excel'den PDF | XLSX, XLSM → PDF | — | .xls ve şifreli dosya reddi, 200 görünür çalışma sayfası, 500.000 hücre, 64 MB hücre metni, 1000 sayfa, XML 16 MB, gizli sayfa, satır ve sütunlar, geniş sayfalar, kayıtlı sonucu olmayan formüller | `office::xlsx::to_pdf` | KÖ: görünen her sayfa yeni sayfada başlar; tarih, para ve yüzde hücredeki gibi görünür; uzun sayfanın her satırı tam bir sayfada yer alır; dar sütun ve satırlar metne göre büyür; sayılar hiç kesilmez; Türkçe metin çıkarılabilir |
| 21 | PowerPoint'ten PDF | PPTX → PDF | — | 128 MB, 250 slayt | `office::pptx::to_pdf` | KÖ: sayfa boyutu = slayt oranı (16:9 → 960×540 pt); slayt metni çıkarılabilir |
| 22 | Metin Çıkarma / OCR | PDF → TXT | metin katmanı / OCR; OCR sayfa sınırı | metin yok uyarısı | `ocr::text_layer`, `ocr::ocr` | KÖ: metin katmanı doğru; OCR görüntü-PDF'de Türkçe kelimeyi (ör. "Çalışma") bulur |
| 23 | Görsel Çıkarma | PDF → görseller (ZIP) | — | görsel yok | `images::extract` | KÖ: gömülü 2 görsel → 2 dosya, piksel boyutu eşit |

## İyileştirme (6)

| # | Araç | Girdi → Çıktı | Seçenekler | Sınır durumları | Modül | Kabul ölçütü |
|---|---|---|---|---|---|---|
| 24 | Sıkıştırma | PDF → PDF | hafif/dengeli/güçlü; rasterleştir | büyürse orijinal korunur | `compress` | KÖ: büyük JPEG içeren PDF küçülür, sayfa sayısı ve metin korunur |
| 25 | Düzleştirme | PDF → PDF | — | form yoksa aynen kaydet | `flatten` | KÖ: çıktıda /AcroForm alanı yok, alan değeri sayfa metninde |
| 26 | Onarma | PDF → PDF | — | açılamayan dosya | `repair` | KÖ: xref'i bozuk dosya onarılır ve açılır |
| 27 | Karşılaştırma | 2 PDF → rapor | — | sayfa sayısı farklı | `compare` | KÖ: farklı sayfa numaraları doğru, benzerlik oranı |
| 28 | Boş Sayfa Silme | PDF → PDF | eşik | hepsi boş → hata | `blank` | KÖ: 1 boş sayfa algılanır ve silinir |
| 29 | Toplu İşlem | N PDF → ZIP | 13 işlem | kısmi hata → `errors.txt`, hepsi hata → hata; parola isteyen dosyalar yalnızca "Parola kaldır" ile çalışır | `batch` | KÖ: 13 işlemin her biri 2 dosyada çalışır, ZIP'te çıktı ve gerekirse errors.txt |

## Güvenlik (7)

| # | Araç | Girdi → Çıktı | Seçenekler | Sınır durumları | Modül | Kabul ölçütü |
|---|---|---|---|---|---|---|
| 30 | İmza Doğrulama | PDF → rapor | parola | en fazla 32 imza, imza başına 4 MB | `signature` | KÖ: RSA, P-256 ve SHA-1 biçimli test imzaları geçerli; 1 bayt değişince veya imza boşluğuna başka veri gizlenince geçersiz |
| 31 | Parola Koyma | PDF → şifreli PDF | parola (≥4) | boş/boşluk parola reddi | `security::protect` | KÖ: parolasız açılmaz, doğru parolayla açılır, içerik aynı |
| 32 | Parola Kaldırma | şifreli PDF → PDF | parola | yanlış parola → hata | `security::unlock` | KÖ: yanlış parola reddedilir; doğruyla /Encrypt'siz çıktı |
| 33 | Belge Bilgisi | PDF → PDF | başlık, yazar, konu, anahtar kelimeler, oluşturan, üreten; tümünü temizle | Türkçe karakter | `metadata` | KÖ: Türkçe başlık yazılır ve geri okunur |
| 34 | Gizli Bilgileri Silme | PDF → PDF | — | XMP, Info, katalog eylemleri | `clean::remove_hidden_info` | KÖ: Info yok; katalogda /Metadata, /OpenAction, /AA ve /ViewerPreferences yok (belge JavaScript'ini ve gömülü dosyaları Temizle siler) |
| 35 | Yorumları Silme | PDF → PDF | — | Widget'lar korunur | `clean::remove_annotations` | KÖ: Widget dışı açıklama kalmaz, form alanları kalır |
| 36 | Temizleme | PDF → PDF | — | — | `clean::sanitize` | KÖ: 34+35 birlikte; ayrıca belge JavaScript'i, gömülü dosyalar ve form alanı eylemleri yok |

## Oluşturma (3)

| # | Araç | Girdi → Çıktı | Seçenekler | Sınır durumları | Modül | Kabul ölçütü |
|---|---|---|---|---|---|---|
| 37 | Fatura | form → PDF | gönderen/alıcı, kalemler, para birimi, vergi, not, logo, vade | çok kalem → çok sayfa | `business` | KÖ: toplamlar doğru (ara toplam, vergi, toplam), Türkçe metin çıkarılır |
| 38 | Makbuz | form → PDF | + ödeme yöntemi, ödeme tarihi | — | `business` | KÖ: "Makbuz" başlığı ve ödenen tutar |
| 39 | Teklif | form → PDF | + geçerlilik tarihi | — | `business` | KÖ: "Teklif" başlığı ve geçerlilik |
