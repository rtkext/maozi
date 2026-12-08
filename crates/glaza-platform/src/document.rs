//! Native PDF rendering and metadata probing (macOS CoreGraphics + pdftoppm/qlmanage fallback).

use std::path::Path;

/// Decoded RGBA bitmap for a rendered PDF page plus per-page point dimensions.
#[derive(Debug, Clone)]
pub struct PdfPageBitmap {
    pub page: usize,
    pub page_count: usize,
    pub orig_width: usize,
    pub orig_height: usize,
    pub tex_width: usize,
    pub tex_height: usize,
    pub page_sizes: Vec<(u16, u16)>,
    pub rgba: Vec<u8>,
}

/// PDF render outcome including encrypted-document detection and non-macOS PNG fallback path.
#[derive(Debug)]
pub enum PdfRenderOutput {
    Rgba(PdfPageBitmap),
    Encrypted { page_count: usize },
}

/// Structured PDF document metadata extracted via `pdfinfo` on non-macOS platforms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdfDocInfo {
    pub page_count: usize,
    pub page_sizes: Vec<(u16, u16)>,
    pub version: Option<String>,
    pub encrypted: bool,
}

/// Returns `true` if `path` has a `.pdf` extension.
pub fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Renders `page_1based` of a PDF into an RGBA bitmap on macOS CoreGraphics.
#[cfg(target_os = "macos")]
pub fn render_pdf_page_rgba(
    path: &Path,
    page_1based: usize,
    max_dim: u32,
) -> Option<PdfRenderOutput> {
    macos_pdf::render_page(path, page_1based, max_dim.max(64))
}

/// Renders `page_1based` of an in-memory PDF document into an RGBA bitmap on macOS CoreGraphics.
#[cfg(target_os = "macos")]
pub fn render_pdf_page_rgba_from_bytes(
    pdf_bytes: &[u8],
    page_1based: usize,
    max_dim: u32,
) -> Option<PdfRenderOutput> {
    macos_pdf::render_page_from_bytes(pdf_bytes, page_1based, max_dim.max(64))
}

/// Non-macOS fallback stub for in-memory PDF buffers.
#[cfg(not(target_os = "macos"))]
pub fn render_pdf_page_rgba_from_bytes(
    _pdf_bytes: &[u8],
    _page_1based: usize,
    _max_dim: u32,
) -> Option<PdfRenderOutput> {
    None
}

/// Non-macOS targets use `render_pdf_page_png_fallback`.
#[cfg(not(target_os = "macos"))]
pub fn render_pdf_page_rgba(
    _path: &Path,
    _page_1based: usize,
    _max_dim: u32,
) -> Option<PdfRenderOutput> {
    None
}

/// Fallback PNG rendering via `pdftoppm` when native CoreGraphics PDF rendering is unavailable.
pub fn render_pdf_page_png_fallback(
    path: &Path,
    page_1based: usize,
    max_dim: u32,
) -> Option<Vec<u8>> {
    let pdftoppm = crate::tools::find_tool("pdftoppm")?;
    let dir = tempfile::tempdir().ok()?;
    let prefix = dir.path().join("page");
    let page_str = page_1based.max(1).to_string();
    let scale_str = max_dim.max(64).to_string();
    let status = std::process::Command::new(pdftoppm)
        .args([
            "-png",
            "-singlefile",
            "-f",
            &page_str,
            "-l",
            &page_str,
            "-scale-to",
            &scale_str,
        ])
        .arg(path)
        .arg(&prefix)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    let out_png = dir.path().join("page.png");
    std::fs::read(out_png).ok()
}

/// Renders `page_1based` of an in-memory PDF document via `pdftoppm` when CoreGraphics is unavailable.
pub fn render_pdf_bytes_png_fallback(
    pdf_bytes: &[u8],
    page_1based: usize,
    max_dim: u32,
) -> Option<(Vec<u8>, Option<PdfDocInfo>)> {
    let mut tmp = tempfile::Builder::new().suffix(".pdf").tempfile().ok()?;
    std::io::Write::write_all(&mut tmp, pdf_bytes).ok()?;
    let info = read_pdf_doc_info(tmp.path());
    let png = render_pdf_page_png_fallback(tmp.path(), page_1based, max_dim)?;
    Some((png, info))
}

#[allow(dead_code)]
fn parse_pts_pair(raw: &str) -> Option<(u16, u16)> {
    let clean = raw.split("pts").next().unwrap_or(raw).trim();
    let (w_str, h_str) = clean.split_once('x')?;
    let w = w_str.trim().parse::<f64>().ok()?.round();
    let h = h_str.trim().parse::<f64>().ok()?.round();
    if w > 0.0 && h > 0.0 {
        Some((w.clamp(1.0, 65000.0) as u16, h.clamp(1.0, 65000.0) as u16))
    } else {
        None
    }
}

/// Parses `pdfinfo` stdout into structured [`PdfDocInfo`].
#[allow(dead_code)]
pub(crate) fn parse_pdfinfo_output(text: &str) -> PdfDocInfo {
    let mut info = PdfDocInfo::default();
    let mut default_size: Option<(u16, u16)> = None;
    let mut indexed_sizes: Vec<(usize, (u16, u16))> = Vec::new();

    for raw in text.lines() {
        let Some((k, v)) = raw.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key == "Pages" {
            info.page_count = val.parse::<usize>().unwrap_or(0);
        } else if key == "PDF version" && !val.is_empty() {
            info.version = Some(val.to_owned());
        } else if key == "Encrypted" {
            info.encrypted = val.to_ascii_lowercase().starts_with("yes");
        } else if key == "Page size" {
            default_size = parse_pts_pair(val);
        } else if let Some(rest) = key.strip_prefix("Page ")
            && let Some(num_str) = rest.strip_suffix(" size")
            && let Ok(idx) = num_str.trim().parse::<usize>()
            && let Some(sz) = parse_pts_pair(val)
        {
            indexed_sizes.push((idx, sz));
        }
    }

    if !indexed_sizes.is_empty() {
        indexed_sizes.sort_by_key(|(idx, _)| *idx);
        info.page_sizes = indexed_sizes.into_iter().map(|(_, s)| s).collect();
    } else if let Some(sz) = default_size
        && info.page_count > 0
    {
        info.page_sizes = vec![sz; info.page_count.min(2000)];
    }

    info
}

/// Queries document page count, dimensions, encryption, and PDF version via `pdfinfo`.
pub fn read_pdf_doc_info(path: &Path) -> Option<PdfDocInfo> {
    let pdfinfo = crate::tools::find_tool("pdfinfo")?;
    let out = std::process::Command::new(pdfinfo)
        .args(["-f", "1", "-l", "500"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() && out.stdout.is_empty() {
        return None;
    }
    Some(parse_pdfinfo_output(&String::from_utf8_lossy(&out.stdout)))
}

/// Reads structured metadata rows (`PAGES`, `PAGE SIZE`, `PDF VERSION`) for a PDF document.
pub fn read_pdf_metadata_rows(path: &Path) -> Vec<(String, String)> {
    #[cfg(target_os = "macos")]
    {
        macos_pdf::metadata_rows(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let Some(info) = read_pdf_doc_info(path) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        if info.page_count > 0 {
            rows.push(("PAGES".to_owned(), info.page_count.to_string()));
        }
        if let Some((w, h)) = info.page_sizes.first().copied() {
            rows.push(("PAGE SIZE".to_owned(), format!("{w}×{h} pt")));
        }
        if let Some(ver) = info.version {
            rows.push(("PDF VERSION".to_owned(), ver));
        }
        if info.encrypted {
            rows.push(("ENCRYPTED".to_owned(), "Yes".to_owned()));
        }
        rows
    }
}

#[cfg(target_os = "macos")]
mod macos_pdf {
    use super::{PdfPageBitmap, PdfRenderOutput};
    use std::{ffi::c_void, os::unix::ffi::OsStrExt, path::Path, ptr};

    const ALPHA_PREMULTIPLIED_LAST_32_BIG: u32 = 1 | (4 << 12);
    const PDF_BOX_MEDIA: i32 = 0;
    const PDF_BOX_CROP: i32 = 1;
    const CG_INTERPOLATION_HIGH: i32 = 3;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGAffineTransform {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        tx: f64,
        ty: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            alloc: *const c_void,
            buf: *const u8,
            len: isize,
            is_dir: u8,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGDataProviderCreateWithData(
            info: *const c_void,
            data: *const u8,
            size: usize,
            release_data: *const c_void,
        ) -> *const c_void;
        fn CGDataProviderRelease(provider: *const c_void);
        fn CGPDFDocumentCreateWithURL(url: *const c_void) -> *const c_void;
        fn CGPDFDocumentCreateWithProvider(provider: *const c_void) -> *const c_void;
        fn CGPDFDocumentRelease(document: *const c_void);
        fn CGPDFDocumentIsEncrypted(document: *const c_void) -> u8;
        fn CGPDFDocumentIsUnlocked(document: *const c_void) -> u8;
        fn CGPDFDocumentGetVersion(
            document: *const c_void,
            major_version: *mut i32,
            minor_version: *mut i32,
        );
        fn CGPDFDocumentGetNumberOfPages(document: *const c_void) -> usize;
        fn CGPDFDocumentGetPage(document: *const c_void, page_number: usize) -> *const c_void;
        fn CGPDFPageGetBoxRect(page: *const c_void, box_kind: i32) -> CGRect;
        fn CGPDFPageGetRotationAngle(page: *const c_void) -> i32;
        fn CGPDFPageGetDrawingTransform(
            page: *const c_void,
            box_kind: i32,
            rect: CGRect,
            rotate: i32,
            preserve_aspect_ratio: u8,
        ) -> CGAffineTransform;

        fn CGColorSpaceCreateDeviceRGB() -> *const c_void;
        fn CGColorSpaceRelease(space: *const c_void);
        fn CGBitmapContextCreate(
            data: *mut u8,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *const c_void,
            bitmap_info: u32,
        ) -> *const c_void;
        fn CGContextRelease(ctx: *const c_void);
        fn CGContextSaveGState(ctx: *const c_void);
        fn CGContextRestoreGState(ctx: *const c_void);
        fn CGContextSetRGBFillColor(ctx: *const c_void, r: f64, g: f64, b: f64, a: f64);
        fn CGContextFillRect(ctx: *const c_void, rect: CGRect);
        fn CGContextScaleCTM(ctx: *const c_void, sx: f64, sy: f64);
        fn CGContextConcatCTM(ctx: *const c_void, transform: CGAffineTransform);
        fn CGContextSetInterpolationQuality(ctx: *const c_void, quality: i32);
        fn CGContextDrawPDFPage(ctx: *const c_void, page: *const c_void);
    }

    struct PdfDoc(*const c_void);
    impl PdfDoc {
        fn open(path: &Path) -> Option<Self> {
            unsafe {
                let raw = path.as_os_str().as_bytes();
                let url = CFURLCreateFromFileSystemRepresentation(
                    ptr::null(),
                    raw.as_ptr(),
                    raw.len() as isize,
                    0,
                );
                if url.is_null() {
                    return None;
                }
                let doc = CGPDFDocumentCreateWithURL(url);
                CFRelease(url);
                if doc.is_null() {
                    None
                } else {
                    Some(Self(doc))
                }
            }
        }

        fn open_bytes(bytes: &[u8]) -> Option<Self> {
            unsafe {
                if bytes.is_empty() {
                    return None;
                }
                let provider = CGDataProviderCreateWithData(
                    ptr::null(),
                    bytes.as_ptr(),
                    bytes.len(),
                    ptr::null(),
                );
                if provider.is_null() {
                    return None;
                }
                let doc = CGPDFDocumentCreateWithProvider(provider);
                CGDataProviderRelease(provider);
                if doc.is_null() {
                    None
                } else {
                    Some(Self(doc))
                }
            }
        }
    }
    impl Drop for PdfDoc {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CGPDFDocumentRelease(self.0) };
            }
        }
    }

    fn effective_page_size(page: *const c_void) -> (i32, f64, f64) {
        unsafe {
            let crop = CGPDFPageGetBoxRect(page, PDF_BOX_CROP);
            let (box_kind, rect) = if crop.size.width > 0.5 && crop.size.height > 0.5 {
                (PDF_BOX_CROP, crop)
            } else {
                (PDF_BOX_MEDIA, CGPDFPageGetBoxRect(page, PDF_BOX_MEDIA))
            };
            let rot = CGPDFPageGetRotationAngle(page).rem_euclid(360);
            if rot == 90 || rot == 270 {
                (box_kind, rect.size.height, rect.size.width)
            } else {
                (box_kind, rect.size.width, rect.size.height)
            }
        }
    }

    pub(super) fn render_page(
        path: &Path,
        page_1based: usize,
        max_dim: u32,
    ) -> Option<PdfRenderOutput> {
        let doc = PdfDoc::open(path)?;
        render_doc_page(&doc, page_1based, max_dim)
    }

    pub(super) fn render_page_from_bytes(
        bytes: &[u8],
        page_1based: usize,
        max_dim: u32,
    ) -> Option<PdfRenderOutput> {
        let doc = PdfDoc::open_bytes(bytes)?;
        render_doc_page(&doc, page_1based, max_dim)
    }

    fn render_doc_page(
        doc: &PdfDoc,
        page_1based: usize,
        max_dim: u32,
    ) -> Option<PdfRenderOutput> {
        unsafe {
            let page_count = CGPDFDocumentGetNumberOfPages(doc.0);
            if CGPDFDocumentIsEncrypted(doc.0) != 0 && CGPDFDocumentIsUnlocked(doc.0) == 0 {
                return Some(PdfRenderOutput::Encrypted { page_count });
            }
            if page_count == 0 {
                return None;
            }
            let page_num = page_1based.clamp(1, page_count);
            let pdf_page = CGPDFDocumentGetPage(doc.0, page_num);
            if pdf_page.is_null() {
                return None;
            }
            let (box_kind, pt_w, pt_h) = effective_page_size(pdf_page);
            if pt_w <= 0.5 || pt_h <= 0.5 {
                return None;
            }

            let capped_pages = page_count.min(400);
            let mut page_sizes = Vec::with_capacity(capped_pages);
            for p_idx in 1..=capped_pages {
                let p = CGPDFDocumentGetPage(doc.0, p_idx);
                if p.is_null() {
                    page_sizes.push((pt_w.round().clamp(1.0, 65000.0) as u16, pt_h.round().clamp(1.0, 65000.0) as u16));
                } else {
                    let (_, pw, ph) = effective_page_size(p);
                    page_sizes.push((
                        pw.round().clamp(1.0, 65000.0) as u16,
                        ph.round().clamp(1.0, 65000.0) as u16,
                    ));
                }
            }

            let scale = (max_dim as f64) / pt_w.max(pt_h);
            let tex_w = (pt_w * scale).round().clamp(1.0, max_dim as f64) as usize;
            let tex_h = (pt_h * scale).round().clamp(1.0, max_dim as f64) as usize;
            let orig_w = pt_w.round().max(1.0) as usize;
            let orig_h = pt_h.round().max(1.0) as usize;

            let cs = CGColorSpaceCreateDeviceRGB();
            if cs.is_null() {
                return None;
            }
            let mut rgba = vec![0u8; tex_w * tex_h * 4];
            let ctx = CGBitmapContextCreate(
                rgba.as_mut_ptr(),
                tex_w,
                tex_h,
                8,
                tex_w * 4,
                cs,
                ALPHA_PREMULTIPLIED_LAST_32_BIG,
            );
            CGColorSpaceRelease(cs);
            if ctx.is_null() {
                return None;
            }

            let dest = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: tex_w as f64,
                    height: tex_h as f64,
                },
            };
            // PDF pages expect an opaque white paper backdrop.
            CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(ctx, dest);
            CGContextSetInterpolationQuality(ctx, CG_INTERPOLATION_HIGH);

            let page_dest = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: pt_w,
                    height: pt_h,
                },
            };
            let sx = tex_w as f64 / pt_w;
            let sy = tex_h as f64 / pt_h;
            CGContextSaveGState(ctx);
            // CGPDFPageGetDrawingTransform clamps scale to <= 1.0 (leaving small pages centered
            // inside larger bitmaps); scale the context to target pixels first so vector glyphs
            // and shapes fill the entire Retina canvas cleanly edge-to-edge.
            CGContextScaleCTM(ctx, sx, sy);
            let xform = CGPDFPageGetDrawingTransform(pdf_page, box_kind, page_dest, 0, 1);
            CGContextConcatCTM(ctx, xform);
            CGContextDrawPDFPage(ctx, pdf_page);
            CGContextRestoreGState(ctx);
            CGContextRelease(ctx);

            Some(PdfRenderOutput::Rgba(PdfPageBitmap {
                page: page_num,
                page_count,
                orig_width: orig_w,
                orig_height: orig_h,
                tex_width: tex_w,
                tex_height: tex_h,
                page_sizes,
                rgba,
            }))
        }
    }

    pub(super) fn metadata_rows(path: &Path) -> Vec<(String, String)> {
        let Some(doc) = PdfDoc::open(path) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        unsafe {
            let pages = CGPDFDocumentGetNumberOfPages(doc.0);
            rows.push(("PAGES".to_owned(), pages.to_string()));

            let mut major = 0i32;
            let mut minor = 0i32;
            CGPDFDocumentGetVersion(doc.0, &mut major, &mut minor);
            if major > 0 {
                rows.push(("PDF VERSION".to_owned(), format!("{major}.{minor}")));
            }

            if pages > 0 {
                let first = CGPDFDocumentGetPage(doc.0, 1);
                if !first.is_null() {
                    let (_, pt_w, pt_h) = effective_page_size(first);
                    if pt_w > 0.5 && pt_h > 0.5 {
                        let w_r = pt_w.round() as u32;
                        let h_r = pt_h.round() as u32;
                        let paper = match (w_r.min(h_r), w_r.max(h_r)) {
                            (594..=596, 841..=843) => " · A4",
                            (611..=613, 791..=793) => " · US Letter",
                            (419..=421, 594..=596) => " · A5",
                            _ => "",
                        };
                        rows.push(("PAGE SIZE".to_owned(), format!("{w_r}×{h_r} pt{paper}")));
                    }
                }
            }

            if CGPDFDocumentIsEncrypted(doc.0) != 0 {
                rows.push((
                    "SECURITY".to_owned(),
                    if CGPDFDocumentIsUnlocked(doc.0) != 0 {
                        "Encrypted (unlocked)".to_owned()
                    } else {
                        "Password protected".to_owned()
                    },
                ));
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::{PdfRenderOutput, is_pdf_path, read_pdf_metadata_rows, render_pdf_page_rgba};
    use std::{fs, path::Path};

    fn minimal_two_page_pdf() -> Vec<u8> {
        let mut pdf = Vec::new();
        let mut offsets = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");

        let push_obj = |buf: &mut Vec<u8>, offs: &mut Vec<usize>, id: usize, body: &str| {
            offs.push(buf.len());
            buf.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
        };

        push_obj(&mut pdf, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
        push_obj(
            &mut pdf,
            &mut offsets,
            2,
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 5 0 R >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            4,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>",
        );
        let stream = "0 0 1 rg 0 0 200 100 re f\n";
        push_obj(
            &mut pdf,
            &mut offsets,
            5,
            &format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        );

        let xref_pos = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                offsets.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn parses_pdfinfo_stdout_for_multipage_and_encrypted_pdfs() {
        let info = super::parse_pdfinfo_output(
            "Title: Demo\nPages:           3\nEncrypted:      no\nPage    1 size: 595.28 x 841.89 pts (A4)\nPage    2 size: 612 x 792 pts (letter)\nPage    3 size: 612 x 792 pts (letter)\nPDF version:    1.7\n",
        );
        assert_eq!(info.page_count, 3);
        assert!(!info.encrypted);
        assert_eq!(info.version.as_deref(), Some("1.7"));
        assert_eq!(info.page_sizes, vec![(595, 842), (612, 792), (612, 792)]);

        let enc = super::parse_pdfinfo_output("Pages: 4\nEncrypted: yes (print:yes copy:no)\n");
        assert_eq!(enc.page_count, 4);
        assert!(enc.encrypted);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn renders_pdf_pages_and_extracts_metadata_via_coregraphics() {
        let dir = tempfile::tempdir().unwrap();
        let pdf_path = dir.path().join("sample.PDF");
        fs::write(&pdf_path, minimal_two_page_pdf()).unwrap();
        assert!(is_pdf_path(Path::new("/tmp/doc.pdf")));

        let rows = read_pdf_metadata_rows(&pdf_path);
        assert!(rows.iter().any(|(k, v)| k == "PAGES" && v == "2"));
        assert!(rows.iter().any(|(k, v)| k == "PDF VERSION" && v == "1.4"));
        assert!(rows.iter().any(|(k, v)| k == "PAGE SIZE" && v == "200×100 pt"));

        let PdfRenderOutput::Rgba(p1) = render_pdf_page_rgba(&pdf_path, 1, 200).unwrap() else {
            panic!("expected RGBA output for page 1");
        };
        assert_eq!((p1.page, p1.page_count), (1, 2));
        assert_eq!((p1.tex_width, p1.tex_height), (200, 100));
        // Page 1 paints solid blue rectangle `(0, 0, 255, 255)`.
        assert_eq!(&p1.rgba[0..4], &[0, 0, 255, 255]);

        // Upscaling beyond PDF points (200x100 -> 800x400) must fill the full Retina bitmap,
        // NOT stay shrunk inside centered white margins.
        let PdfRenderOutput::Rgba(p1_hi) = render_pdf_page_rgba(&pdf_path, 1, 800).unwrap() else {
            panic!("expected high-DPI RGBA output for page 1");
        };
        assert_eq!((p1_hi.tex_width, p1_hi.tex_height), (800, 400));
        assert_eq!(&p1_hi.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&p1_hi.rgba[p1_hi.rgba.len() - 4..], &[0, 0, 255, 255]);

        let PdfRenderOutput::Rgba(p2) = render_pdf_page_rgba(&pdf_path, 2, 200).unwrap() else {
            panic!("expected RGBA output for page 2");
        };
        assert_eq!((p2.page, p2.page_count), (2, 2));
        // Page 2 has no content stream -> opaque white background.
        assert_eq!(&p2.rgba[0..4], &[255, 255, 255, 255]);
    }
}
