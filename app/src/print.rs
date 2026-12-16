//! Printing. Linux: CUPS `lp` (prints PDF directly). Windows: pages are
//! rendered with PDFium and sent to the printer chosen in the system dialog
//! through GDI.

#[cfg(not(windows))]
use crate::i18n::t;

#[cfg(not(windows))]
pub fn print(bytes: &[u8], password: Option<&str>, name: &str) -> Result<String, String> {
    use std::process::Command;
    // CUPS cannot open encrypted files without the password: print a decrypted copy.
    let data = if password.is_some() {
        sayfix_core::security::unlock(bytes, password.unwrap_or(""))
            .map_err(|e| crate::i18n::error_text(&e))?
    } else {
        bytes.to_vec()
    };
    let dir = std::env::temp_dir().join(format!("sayfix-print-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("document.pdf");
    std::fs::write(&path, &data).map_err(|e| e.to_string())?;
    let result = Command::new("lp").arg("-t").arg(name).arg(&path).output();
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
    match result {
        Ok(out) if out.status.success() => Ok(format!(
            "{} {}",
            t(
                "Sent to the default printer:",
                "Varsayılan yazıcıya gönderildi:"
            ),
            String::from_utf8_lossy(&out.stdout).trim()
        )),
        Ok(out) => Err(format!(
            "{} {}",
            t("Printing failed:", "Yazdırma başarısız:"),
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Err(_) => Err(t(
            "Printing needs CUPS (the `lp` command), which was not found.",
            "Yazdırma için CUPS (`lp` komutu) gerekli, bulunamadı.",
        )
        .into()),
    }
}

#[cfg(windows)]
pub fn print(bytes: &[u8], password: Option<&str>, name: &str) -> Result<String, String> {
    win::print(bytes, password, name)
}

#[cfg(windows)]
mod win {
    use crate::i18n::t;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::*;
    use windows_sys::Win32::UI::Controls::Dialogs::*;

    pub fn print(bytes: &[u8], password: Option<&str>, name: &str) -> Result<String, String> {
        let doc = sayfix_core::render::open(bytes.to_vec(), password)
            .map_err(|e| crate::i18n::error_text(&e))?;
        let pages = sayfix_core::render::page_count(&doc);
        // SAFETY: Win32 printing calls with properly initialized structures;
        // every handle is released before returning.
        unsafe {
            let mut pd: PRINTDLGW = std::mem::zeroed();
            pd.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
            pd.Flags = PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
            pd.nFromPage = 1;
            pd.nToPage = pages as u16;
            pd.nMinPage = 1;
            pd.nMaxPage = pages as u16;
            if PrintDlgW(&mut pd) == 0 {
                return Ok(t("Printing cancelled.", "Yazdırma iptal edildi.").into());
            }
            let hdc = pd.hDC;
            let (from, to) = if pd.Flags & PD_PAGENUMS != 0 {
                (pd.nFromPage as usize, pd.nToPage as usize)
            } else {
                (1, pages)
            };
            let title: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let info = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: title.as_ptr(),
                lpszOutput: std::ptr::null(),
                lpszDatatype: std::ptr::null(),
                fwType: 0,
            };
            if StartDocW(hdc, &info) <= 0 {
                DeleteDC(hdc);
                return Err(t(
                    "The printer could not start the job.",
                    "Yazıcı işi başlatamadı.",
                )
                .into());
            }
            let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX as i32) as f32;
            let page_w = GetDeviceCaps(hdc, HORZRES as i32);
            let page_h = GetDeviceCaps(hdc, VERTRES as i32);
            let mut error = None;
            for index in from.saturating_sub(1)..to.min(pages) {
                let (w, h) = match sayfix_core::render::page_size(&doc, index) {
                    Ok(s) => s,
                    Err(e) => {
                        error = Some(crate::i18n::error_text(&e));
                        break;
                    }
                };
                let dpi = dpi_x.min(300.0);
                let Ok(img) = sayfix_core::render::render_dpi(&doc, index, dpi) else {
                    error = Some("render".into());
                    break;
                };
                let rgb = sayfix_core::render::flatten_alpha(&img);
                let (iw, ih) = (rgb.width() as i32, rgb.height() as i32);
                // Bottom-up BGR rows, 4-byte aligned.
                let stride = ((iw * 3 + 3) / 4 * 4) as usize;
                let mut bits = vec![0u8; stride * ih as usize];
                for y in 0..ih as usize {
                    for x in 0..iw as usize {
                        let p = rgb.get_pixel(x as u32, y as u32).0;
                        let o = (ih as usize - 1 - y) * stride + x * 3;
                        bits[o] = p[2];
                        bits[o + 1] = p[1];
                        bits[o + 2] = p[0];
                    }
                }
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = iw;
                bmi.bmiHeader.biHeight = ih;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 24;
                bmi.bmiHeader.biCompression = BI_RGB;
                let scale = (page_w as f32 / w).min(page_h as f32 / h);
                let (dw, dh) = ((w * scale) as i32, (h * scale) as i32);
                StartPage(hdc);
                StretchDIBits(
                    hdc,
                    (page_w - dw) / 2,
                    (page_h - dh) / 2,
                    dw,
                    dh,
                    0,
                    0,
                    iw,
                    ih,
                    bits.as_ptr() as *const _,
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                EndPage(hdc);
            }
            if error.is_some() {
                AbortDoc(hdc);
            } else {
                EndDoc(hdc);
            }
            DeleteDC(hdc);
            match error {
                Some(e) => Err(e),
                None => Ok(t("Sent to the printer.", "Yazıcıya gönderildi.").into()),
            }
        }
    }
}
