// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Turkish / English text. Strings are written in pairs at the call site:
//! `t("Open", "Aç")`.

use sayfix_core::Error;
use std::sync::atomic::{AtomicBool, Ordering};

static TURKISH: AtomicBool = AtomicBool::new(false);

pub fn set_turkish(on: bool) {
    TURKISH.store(on, Ordering::Relaxed);
}

pub fn is_tr() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

pub fn t(en: &'static str, tr: &'static str) -> &'static str {
    if is_tr() { tr } else { en }
}

/// A number with its noun: English needs a singular form, Turkish does not.
pub fn count(n: usize, one: &'static str, many: &'static str, tr: &'static str) -> String {
    format!("{n} {}", t(if n == 1 { one } else { many }, tr))
}

/// Localized, human-readable error text.
pub fn error_text(error: &Error) -> String {
    let detail = |d: &str| {
        if d.is_empty() {
            String::new()
        } else {
            format!(" ({d})")
        }
    };
    match error {
        Error::Engine(d) => format!(
            "{}{}",
            t("The PDF engine could not start", "PDF motoru başlatılamadı"),
            detail(d)
        ),
        Error::Io { path, source } => format!(
            "{} {}: {source}",
            t("Could not read or write", "Okunamadı veya yazılamadı:"),
            path.display()
        ),
        Error::IoPlain(e) => format!("{}: {e}", t("File error", "Dosya hatası")),
        Error::Unreadable(d) => format!(
            "{}{}",
            t(
                "This file could not be read as a PDF or Office document",
                "Bu dosya PDF veya Office belgesi olarak okunamadı"
            ),
            detail(d)
        ),
        Error::PasswordRequired => t(
            "This file is password protected. Enter its password.",
            "Bu dosya parola korumalı. Parolasını gir.",
        )
        .into(),
        Error::WrongPassword => t("The password is not correct.", "Parola yanlış.").into(),
        Error::NoPages => t(
            "There are no pages in this PDF.",
            "Bu PDF'nin içinde hiç sayfa bulunmuyor.",
        )
        .into(),
        Error::Invalid(d) => translate_invalid(d),
        Error::Unsupported(d) => format!("{}{}", t("Not supported", "Desteklenmiyor"), detail(d)),
        Error::TooLarge(d) => format!(
            "{}{}",
            t(
                "The file is too large or too complex",
                "Dosya çok büyük veya çok karmaşık"
            ),
            detail(d)
        ),
        Error::Cancelled => t("Cancelled.", "İptal edildi.").into(),
        Error::Other(d) => d.clone(),
    }
}

/// Turkish versions of the core's validation messages (English is the source).
fn translate_invalid(msg: &str) -> String {
    if !is_tr() {
        let mut s = msg.to_string();
        if let Some(first) = s.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        return s;
    }
    let table: &[(&str, &str)] = &[
        ("you cannot delete every page", "Tüm sayfaları silemezsin"),
        ("no pages selected", "Sayfa seçilmedi"),
        (
            "the new order must contain every page exactly once",
            "Yeni sıra her sayfayı bir kez içermeli",
        ),
        (
            "set at least one margin above zero",
            "En az bir kenar için sıfırdan büyük değer gir",
        ),
        (
            "choose a part size of 1 MB or more",
            "Parça boyutunu 1 MB veya daha büyük seç",
        ),
        ("enter the watermark text", "Filigran metnini gir"),
        ("enter a header or a footer", "Üst veya alt bilgi gir"),
        ("type a password", "Bir parola yaz"),
        (
            "use a password of 4 or more characters",
            "4 veya daha fazla karakterli bir parola kullan",
        ),
        (
            "this PDF is not password protected",
            "Bu PDF parola korumalı değil",
        ),
        ("not password protected", "Parola korumalı değil"),
        (
            "every page is blank, so nothing would be left",
            "Bütün sayfalar boş; silinirse geriye sayfa kalmaz",
        ),
        (
            "there are no blank pages to remove",
            "Silinecek boş sayfa yok",
        ),
        (
            "this PDF contains no embedded images",
            "Bu PDF'de gömülü görsel yok",
        ),
        (
            "this PDF has no text layer; run Extract Text with OCR first",
            "Bu PDF'de metin katmanı yok; önce OCR ile metin çıkar",
        ),
        (
            "this PDF has no text layer; use OCR for scanned pages",
            "Bu PDF'de metin katmanı yok; taranmış sayfalar için OCR kullan",
        ),
        (
            "this Word document contains no text",
            "Bu Word belgesinin içinde metin yok",
        ),
        (
            "this workbook has no cells to print",
            "Bu çalışma kitabında yazdırılacak hücre yok",
        ),
        ("this presentation has no slides", "Bu sunumda slayt yok"),
        ("choose at least one image", "En az bir görsel seç"),
        ("choose at least two PDFs", "En az iki PDF seç"),
        ("add at least one field", "En az bir alan ekle"),
        (
            "a drop-down needs at least one option",
            "Açılır liste en az bir seçenek içermeli",
        ),
        ("a field is too small", "Alan çok küçük"),
        (
            "fill in who issues the document",
            "Belgeyi düzenleyenin adını yaz",
        ),
        ("fill in who the document is for", "Müşterinin adını yaz"),
        (
            "describe at least one item",
            "En az bir kalemin açıklamasını yaz",
        ),
        (
            "tax must be between 0 and 100 percent",
            "Vergi oranı 0 ile 100 arasında olmalı",
        ),
        ("add at least one PDF", "En az bir PDF ekle"),
        (
            "rotation must be a multiple of 90°",
            "Döndürme 90°'nin katı olmalı",
        ),
        (
            "the output would overwrite an input file; choose another name",
            "Çıktı bir girdi dosyasının üzerine yazacak; başka bir ad seç",
        ),
    ];
    for (en, tr) in table {
        if msg == *en {
            return tr.to_string();
        }
    }
    if let Some(rest) = msg.strip_prefix("page range '") {
        return format!("Sayfa aralığı geçersiz: '{rest}");
    }
    if msg.ends_with("is not a page number") {
        return format!("Geçersiz sayfa numarası: {msg}");
    }
    if let Some(rest) = msg
        .strip_prefix("page ")
        .and_then(|r| r.strip_suffix(" does not exist"))
    {
        return format!("{rest}. sayfa yok");
    }
    msg.to_string()
}

pub fn format_bytes(n: u64) -> String {
    let (v, unit) = if n >= 1024 * 1024 {
        (n as f64 / 1024.0 / 1024.0, "MB")
    } else if n >= 1024 {
        (n as f64 / 1024.0, "KB")
    } else {
        (n as f64, "B")
    };
    let s = if unit == "B" {
        format!("{n} B")
    } else {
        format!("{v:.1} {unit}")
    };
    if is_tr() { s.replace('.', ",") } else { s }
}
