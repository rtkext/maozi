//! File preview loading, metadata inspection, search, and pure-Rust syntax highlighting.

pub mod handlers;
pub mod highlight;
pub mod loader;
pub mod metadata;
pub mod model;
pub mod search;
pub mod sha256;

pub use handlers::binary::format_hex_dump_text;
pub use highlight::{
    HighlightedSpan, LineHighlight, TokenKind, detect_language, highlight_line,
};
pub use loader::{
    read_pdf_page_from_source, read_pdf_page_with_limits, read_preview, read_preview_with_limits,
};
pub use metadata::read_metadata;
pub use model::{
    FileMetadata, MAX_PREVIEW_IMAGE_DIM, MAX_QUICKLOOK_IMAGE_DIM, MAX_QUICKLOOK_PDF_DIM,
    PreviewData, PreviewDirItem, PreviewLimits, SearchResult, guess_mime_for_path,
};
pub use search::{
    list_fzf_candidates, search_files, yazi_smart_matches, yazi_smart_tokens_match,
};

#[cfg(test)]
mod tests {
    use crate::{
        MAX_PREVIEW_IMAGE_DIM, PreviewData, read_metadata, read_preview,
        search::walk_search_name,
    };
    use maozi_platform::archive::{extract_archive, is_archive_path};
    use std::{
        fs,
        process::Command,
        sync::{Arc, atomic::AtomicU64},
    };

    #[tokio::test]
    async fn previews_directory_text_image_downscale_metadata_and_extract() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let txt = dir.join("hello.rs");
        fs::write(&txt, "fn main() {}\n").unwrap();
        fs::write(dir.join(".secret"), "hidden").unwrap();
        let bin = dir.join("raw.bin");
        fs::write(&bin, [0u8, 1, 2, 3, 255]).unwrap();

        let img_path = dir.join("big.png");
        let img = image::RgbaImage::from_pixel(1800, 900, image::Rgba([255, 0, 0, 255]));
        img.save(&img_path).unwrap();

        let seq = Arc::new(AtomicU64::new(1));

        match read_preview(dir.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
            .await
            .unwrap()
        {
            PreviewData::Directory { items, .. } => {
                assert!(!items.iter().any(|i| i.name == ".secret"));
                assert!(items.iter().any(|i| i.name == "hello.rs"));
            }
            other => panic!("expected directory preview, got {other:?}"),
        }

        match read_preview(txt.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
            .await
            .unwrap()
        {
            PreviewData::Text {
                language,
                content,
                lines,
                ..
            } => {
                assert_eq!(language, "rust");
                assert_eq!(lines, 1);
                assert_eq!(content, "fn main() {}\n");
            }
            other => panic!("expected text preview, got {other:?}"),
        }

        match read_preview(img_path.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
            .await
            .unwrap()
        {
            PreviewData::Image {
                orig_width,
                orig_height,
                tex_width,
                tex_height,
                ..
            } => {
                assert_eq!((orig_width, orig_height), (1800, 900));
                assert!(tex_width <= MAX_PREVIEW_IMAGE_DIM as usize);
                assert!(tex_height <= MAX_PREVIEW_IMAGE_DIM as usize);
            }
            other => panic!("expected image preview, got {other:?}"),
        }

        match read_preview(bin.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
            .await
            .unwrap()
        {
            PreviewData::Binary {
                total_bytes, bytes, ..
            } => {
                assert_eq!(total_bytes, 5);
                assert_eq!(bytes, vec![0, 1, 2, 3, 255]);
            }
            other => panic!("expected binary preview, got {other:?}"),
        }
        let hex = crate::format_hex_dump_text(&[0x00, 0x00, 0x42, 0x75, 0x64, 0x31, 0x00]);
        assert!(hex.starts_with("00000000   00 00 42 75 64 31 00"));
        assert!(hex.trim_end().ends_with("..Bud1."));

        let meta = read_metadata(txt.to_str().unwrap(), Some("-rw-r--r--")).unwrap();
        assert_eq!(meta.kind, "rs");
        assert_eq!(meta.perms, "rw-r--r--");
        assert!(meta.checksum.as_deref().is_some_and(|c| c.contains("...")));

        // Build a real .tar.gz archive and extract it in-place without opening Finder.
        let payload_dir = dir.join("bundle");
        fs::create_dir(&payload_dir).unwrap();
        fs::write(payload_dir.join("inside.txt"), "ok").unwrap();
        let tgz = dir.join("bundle.tar.gz");
        let tar_ok = Command::new("tar")
            .args([
                "-czf",
                tgz.to_str().unwrap(),
                "-C",
                dir.to_str().unwrap(),
                "bundle",
            ])
            .status()
            .unwrap()
            .success();
        assert!(tar_ok);
        assert!(is_archive_path(&tgz));
        fs::remove_dir_all(&payload_dir).unwrap();
        let extracted = extract_archive(&tgz).unwrap();
        assert!(extracted.join("inside.txt").is_file());

        let hits = walk_search_name(&dir, "hello", false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "hello.rs");

        // PreviewLimits enforces custom size caps (allowing 25M+ PNGs when configured above 24M).
        let img_len = fs::metadata(&img_path).unwrap().len();
        let tight = crate::PreviewLimits {
            max_image_bytes: img_len.saturating_sub(1),
            ..Default::default()
        };
        assert!(matches!(
            crate::read_preview_with_limits(
                img_path.to_str().unwrap(),
                false,
                1,
                Some(Arc::clone(&seq)),
                tight
            )
            .await
            .unwrap(),
            PreviewData::Binary { .. }
        ));
        let preview_limits = crate::PreviewLimits::for_preview();
        let generous = crate::PreviewLimits::for_quicklook(32);
        assert!(preview_limits.max_image_dim < generous.max_image_dim);
        assert!(generous.max_image_bytes > 25 * 1024 * 1024);
        match crate::read_preview_with_limits(
            img_path.to_str().unwrap(),
            false,
            1,
            Some(Arc::clone(&seq)),
            generous,
        )
        .await
        .unwrap()
        {
            PreviewData::Image { tex_width, .. } => {
                // 1800x900 fits inside MAX_QUICKLOOK_IMAGE_DIM (2400), preserving native Retina pixels.
                assert_eq!(tex_width, 1800);
            }
            other => panic!("expected quicklook image preview, got {other:?}"),
        }
        let huge_img_path = dir.join("huge.png");
        let huge_img = image::RgbaImage::from_pixel(2800, 1400, image::Rgba([0, 255, 0, 255]));
        huge_img.save(&huge_img_path).unwrap();
        match crate::read_preview_with_limits(
            huge_img_path.to_str().unwrap(),
            false,
            1,
            Some(Arc::clone(&seq)),
            generous,
        )
        .await
        .unwrap()
        {
            PreviewData::Image { tex_width, .. } => {
                assert_eq!(tex_width, crate::MAX_QUICKLOOK_IMAGE_DIM as usize);
            }
            other => panic!("expected downscaled quicklook image preview, got {other:?}"),
        }

        // Extended image metadata and HEIC/disk image MIME recognition.
        let img_meta = read_metadata(img_path.to_str().unwrap(), None).unwrap();
        assert!(
            img_meta
                .image_rows
                .iter()
                .any(|(k, v)| k == "DIMENSIONS" && v == "1800×900")
        );
        assert!(
            img_meta
                .image_rows
                .iter()
                .any(|(k, v)| k == "ASPECT RATIO" && v == "2:1")
        );
        assert_eq!(
            crate::guess_mime_for_path(std::path::Path::new("/tmp/pic.HEIC"), false),
            Some("image/heic")
        );
        assert_eq!(
            crate::guess_mime_for_path(std::path::Path::new("/tmp/raw.dng"), false),
            Some("image/x-adobe-dng")
        );
        assert_eq!(
            crate::guess_mime_for_path(std::path::Path::new("/tmp/app.dmg"), false),
            Some("application/x-apple-diskimage")
        );

        // SVG vector preview + metadata
        let svg_path = dir.join("vector.svg");
        fs::write(
            &svg_path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120" viewBox="0 0 240 120"><rect width="240" height="120" fill="#1e293b"/></svg>"##,
        )
        .unwrap();
        let svg_meta = read_metadata(svg_path.to_str().unwrap(), None).unwrap();
        assert!(svg_meta.image_rows.iter().any(|(k, v)| k == "DIMENSIONS" && v == "240×120"));
        if let Ok(PreviewData::Image {
            mime,
            orig_width,
            orig_height,
            rgba,
            ..
        }) = read_preview(svg_path.to_str().unwrap(), false, 1, Some(Arc::clone(&seq))).await
        {
            assert_eq!(mime, "image/svg+xml");
            assert_eq!((orig_width, orig_height), (240, 120));
            assert!(!rgba.is_empty());
        }

        // MOV video first-frame preview + metadata when ffmpeg is available
        let mov_path = dir.join("sample.mov");
        if Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=320x180:d=0.2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                mov_path.to_str().unwrap(),
            ])
            .status()
            .is_ok_and(|s| s.success())
        {
            let mov_meta = read_metadata(mov_path.to_str().unwrap(), None).unwrap();
            assert!(mov_meta.video_rows.iter().any(|(k, v)| k == "DIMENSIONS" && v == "320×180"));
            match read_preview(mov_path.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
                .await
                .unwrap()
            {
                PreviewData::Video {
                    mime,
                    orig_width,
                    orig_height,
                    tex_width,
                    tex_height,
                    rgba,
                    ..
                } => {
                    assert_eq!(mime, "video/quicktime");
                    assert_eq!((orig_width, orig_height), (320, 180));
                    assert_eq!((tex_width, tex_height), (320, 180));
                    assert!(!rgba.is_empty());
                }
                other => panic!("expected video preview, got {other:?}"),
            }
        }

        // PDF preview + page navigation + metadata (on macOS CoreGraphics or pdftoppm)
        let pdf_path = dir.join("sample.pdf");
        let pdf_bytes = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>\nendobj\n4 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000123 00000 n \n0000000192 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n261\n%%EOF\n";
        fs::write(&pdf_path, pdf_bytes).unwrap();
        if cfg!(target_os = "macos") {
            let pdf_meta = read_metadata(pdf_path.to_str().unwrap(), None).unwrap();
            assert!(pdf_meta.document_rows.iter().any(|(k, v)| k == "PAGES" && v == "2"));
            match read_preview(pdf_path.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
                .await
                .unwrap()
            {
                PreviewData::Pdf {
                    page, page_count, ..
                } => assert_eq!((page, page_count), (1, 2)),
                other => panic!("expected PDF page 1 preview, got {other:?}"),
            }
            match crate::read_pdf_page_with_limits(
                pdf_path.to_str().unwrap(),
                2,
                1,
                Some(Arc::clone(&seq)),
                generous,
            )
            .await
            .unwrap()
            {
                PreviewData::Pdf {
                    page, page_count, ..
                } => assert_eq!((page, page_count), (2, 2)),
                other => panic!("expected PDF page 2 preview, got {other:?}"),
            }
        }

        // Office RTF/DOCX preview + metadata extraction
        let rtf_path = dir.join("brief.rtf");
        fs::write(
            &rtf_path,
            r#"{\rtf1\ansi\deff0 {\fonttbl {\f0 Helvetica;}}\f0\fs24 Office Summary Line\par Detail row}"#,
        )
        .unwrap();
        if cfg!(target_os = "macos") {
            let rtf_meta = read_metadata(rtf_path.to_str().unwrap(), None).unwrap();
            assert!(
                rtf_meta
                    .document_rows
                    .iter()
                    .any(|(k, v)| k == "DOCUMENT" && v.contains("RTF"))
            );
            match read_preview(rtf_path.to_str().unwrap(), false, 1, Some(Arc::clone(&seq)))
                .await
                .unwrap()
            {
                PreviewData::Pdf { page_count, .. } => assert_eq!(page_count, 1),
                PreviewData::Document {
                    format, content, ..
                } => {
                    assert_eq!(format, "RTF");
                    assert!(content.contains("Office Summary Line"));
                }
                other => panic!("expected Office PDF/Document preview, got {other:?}"),
            }
        }
    }
}
