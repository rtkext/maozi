//! Built-in demo workspace generator showcasing supported file formats and previews.

use anyhow::{Context, Result};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use std::{
    env, fs,
    io::Cursor,
    path::{Path, PathBuf},
};

const DEMO_MARKER: &str = ".maozi-demo";

/// Returns the default temporary directory used by `maozi --demo`.
pub(crate) fn default_demo_dir() -> PathBuf {
    env::temp_dir().join("maozi-demo")
}

/// Populates `root` with a self-contained showcase file tree (documents, media, code, archives, binary).
pub(crate) fn generate_demo_tree(root: &Path) -> Result<PathBuf> {
    if root.exists() {
        let is_default = root == default_demo_dir();
        if is_default || root.join(DEMO_MARKER).is_file() {
            fs::remove_dir_all(root)
                .with_context(|| format!("Failed to reset demo directory {}", root.display()))?;
        }
    }
    fs::create_dir_all(root)
        .with_context(|| format!("Failed to create demo directory {}", root.display()))?;
    fs::write(root.join(DEMO_MARKER), "maozi demo workspace\n")?;

    for sub in [
        "src",
        "docs",
        "media",
        "config",
        "archives",
        "binaries",
        "empty-folder",
    ] {
        fs::create_dir_all(root.join(sub))?;
    }

    write_text_files(root)?;
    write_media_files(root)?;
    write_document_files(root)?;
    write_archive_and_binary_files(root)?;

    let link_target = Path::new("01_Overview.md");
    let link_path = root.join("README-link.md");
    let _ = maozi_platform::symlink_path(link_target, &link_path);

    Ok(root.to_path_buf())
}

fn write_text_files(root: &Path) -> Result<()> {
    fs::write(
        root.join("01_Overview.md"),
        "\
# Maozi Demo Workspace

This generated file tree demonstrates Maozi's native previews, metadata inspector, and Quick Look.

## Included Formats
- **Code & Config**: `src/main.rs`, `src/analyzer.py`, `src/dashboard.tsx`, `config/*`
- **Documents**: `docs/architecture-brief.pdf` (2 pages), `docs/project-proposal.docx`, `docs/meeting-notes.rtf`
- **Media**: `media/aurora-gradient.png`, `media/sunset-landscape.jpg`, `media/architecture.svg`
- **Archives & Binary**: `archives/release-bundle.zip`, `binaries/firmware-sample.bin`

## Useful Shortcuts
- `Space` / `Shift+Space`: Toggle Quick Look
- `Cmd+\\` / `Cmd+Shift+\\`: Split panes
- `/`: Real-time filter, `S`: Deep search
- `z` / `.`: Toggle hidden files
",
    )?;

    fs::write(
        root.join(".env.example"),
        "\
# Optional Maozi overrides
MAOZI_CONFIG_HOME=~/.config/maozi
MAOZI_TOOL_FFMPEG=/opt/homebrew/bin/ffmpeg
",
    )?;

    fs::write(
        root.join("src/main.rs"),
        "\
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct PreviewMetrics {
    pub rendered_pages: usize,
    pub cache_hits: u64,
}

pub fn summarize_extensions(paths: &[&str]) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for path in paths {
        if let Some((_, ext)) = path.rsplit_once('.') {
            *counts.entry(ext).or_insert(0) += 1;
        }
    }
    counts
}

fn main() {
    let summary = summarize_extensions(&[\"brief.pdf\", \"hero.png\", \"bundle.zip\"]);
    println!(\"Maozi preview demo: {summary:?}\");
}
",
    )?;

    fs::write(
        root.join("src/analyzer.py"),
        "\
from dataclasses import dataclass
from pathlib import Path


@dataclass
class EntryStats:
    name: str
    bytes_size: int


def collect_top_entries(root: Path, limit: int = 5) -> list[EntryStats]:
    items = [
        EntryStats(name=p.name, bytes_size=p.stat().st_size)
        for p in root.iterdir()
        if p.is_file()
    ]
    return sorted(items, key=lambda item: item.bytes_size, reverse=True)[:limit]
",
    )?;

    fs::write(
        root.join("src/dashboard.tsx"),
        "\
export interface PaneStatus {
  tabTitle: string;
  selectedCount: number;
  previewKind: \"pdf\" | \"image\" | \"text\" | \"archive\";
}

export function formatPaneBadge(status: PaneStatus): string {
  return `${status.tabTitle} (${status.selectedCount} selected · ${status.previewKind})`;
}
",
    )?;

    fs::write(
        root.join("config/maozi.toml"),
        "\
[tools]
# Override any external binary path when needed:
# ffmpeg = \"/opt/homebrew/bin/ffmpeg\"

[ui]
toolbar_style = \"icons_and_text\"
show_hidden = false
",
    )?;

    fs::write(
        root.join("config/manifest.json"),
        "\
{
  \"name\": \"maozi-demo\",
  \"version\": \"0.1.0\",
  \"features\": [\"quicklook\", \"split-pane\", \"yazi-bridge\", \"undo-trash\"],
  \"supported_os\": [\"macos\", \"linux\", \"windows\"]
}
",
    )?;

    fs::write(
        root.join("config/pipeline.yaml"),
        "\
name: maozi-preview-pipeline
stages:
  - mime-sniff
  - metadata-extract
  - quicklook-render
cache:
  max_entries: 64
",
    )?;

    fs::write(
        root.join("config/metrics.csv"),
        "\
format,handler,avg_render_ms,native_fallback
pdf,CoreGraphics / pdftoppm,14,yes
docx,OOXML / LibreOffice,8,yes
zip,zip_reader / unzip,3,yes
png,image crate,5,yes
",
    )?;

    Ok(())
}

fn write_media_files(root: &Path) -> Result<()> {
    let mut png_img = RgbaImage::new(320, 200);
    for (x, y, pixel) in png_img.enumerate_pixels_mut() {
        let fx = x as f32 / 319.0;
        let fy = y as f32 / 199.0;
        let card = (44..276).contains(&x) && (36..164).contains(&y);
        let border = card && !(48..272).contains(&x) || card && !(40..160).contains(&y);
        *pixel = if border {
            Rgba([244, 212, 130, 255])
        } else if card {
            Rgba([
                (38.0 + 48.0 * fx) as u8,
                (52.0 + 96.0 * (1.0 - fy)) as u8,
                (128.0 + 90.0 * fx) as u8,
                255,
            ])
        } else {
            Rgba([
                (16.0 + 36.0 * fx) as u8,
                (18.0 + 34.0 * fy) as u8,
                (38.0 + 54.0 * (1.0 - fx)) as u8,
                255,
            ])
        };
    }
    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(png_img)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .context("Failed to encode demo PNG")?;
    fs::write(root.join("media/aurora-gradient.png"), png_bytes)?;

    let mut jpg_img = RgbImage::new(320, 200);
    for (x, y, pixel) in jpg_img.enumerate_pixels_mut() {
        let fx = x as f32 / 319.0;
        let fy = y as f32 / 199.0;
        let horizon = 122 + ((fx * 8.0).sin() * 12.0) as u32;
        *pixel = if y < horizon {
            Rgb([
                (235.0 - 110.0 * fy) as u8,
                (120.0 - 45.0 * fy + 40.0 * fx) as u8,
                (155.0 + 60.0 * (1.0 - fy)) as u8,
            ])
        } else {
            Rgb([
                (24.0 + 35.0 * fx) as u8,
                (40.0 + 40.0 * (1.0 - fy)) as u8,
                (68.0 + 40.0 * fy) as u8,
            ])
        };
    }
    let mut jpg_bytes = Vec::new();
    DynamicImage::ImageRgb8(jpg_img)
        .write_to(&mut Cursor::new(&mut jpg_bytes), ImageFormat::Jpeg)
        .context("Failed to encode demo JPEG")?;
    fs::write(root.join("media/sunset-landscape.jpg"), jpg_bytes)?;

    fs::write(
        root.join("media/architecture.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="320" viewBox="0 0 640 320">
  <rect width="640" height="320" rx="18" fill="#131520"/>
  <rect x="44" y="44" width="552" height="64" rx="12" fill="#23283d" stroke="#7aa2f7" stroke-width="2"/>
  <text x="320" y="83" fill="#e6edf3" font-family="sans-serif" font-size="22" text-anchor="middle">Maozi Desktop GUI (egui / eframe)</text>
  <rect x="44" y="150" width="168" height="110" rx="12" fill="#1b2234" stroke="#9ece6a" stroke-width="2"/>
  <text x="128" y="210" fill="#c0caf5" font-family="sans-serif" font-size="16" text-anchor="middle">maozi-yazi</text>
  <rect x="236" y="150" width="168" height="110" rx="12" fill="#1b2234" stroke="#bb9af7" stroke-width="2"/>
  <text x="320" y="210" fill="#c0caf5" font-family="sans-serif" font-size="16" text-anchor="middle">maozi-preview</text>
  <rect x="428" y="150" width="168" height="110" rx="12" fill="#1b2234" stroke="#f7768e" stroke-width="2"/>
  <text x="512" y="210" fill="#c0caf5" font-family="sans-serif" font-size="16" text-anchor="middle">maozi-platform</text>
</svg>
"##,
    )?;

    Ok(())
}

fn write_document_files(root: &Path) -> Result<()> {
    fs::write(root.join("docs/architecture-brief.pdf"), build_demo_pdf())?;

    fs::write(
        root.join("docs/meeting-notes.rtf"),
        "\
{\\rtf1\\ansi\\deff0\n\
{\\b Maozi Demo - Release Checklist}\\par\n\
\\par\n\
1. Verify Miller 3-column layout and Split Pane navigation.\\par\n\
2. Test Quick Look on PDF, DOCX, PNG, SVG, ZIP, and binary files.\\par\n\
3. Confirm OS Trash delete and Cmd+Z undo restore.\\par\n\
}\n",
    )?;

    fs::write(
        root.join("docs/notes.txt"),
        "Maozi Demo Notes\n================\n\nPlain UTF-8 text preview with line numbers and metadata inspection.\n",
    )?;

    let docx_bytes = build_store_zip(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#,
        ),
        (
            "_rels/.rels",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
        ),
        (
            "word/document.xml",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Maozi Project Proposal (DOCX Demo)</w:t></w:r></w:p>
    <w:p><w:r><w:t>Native desktop file manager powered by Yazi, Rust, and egui.</w:t></w:r></w:p>
    <w:p><w:r><w:t>Supports pure-Rust OOXML text extraction and LibreOffice page rendering.</w:t></w:r></w:p>
  </w:body>
</w:document>"#,
        ),
    ]);
    fs::write(root.join("docs/project-proposal.docx"), docx_bytes)?;

    Ok(())
}

fn write_archive_and_binary_files(root: &Path) -> Result<()> {
    let zip_bytes = build_store_zip(&[
        ("README.txt", b"Bundle manifest for Maozi demo archive.\n"),
        (
            "scripts/hello.sh",
            b"#!/bin/sh\necho \"Hello from Maozi release-bundle.zip\"\n",
        ),
        (
            "config/app.toml",
            b"name = \"maozi\"\nversion = \"0.1.0\"\n",
        ),
    ]);
    fs::write(root.join("archives/release-bundle.zip"), zip_bytes)?;

    let mut bin = Vec::new();
    bin.extend_from_slice(b"MAOZI_BIN\x00\x01\x02\x03\x04\x05\x06");
    bin.extend_from_slice(&[0x00; 32]);
    bin.extend_from_slice(b"SECTION_TEXT: Sample binary header for Quick Look hex dump viewer.");
    bin.extend_from_slice(&[0xff, 0xfe, 0x4d, 0x00, 0x61, 0x00, 0x6f, 0x00, 0x7a, 0x00, 0x69, 0x00]);
    for i in 0..192u8 {
        bin.push(i.wrapping_mul(13).wrapping_add(7));
    }
    fs::write(root.join("binaries/firmware-sample.bin"), bin)?;

    Ok(())
}

fn build_demo_pdf() -> Vec<u8> {
    let page1_stream = b"BT\n/F1 22 Tf\n56 720 Td\n(Maozi Demo PDF - Page 1) Tj\n0 -34 Td\n/F1 12 Tf\n(Generated cleanly in pure Rust for PDF rasterizer and page navigation demos.) Tj\n0 -22 Td\n(Scroll or press PageDown / Space in Quick Look to inspect Page 2.) Tj\nET\n";
    let page2_stream = b"BT\n/F1 22 Tf\n56 720 Td\n(Maozi Demo PDF - Page 2) Tj\n0 -34 Td\n/F1 12 Tf\n(Multi-page verification: CoreGraphics on macOS and pdftoppm fallback elsewhere.) Tj\nET\n";

    let objs: Vec<Vec<u8>> = vec![
        b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        b"2 0 obj\n<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>\nendobj\n".to_vec(),
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 7 0 R >> >> /Contents 4 0 R >>\nendobj\n".to_vec(),
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            page1_stream.len(),
            String::from_utf8_lossy(page1_stream)
        )
        .into_bytes(),
        b"5 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 7 0 R >> >> /Contents 6 0 R >>\nendobj\n".to_vec(),
        format!(
            "6 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            page2_stream.len(),
            String::from_utf8_lossy(page2_stream)
        )
        .into_bytes(),
        b"7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec(),
    ];

    let mut out = Vec::from(b"%PDF-1.4\n".as_slice());
    let mut offsets = Vec::with_capacity(objs.len());
    for obj in objs {
        offsets.push(out.len());
        out.extend_from_slice(&obj);
    }
    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
        )
        .as_bytes(),
    );
    out
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn build_store_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for &(name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = data.len() as u32;
        let offset = out.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // Store
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // Store
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);

    // End of central directory
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::generate_demo_tree;
    use maozi_platform::{
        OfficePreviewContent, extract_office_preview, read_pdf_doc_info, zip_reader::list_zip_entries,
    };
    use std::{env, fs};

    #[test]
    fn generates_valid_demo_tree_across_all_supported_formats() {
        let base = env::temp_dir().join(format!("maozi-demo-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("demo");
        let created = generate_demo_tree(&root).unwrap();
        assert_eq!(created, root);

        assert!(root.join("01_Overview.md").is_file());
        assert!(root.join(".env.example").is_file());
        assert!(root.join("src/main.rs").is_file());
        assert!(root.join("empty-folder").is_dir());

        let png = fs::read(root.join("media/aurora-gradient.png")).unwrap();
        assert_eq!(image::load_from_memory(&png).unwrap().width(), 320);

        let jpg = fs::read(root.join("media/sunset-landscape.jpg")).unwrap();
        assert_eq!(image::load_from_memory(&jpg).unwrap().height(), 200);

        let pdf = root.join("docs/architecture-brief.pdf");
        let pdf_bytes = fs::read(&pdf).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        if let Some(info) = read_pdf_doc_info(&pdf) {
            assert_eq!(info.page_count, 2);
        }

        match extract_office_preview(&root.join("docs/project-proposal.docx"), 128 * 1024, 1024)
            .unwrap()
        {
            OfficePreviewContent::Text { content, .. } => {
                assert!(content.contains("Maozi Project Proposal"));
            }
            OfficePreviewContent::PdfBytes { pdf_bytes } => {
                assert!(pdf_bytes.starts_with(b"%PDF-"));
            }
            OfficePreviewContent::ThumbnailPng { png_bytes, .. } => {
                assert!(!png_bytes.is_empty());
            }
        }

        let (zip_entries, truncated) =
            list_zip_entries(&root.join("archives/release-bundle.zip"), 64).unwrap();
        assert!(!truncated);
        assert!(zip_entries.iter().any(|e| e == "README.txt"));
        assert!(zip_entries.iter().any(|e| e == "scripts/hello.sh"));

        let _ = fs::remove_dir_all(&base);
    }
}
