// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! The catalog of the 39 tools in five groups, with names, descriptions and
//! search keywords in English and Turkish.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Edit,
    Convert,
    Optimize,
    Secure,
    Create,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Edit,
        Category::Convert,
        Category::Optimize,
        Category::Secure,
        Category::Create,
    ];
    pub fn name(self, tr: bool) -> &'static str {
        match (self, tr) {
            (Category::Edit, false) => "Edit",
            (Category::Edit, true) => "Düzenleme",
            (Category::Convert, false) => "Convert",
            (Category::Convert, true) => "Dönüştürme",
            (Category::Optimize, false) => "Optimize",
            (Category::Optimize, true) => "İyileştirme",
            (Category::Secure, false) => "Secure",
            (Category::Secure, true) => "Güvenlik",
            (Category::Create, false) => "Create",
            (Category::Create, true) => "Oluşturma",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    View,
    Merge,
    Split,
    Edit,
    MakeFillable,
    Sign,
    Watermark,
    DeletePages,
    PageNumbers,
    Reorder,
    Rotate,
    ExtractPages,
    Crop,
    HeaderFooter,
    MakePdf,
    ImageToPdf,
    PdfToImage,
    PdfToWord,
    WordToPdf,
    ExcelToPdf,
    PptToPdf,
    ExtractText,
    ExtractImages,
    Compress,
    Flatten,
    Repair,
    Compare,
    RemoveBlank,
    Batch,
    VerifySignatures,
    Protect,
    Unlock,
    Metadata,
    RemoveHidden,
    RemoveComments,
    Sanitize,
    Invoice,
    Receipt,
    Quote,
}

pub struct Info {
    pub tool: Tool,
    pub id: &'static str,
    pub category: Category,
    pub en: &'static str,
    pub tr: &'static str,
    pub desc_en: &'static str,
    pub desc_tr: &'static str,
    pub keywords: &'static str,
}

macro_rules! tool {
    ($t:ident, $id:literal, $c:ident, $en:literal, $tr:literal, $de:literal, $dt:literal, $kw:literal) => {
        Info {
            tool: Tool::$t,
            id: $id,
            category: Category::$c,
            en: $en,
            tr: $tr,
            desc_en: $de,
            desc_tr: $dt,
            keywords: $kw,
        }
    };
}

pub const TOOLS: [Info; 39] = [
    tool!(
        View,
        "view",
        Edit,
        "View PDF",
        "PDF Görüntüle",
        "Open a PDF, read, zoom and print it",
        "PDF'yi aç, oku, yakınlaştır ve yazdır",
        "open read reader viewer print aç oku görüntüleyici yazdır"
    ),
    tool!(
        Merge,
        "merge",
        Edit,
        "Merge PDF",
        "PDF Birleştir",
        "Join several PDFs, in the order you set",
        "Birden çok PDF'yi istediğin sırayla tek dosyada topla",
        "combine join birleştir ekle"
    ),
    tool!(
        Split,
        "split",
        Edit,
        "Split PDF",
        "PDF Böl",
        "Cut a long PDF into smaller files",
        "Uzun bir PDF'yi daha küçük dosyalara ayır",
        "separate divide ayır parçala"
    ),
    tool!(
        Edit,
        "edit",
        Edit,
        "Edit PDF",
        "PDF Düzenle",
        "Write, draw, redact and fill in forms on the page",
        "Sayfaya yaz, çiz, sansürle ve form doldur",
        "annotate text shape image form fill düzenle metin şekil form doldur"
    ),
    tool!(
        MakeFillable,
        "make-fillable",
        Edit,
        "Make Fillable",
        "Doldurulabilir Form",
        "Turn a printed form into one to fill in on screen",
        "Basılı formu ekranda doldurulabilir hâle getir",
        "form field acroform alan form"
    ),
    tool!(
        Sign,
        "sign",
        Edit,
        "Sign PDF",
        "PDF İmzala",
        "Put your handwritten signature on a page",
        "El yazısı imzanı sayfaya koy",
        "signature handwritten imza"
    ),
    tool!(
        Watermark,
        "watermark",
        Edit,
        "Watermark",
        "Filigran",
        "Print a pale text such as CONFIDENTIAL over the pages",
        "Sayfaların üstüne GİZLİ gibi soluk bir yazı bas",
        "stamp draft confidential damga taslak gizli"
    ),
    tool!(
        DeletePages,
        "delete-pages",
        Edit,
        "Delete Pages",
        "Sayfa Sil",
        "Take out the pages you no longer need",
        "Gereksiz sayfaları dosyadan çıkar",
        "remove pages sayfa kaldır"
    ),
    tool!(
        PageNumbers,
        "page-numbers",
        Edit,
        "Page Numbers",
        "Sayfa Numarası",
        "Number the pages, with your own format and start",
        "Sayfaları kendi biçiminle ve başlangıcınla numarala",
        "number numbering numara"
    ),
    tool!(
        Reorder,
        "reorder",
        Edit,
        "Reorder Pages",
        "Sayfa Sırala",
        "Rearrange the pages with the mouse or arrow keys",
        "Sayfaların yerini fareyle veya ok tuşlarıyla değiştir",
        "order sort arrange sırala düzenle"
    ),
    tool!(
        Rotate,
        "rotate",
        Edit,
        "Rotate Pages",
        "Sayfa Döndür",
        "Straighten pages that were scanned sideways",
        "Yan taranmış sayfaları düzelt",
        "turn orientation çevir döndür"
    ),
    tool!(
        ExtractPages,
        "extract-pages",
        Edit,
        "Extract Pages",
        "Sayfa Ayıkla",
        "Copy chosen pages to a separate PDF",
        "Seçtiğin sayfaları ayrı bir PDF'ye kopyala",
        "pick select save ayıkla seç"
    ),
    tool!(
        Crop,
        "crop",
        Edit,
        "Crop",
        "Kırp",
        "Cut off wide page margins",
        "Geniş sayfa kenarlarını kes",
        "trim margin kenar boşluk"
    ),
    tool!(
        HeaderFooter,
        "header-footer",
        Edit,
        "Header & Footer",
        "Üst/Alt Bilgi",
        "Repeat a title or note on each page",
        "Bir başlığı veya notu her sayfada yinele",
        "header footer üstbilgi altbilgi"
    ),
    tool!(
        MakePdf,
        "make-pdf",
        Convert,
        "Create PDF",
        "PDF Oluştur",
        "Clean up photographed documents and save them as PDF",
        "Fotoğrafı çekilmiş belgeleri temizleyip PDF yap",
        "scan photo camera tara fotoğraf"
    ),
    tool!(
        ImageToPdf,
        "image-to-pdf",
        Convert,
        "Image to PDF",
        "Görselden PDF",
        "Collect pictures in a PDF, one per page",
        "Resimleri her sayfada bir tane olacak şekilde PDF'de topla",
        "jpg png jpeg resim görsel"
    ),
    tool!(
        PdfToImage,
        "pdf-to-image",
        Convert,
        "PDF to Image",
        "PDF'den Görsel",
        "Export pages as PNG or JPG files",
        "Sayfaları PNG veya JPG olarak dışa aktar",
        "jpg png export resim"
    ),
    tool!(
        PdfToWord,
        "pdf-to-word",
        Convert,
        "PDF to Word",
        "PDF'den Word",
        "Move the text into a Word document",
        "Metni bir Word belgesine aktar",
        "docx word doc"
    ),
    tool!(
        WordToPdf,
        "word-to-pdf",
        Convert,
        "Word to PDF",
        "Word'den PDF",
        "Make a PDF from a .docx document",
        ".docx belgesinden PDF oluştur",
        "docx word doc"
    ),
    tool!(
        ExcelToPdf,
        "excel-to-pdf",
        Convert,
        "Excel to PDF",
        "Excel'den PDF",
        "Make a PDF from an .xlsx workbook",
        ".xlsx çalışma kitabından PDF oluştur",
        "xlsx xlsm spreadsheet sheet table tablo hesap çizelge"
    ),
    tool!(
        PptToPdf,
        "powerpoint-to-pdf",
        Convert,
        "PowerPoint to PDF",
        "PowerPoint'ten PDF",
        "Make a PDF from a .pptx presentation",
        ".pptx sunusundan PDF oluştur",
        "pptx slides sunum slayt"
    ),
    tool!(
        ExtractText,
        "extract-text",
        Convert,
        "Extract Text / OCR",
        "Metin Çıkar / OCR",
        "Get the text as a file; reads scans too",
        "Metni dosya olarak al; taranmış sayfaları da okur",
        "ocr text scan txt metin tara"
    ),
    tool!(
        ExtractImages,
        "extract-images",
        Convert,
        "Extract Images",
        "Görsel Çıkar",
        "Pull the original pictures out of a PDF",
        "PDF'nin içindeki özgün resimleri dışarı al",
        "pictures photos resim fotoğraf"
    ),
    tool!(
        Compress,
        "compress",
        Optimize,
        "Compress PDF",
        "PDF Sıkıştır",
        "Reduce the file size for e-mail or upload",
        "E-posta veya yükleme için dosya boyutunu azalt",
        "reduce size smaller küçült boyut"
    ),
    tool!(
        Flatten,
        "flatten",
        Optimize,
        "Flatten PDF",
        "PDF Düzleştir",
        "Make filled-in form answers permanent",
        "Doldurulmuş form yanıtlarını kalıcı yap",
        "flatten form düzleştir"
    ),
    tool!(
        Repair,
        "repair",
        Optimize,
        "Repair PDF",
        "PDF Onar",
        "Rescue a damaged PDF",
        "Hasarlı bir PDF'yi kurtar",
        "fix broken corrupt onar bozuk"
    ),
    tool!(
        Compare,
        "compare",
        Optimize,
        "Compare PDF",
        "PDF Karşılaştır",
        "List the differences in the text of two PDFs",
        "İki PDF'nin metnindeki farkları listele",
        "diff difference fark karşılaştır"
    ),
    tool!(
        RemoveBlank,
        "remove-blank",
        Optimize,
        "Remove Blank Pages",
        "Boş Sayfa Sil",
        "Drop empty pages, for example after scanning",
        "Örneğin taramadan kalan boş sayfaları at",
        "blank empty boş"
    ),
    tool!(
        Batch,
        "batch",
        Optimize,
        "Batch Processing",
        "Toplu İşlem",
        "Run one task on a whole set of files",
        "Tek bir işi bir grup dosyada çalıştır",
        "bulk many multiple toplu çoklu"
    ),
    tool!(
        VerifySignatures,
        "verify-signatures",
        Secure,
        "Verify Signatures",
        "İmza Doğrula",
        "Check who signed a PDF and if it changed since",
        "PDF'yi kimin imzaladığını ve sonradan değişip değişmediğini denetle",
        "digital signature certificate dijital imza sertifika"
    ),
    tool!(
        Protect,
        "protect",
        Secure,
        "Protect PDF",
        "Parola Koy",
        "Encrypt the file so that only a password opens it",
        "Dosyayı yalnızca parolayla açılacak şekilde şifrele",
        "password encrypt lock parola şifre kilitle"
    ),
    tool!(
        Unlock,
        "unlock",
        Secure,
        "Unlock PDF",
        "Parola Kaldır",
        "Save a copy without the password you enter",
        "Girdiğin parolayı kaldırıp parolasız bir kopya kaydet",
        "password decrypt parola şifre kaldır"
    ),
    tool!(
        Metadata,
        "metadata",
        Secure,
        "Document Info",
        "Belge Bilgisi",
        "Edit document properties such as title and author",
        "Başlık ve yazar gibi belge özelliklerini düzenle",
        "metadata properties title author özellik başlık yazar"
    ),
    tool!(
        RemoveHidden,
        "remove-metadata",
        Secure,
        "Remove Hidden Info",
        "Gizli Bilgileri Sil",
        "Delete properties and data you cannot see on the page",
        "Sayfada görünmeyen özellikleri ve verileri sil",
        "metadata privacy gizlilik meta"
    ),
    tool!(
        RemoveComments,
        "remove-annotations",
        Secure,
        "Remove Comments",
        "Yorumları Sil",
        "Delete the notes and markings of reviewers",
        "İnceleyenlerin notlarını ve işaretlerini sil",
        "annotations notes highlights yorum not"
    ),
    tool!(
        Sanitize,
        "sanitize",
        Secure,
        "Clean Up",
        "Temizle",
        "Strip hidden data, comments and scripts before sharing",
        "Paylaşmadan önce gizli veri, yorum ve betikleri ayıkla",
        "sanitize clean temizle"
    ),
    tool!(
        Invoice,
        "invoice",
        Create,
        "Invoice",
        "Fatura",
        "Bill a customer for work or goods",
        "Müşteriye iş veya ürün için fatura kes",
        "bill fatura"
    ),
    tool!(
        Receipt,
        "receipt",
        Create,
        "Receipt",
        "Makbuz",
        "Confirm in writing that you were paid",
        "Ödeme aldığını yazılı olarak belgele",
        "payment makbuz ödeme"
    ),
    tool!(
        Quote,
        "quote",
        Create,
        "Quote",
        "Teklif",
        "Offer a price before the work starts",
        "İşe başlamadan önce fiyat ver",
        "estimate offer teklif"
    ),
];

pub fn info(tool: Tool) -> &'static Info {
    TOOLS.iter().find(|i| i.tool == tool).unwrap_or(&TOOLS[0])
}

pub fn by_id(id: &str) -> Option<&'static Info> {
    TOOLS.iter().find(|i| i.id == id)
}

/// Turkish-aware lowercase for search.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            'İ' | 'I' | 'ı' => vec!['i'],
            'Ş' | 'ş' => vec!['s'],
            'Ğ' | 'ğ' => vec!['g'],
            'Ü' | 'ü' => vec!['u'],
            'Ö' | 'ö' => vec!['o'],
            'Ç' | 'ç' => vec!['c'],
            c => c.to_lowercase().collect(),
        })
        .collect()
}

pub fn matches(info: &Info, query: &str) -> bool {
    let q = fold(query.trim());
    if q.is_empty() {
        return true;
    }
    let hay = fold(&format!(
        "{} {} {} {} {}",
        info.en, info.tr, info.desc_en, info.desc_tr, info.keywords
    ));
    q.split_whitespace().all(|w| hay.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_39_unique_tools() {
        let mut ids: Vec<&str> = TOOLS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 39);
        assert_eq!(
            TOOLS
                .iter()
                .filter(|t| t.category == Category::Edit)
                .count(),
            14
        );
        assert_eq!(
            TOOLS
                .iter()
                .filter(|t| t.category == Category::Convert)
                .count(),
            9
        );
        assert_eq!(
            TOOLS
                .iter()
                .filter(|t| t.category == Category::Optimize)
                .count(),
            6
        );
        assert_eq!(
            TOOLS
                .iter()
                .filter(|t| t.category == Category::Secure)
                .count(),
            7
        );
        assert_eq!(
            TOOLS
                .iter()
                .filter(|t| t.category == Category::Create)
                .count(),
            3
        );
    }
    #[test]
    fn search_is_turkish_aware() {
        assert!(matches(info(Tool::Compress), "sıkıştır"));
        assert!(matches(info(Tool::Compress), "SIKISTIR"));
        assert!(matches(info(Tool::Protect), "şifre"));
        assert!(matches(info(Tool::ExcelToPdf), "excel tablo"));
        assert!(!matches(info(Tool::Merge), "ocr"));
    }
}
