[English](SECURITY.md) | Türkçe

# Güvenlik politikası

Sayfix herkesten gelebilecek PDF ve Office dosyalarını açar. Bu yüzden zararlı dosyalarla ilgili bildirimler özellikle değerlidir.

## Desteklenen sürümler

Güvenlik düzeltmeleri yalnızca yayımlanan en son sürüme yapılır.

## Güvenlik açığı bildirme

Lütfen bir açığı herkese açık bir issue içinde anlatma.

1. Deponun [Security sekmesini](https://github.com/dinler03/sayfix/security) aç ve **Report a vulnerability** düğmesini seç. Bildirimi yalnızca projenin sorumlusu görür.
2. Bu düğme yoksa yalnızca özel bir iletişim yolu isteyen bir issue aç. Ayrıntıları yazma.

İşe yarayan bilgiler:

- Sayfix sürümü (`sayfix --version`) ve işletim sistemin
- sorunu gösteren adımlar ve bir saldırganın ne kazanabileceği
- gerekiyorsa küçük bir örnek dosya. Dosyayı bildirim için oluştur, kişisel belge gönderme.

Projeyi tek kişi boş zamanında sürdürüyor, bu yüzden belirli bir yanıt süresi sözü verilmez. Ayrıntıları yayımlamadan önce lütfen düzeltmeyi bekle.

## Neler güvenlik açığı sayılır

- Sayfix'e kod çalıştırtan veya erişmemesi gereken dosyaları okutan ya da yazdıran bir dosya
- uygulamanın kurduğu herhangi bir ağ bağlantısı
- geçerli görünen sahte veya değiştirilmiş bir imza
- sansürlendiği hâlde kaydedilen dosyada kalan içerik
- ayarlara, geçmişe veya günlüklere yazılan bir parola
- üzerine yazılan bir girdi dosyası veya sorulmadan değiştirilen başka bir dosya

Yalnızca Sayfix'in kapanmasına veya donmasına yol açan bir dosya normal bir hatadır. Bunun için herkese açık issue açabilirsin.

## Bilinen sınırlar

Bunlar belgelenmiştir, bildirmen gerekmez:

- Uygulama çevrimdışı olduğu için imza denetimi iptal durumunu (CRL/OCSP) ve zaman damgalarını kapsamaz.
- PDF Düzenle ile yeniden yazılan satırın eski metni dosyada gizli kalır. Silmek için Sansürle'yi kullan.
- Linux'ta yazdırma, PDF'nin geçici bir kopyasını sistemin geçici klasörüne yazar ve yazıcıya gönderdikten sonra siler. Parola korumalı bir PDF'de bu kopya şifresizdir.

PDFium, Tesseract veya başka bir kitaplıktaki açıklar o projeye de bildirilmelidir. Sayfix'in güncellenmesi gerekiyorsa bize de haber ver. Kod değişikliklerinin kuralları [CONTRIBUTING.tr.md](CONTRIBUTING.tr.md#güvenlik-kuralları) dosyasındadır.
