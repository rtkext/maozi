//! Office document detection, text/table extraction, visual thumbnailing, and metadata helpers.

use std::{fs, path::Path, process::Stdio};

/// Supported Office & iWork document extensions.
pub fn is_office_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "doc"
                    | "docx"
                    | "rtf"
                    | "odt"
                    | "xls"
                    | "xlsx"
                    | "ods"
                    | "ppt"
                    | "pptx"
                    | "odp"
                    | "pages"
                    | "numbers"
                    | "key"
            )
        })
}

/// Human-friendly label and MIME type for Office formats.
pub fn office_format_label(path: &Path) -> Option<(&'static str, &'static str)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let info = match ext.as_str() {
        "doc" => ("DOC", "application/msword"),
        "docx" => (
            "DOCX",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        "rtf" => ("RTF", "application/rtf"),
        "odt" => ("ODT", "application/vnd.oasis.opendocument.text"),
        "xls" => ("XLS", "application/vnd.ms-excel"),
        "xlsx" => (
            "XLSX",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        "ods" => ("ODS", "application/vnd.oasis.opendocument.spreadsheet"),
        "ppt" => ("PPT", "application/vnd.ms-powerpoint"),
        "pptx" => (
            "PPTX",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        "odp" => ("ODP", "application/vnd.oasis.opendocument.presentation"),
        "pages" => ("Pages", "application/vnd.apple.pages"),
        "numbers" => ("Numbers", "application/vnd.apple.numbers"),
        "key" => ("Keynote", "application/vnd.apple.keynote"),
        _ => return None,
    };
    Some(info)
}

/// Decoded Office preview payload: extracted readable text/tables or rasterized thumbnail PNG.
#[derive(Debug)]
pub enum OfficePreviewContent {
    Text {
        format_label: String,
        content: String,
    },
    ThumbnailPng {
        mime: String,
        png_bytes: Vec<u8>,
    },
}

/// Extracts readable text (`textutil` / OOXML / ODF) or falls back to `qlmanage -t` cover thumbnail.
pub fn extract_office_preview(
    path: &Path,
    max_bytes: usize,
    max_dim: u32,
) -> Option<OfficePreviewContent> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)?;
    let (label, mime) = office_format_label(path)?;

    match ext.as_str() {
        "doc" | "docx" | "rtf" | "odt" => {
            #[cfg(target_os = "macos")]
            if let Some(txt) = extract_with_textutil(path, max_bytes)
                && !txt.trim().is_empty()
            {
                return Some(OfficePreviewContent::Text {
                    format_label: label.to_owned(),
                    content: txt,
                });
            }
            if ext == "docx"
                && let Some(xml) = unzip_member_utf8(path, "word/document.xml")
            {
                let txt = extract_docx_xml_text(&xml, max_bytes);
                if !txt.trim().is_empty() {
                    return Some(OfficePreviewContent::Text {
                        format_label: label.to_owned(),
                        content: txt,
                    });
                }
            } else if ext == "odt"
                && let Some(xml) = unzip_member_utf8(path, "content.xml")
            {
                let txt = extract_xml_paragraphs(&xml, max_bytes);
                if !txt.trim().is_empty() {
                    return Some(OfficePreviewContent::Text {
                        format_label: label.to_owned(),
                        content: txt,
                    });
                }
            }
        }
        "xlsx" => {
            if let Some(txt) = extract_xlsx_text(path, max_bytes)
                && !txt.trim().is_empty()
            {
                return Some(OfficePreviewContent::Text {
                    format_label: label.to_owned(),
                    content: txt,
                });
            }
        }
        "pptx" => {
            if let Some(txt) = extract_pptx_text(path, max_bytes)
                && !txt.trim().is_empty()
            {
                return Some(OfficePreviewContent::Text {
                    format_label: label.to_owned(),
                    content: txt,
                });
            }
        }
        "ods" | "odp" => {
            if let Some(xml) = unzip_member_utf8(path, "content.xml") {
                let txt = extract_xml_paragraphs(&xml, max_bytes);
                if !txt.trim().is_empty() {
                    return Some(OfficePreviewContent::Text {
                        format_label: label.to_owned(),
                        content: txt,
                    });
                }
            }
        }
        _ => {}
    }

    #[cfg(target_os = "macos")]
    if let Some(png_bytes) = qlmanage_office_thumbnail(path, max_dim) {
        return Some(OfficePreviewContent::ThumbnailPng {
            mime: mime.to_owned(),
            png_bytes,
        });
    }

    let _ = (mime, max_dim);
    None
}

/// Reads structured `DOCUMENT` metadata rows for Office/OOXML/iWork files.
pub fn read_office_metadata_rows(path: &Path) -> Vec<(String, String)> {
    let Some((label, _)) = office_format_label(path) else {
        return Vec::new();
    };
    let mut rows = vec![("DOCUMENT".to_owned(), format!("{label} Document"))];
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
        if let Some(core) = unzip_member_utf8(path, "docProps/core.xml") {
            if let Some(creator) = extract_xml_tag_value(&core, "dc:creator") {
                rows.push(("AUTHOR".to_owned(), creator));
            }
            if let Some(title) = extract_xml_tag_value(&core, "dc:title") {
                rows.push(("TITLE".to_owned(), title));
            }
        }
        if let Some(app) = unzip_member_utf8(path, "docProps/app.xml") {
            if let Some(pages) = extract_xml_tag_value(&app, "Pages") {
                rows.push(("PAGES".to_owned(), pages));
            }
            if let Some(slides) = extract_xml_tag_value(&app, "Slides") {
                rows.push(("SLIDES".to_owned(), slides));
            }
            if let Some(words) = extract_xml_tag_value(&app, "Words") {
                rows.push(("WORDS".to_owned(), words));
            }
        }
    }
    rows
}

#[cfg(target_os = "macos")]
fn extract_with_textutil(path: &Path, max_bytes: usize) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/textutil")
        .args(["-convert", "txt", "-stdout"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    truncate_utf8_boundary(&mut s, max_bytes);
    Some(s)
}

#[cfg(target_os = "macos")]
fn qlmanage_office_thumbnail(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    let dir = tempfile::tempdir().ok()?;
    let status = std::process::Command::new("qlmanage")
        .arg("-t")
        .arg("-s")
        .arg(max_dim.max(64).to_string())
        .arg("-o")
        .arg(dir.path())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    for entry in fs::read_dir(dir.path()).ok()?.flatten() {
        if entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            return fs::read(entry.path()).ok();
        }
    }
    None
}

fn unzip_list_members(path: &Path) -> Vec<String> {
    let Ok(out) = std::process::Command::new("unzip")
        .arg("-Z1")
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn unzip_member_utf8(path: &Path, member: &str) -> Option<String> {
    let out = std::process::Command::new("unzip")
        .arg("-p")
        .arg(path)
        .arg(member)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn truncate_utf8_boundary(s: &mut String, max_bytes: usize) {
    if s.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
}

fn decode_xml_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let replacement = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = replacement {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Extracts paragraphs cleanly from WordprocessingML (`word/document.xml`).
pub fn extract_docx_xml_text(xml: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() && out.len() < max_bytes {
        if bytes[i] == b'<' {
            let Some(rel_end) = xml[i..].find('>') else {
                break;
            };
            let tag = &xml[i + 1..i + rel_end];
            let tag_name = tag.split_whitespace().next().unwrap_or("");
            match tag_name {
                "/w:p" | "/w:tr" | "w:br" | "w:br/" => {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                "w:tab" | "w:tab/" | "/w:tc" => out.push('\t'),
                _ => {}
            }
            i += rel_end + 1;
        } else {
            let next_lt = xml[i..].find('<').map_or(xml.len(), |r| i + r);
            out.push_str(&decode_xml_entities(&xml[i..next_lt]));
            i = next_lt;
        }
    }
    truncate_utf8_boundary(&mut out, max_bytes);
    out.trim_end().to_owned()
}

/// Extracts paragraph text from OpenDocument XML (`content.xml`).
pub fn extract_xml_paragraphs(xml: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() && out.len() < max_bytes {
        if bytes[i] == b'<' {
            let Some(rel_end) = xml[i..].find('>') else {
                break;
            };
            let tag = &xml[i + 1..i + rel_end];
            let tag_name = tag.split_whitespace().next().unwrap_or("");
            if matches!(
                tag_name,
                "/text:p" | "/text:h" | "/table:table-row" | "text:line-break" | "text:line-break/"
            ) && !out.is_empty()
                && !out.ends_with('\n')
            {
                out.push('\n');
            } else if matches!(tag_name, "/table:table-cell" | "text:tab" | "text:tab/") {
                out.push('\t');
            }
            i += rel_end + 1;
        } else {
            let next_lt = xml[i..].find('<').map_or(xml.len(), |r| i + r);
            out.push_str(&decode_xml_entities(&xml[i..next_lt]));
            i = next_lt;
        }
    }
    truncate_utf8_boundary(&mut out, max_bytes);
    out.trim_end().to_owned()
}

fn extract_xlsx_shared_strings(xml: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut pos = 0usize;
    while let Some(si_rel) = xml[pos..].find("<si") {
        let si_start = pos + si_rel;
        let Some(gt_rel) = xml[si_start..].find('>') else {
            break;
        };
        let body_start = si_start + gt_rel + 1;
        let Some(end_rel) = xml[body_start..].find("</si>") else {
            break;
        };
        let si_body = &xml[body_start..body_start + end_rel];
        let mut cell_text = String::new();
        let mut t_pos = 0usize;
        while let Some(t_rel) = si_body[t_pos..].find("<t") {
            let t_start = t_pos + t_rel;
            let Some(t_gt) = si_body[t_start..].find('>') else {
                break;
            };
            let content_start = t_start + t_gt + 1;
            if si_body[t_start..content_start].ends_with("/>") {
                t_pos = content_start;
                continue;
            }
            let Some(t_end_rel) = si_body[content_start..].find("</t>") else {
                break;
            };
            cell_text.push_str(&decode_xml_entities(
                &si_body[content_start..content_start + t_end_rel],
            ));
            t_pos = content_start + t_end_rel + 4;
        }
        strings.push(cell_text);
        pos = body_start + end_rel + 5;
    }
    strings
}

/// Parses an `.xlsx` worksheet XML into tabular text rows using `shared_strings`.
pub fn extract_xlsx_sheet_rows(xml: &str, shared_strings: &[String], max_rows: usize) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    let mut rows_emitted = 0usize;

    while rows_emitted < max_rows
        && let Some(row_rel) = xml[pos..].find("<row")
    {
        let row_start = pos + row_rel;
        let Some(gt_rel) = xml[row_start..].find('>') else {
            break;
        };
        let body_start = row_start + gt_rel + 1;
        let Some(row_end_rel) = xml[body_start..].find("</row>") else {
            break;
        };
        let row_body = &xml[body_start..body_start + row_end_rel];
        pos = body_start + row_end_rel + 6;

        let mut cols = Vec::new();
        let mut c_pos = 0usize;
        while let Some(c_rel) = row_body[c_pos..].find("<c") {
            let c_start = c_pos + c_rel;
            let Some(c_gt) = row_body[c_start..].find('>') else {
                break;
            };
            let c_hdr = &row_body[c_start..c_start + c_gt + 1];
            let cell_body_start = c_start + c_gt + 1;
            if c_hdr.ends_with("/>") {
                c_pos = cell_body_start;
                continue;
            }
            let Some(c_end_rel) = row_body[cell_body_start..].find("</c>") else {
                break;
            };
            let c_body = &row_body[cell_body_start..cell_body_start + c_end_rel];
            c_pos = cell_body_start + c_end_rel + 4;

            let is_shared = c_hdr.contains("t=\"s\"");
            let is_inline = c_hdr.contains("t=\"inlineStr\"");
            let val = if is_inline {
                extract_xml_paragraphs(c_body, 1024)
            } else if let Some(raw_v) = extract_xml_tag_value(c_body, "v") {
                if is_shared {
                    raw_v
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|idx| shared_strings.get(idx).cloned())
                        .unwrap_or(raw_v)
                } else {
                    raw_v
                }
            } else {
                String::new()
            };
            cols.push(val);
        }
        if cols.iter().any(|c| !c.trim().is_empty()) {
            out.push_str(&cols.join(" | "));
            out.push('\n');
            rows_emitted += 1;
        }
    }
    out.trim_end().to_owned()
}

fn extract_xlsx_text(path: &Path, max_bytes: usize) -> Option<String> {
    let members = unzip_list_members(path);
    let mut sheets: Vec<(u32, String)> = members
        .into_iter()
        .filter(|m| m.starts_with("xl/worksheets/sheet") && m.ends_with(".xml"))
        .map(|m| {
            let num = m
                .trim_start_matches("xl/worksheets/sheet")
                .trim_end_matches(".xml")
                .parse::<u32>()
                .unwrap_or(9999);
            (num, m)
        })
        .collect();
    if sheets.is_empty() {
        return None;
    }
    sheets.sort_by_key(|(n, _)| *n);

    let shared = unzip_member_utf8(path, "xl/sharedStrings.xml")
        .map(|xml| extract_xlsx_shared_strings(&xml))
        .unwrap_or_default();

    let mut out = String::new();
    for (idx, (_, sheet_path)) in sheets.iter().enumerate() {
        if out.len() >= max_bytes {
            break;
        }
        let Some(sheet_xml) = unzip_member_utf8(path, sheet_path) else {
            continue;
        };
        let rows = extract_xlsx_sheet_rows(&sheet_xml, &shared, 400);
        if !rows.is_empty() {
            if idx > 0 {
                out.push_str("\n\n");
            }
            out.push_str(&format!("=== Sheet {} ===\n{rows}", idx + 1));
        }
    }
    truncate_utf8_boundary(&mut out, max_bytes);
    (!out.is_empty()).then_some(out)
}

/// Extracts DrawingML text runs from a PowerPoint `slideN.xml`.
pub fn extract_pptx_slide_text(xml: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() && out.len() < max_bytes {
        if bytes[i] == b'<' {
            let Some(rel_end) = xml[i..].find('>') else {
                break;
            };
            let tag_name = xml[i + 1..i + rel_end]
                .split_whitespace()
                .next()
                .unwrap_or("");
            if matches!(tag_name, "/a:p" | "a:br" | "a:br/")
                && !out.is_empty()
                && !out.ends_with('\n')
            {
                out.push('\n');
            }
            i += rel_end + 1;
        } else {
            let next_lt = xml[i..].find('<').map_or(xml.len(), |r| i + r);
            out.push_str(&decode_xml_entities(&xml[i..next_lt]));
            i = next_lt;
        }
    }
    truncate_utf8_boundary(&mut out, max_bytes);
    out.trim().to_owned()
}

fn extract_pptx_text(path: &Path, max_bytes: usize) -> Option<String> {
    let members = unzip_list_members(path);
    let mut slides: Vec<(u32, String)> = members
        .into_iter()
        .filter(|m| m.starts_with("ppt/slides/slide") && m.ends_with(".xml"))
        .map(|m| {
            let num = m
                .trim_start_matches("ppt/slides/slide")
                .trim_end_matches(".xml")
                .parse::<u32>()
                .unwrap_or(9999);
            (num, m)
        })
        .collect();
    if slides.is_empty() {
        return None;
    }
    slides.sort_by_key(|(n, _)| *n);

    let mut out = String::new();
    for (num, slide_path) in &slides {
        if out.len() >= max_bytes {
            break;
        }
        let Some(slide_xml) = unzip_member_utf8(path, slide_path) else {
            continue;
        };
        let body = extract_pptx_slide_text(&slide_xml, max_bytes.saturating_sub(out.len()));
        if !body.is_empty() {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&format!("--- Slide {num} ---\n{body}"));
        }
    }
    truncate_utf8_boundary(&mut out, max_bytes);
    (!out.is_empty()).then_some(out)
}

fn extract_xml_tag_value(xml: &str, tag: &str) -> Option<String> {
    let open_prefix = format!("<{tag}");
    let start_rel = xml.find(&open_prefix)?;
    let rest = &xml[start_rel + open_prefix.len()..];
    let gt = rest.find('>')?;
    if rest[..gt].ends_with('/') {
        return None;
    }
    let body = &rest[gt + 1..];
    let close_tag = format!("</{tag}>");
    let end_rel = body.find(&close_tag)?;
    let decoded = decode_xml_entities(body[..end_rel].trim());
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OfficePreviewContent, extract_docx_xml_text, extract_office_preview,
        extract_pptx_slide_text, extract_xlsx_shared_strings, extract_xlsx_sheet_rows,
        is_office_path,
    };
    use std::{fs, path::Path};

    #[test]
    fn parses_office_xml_formats_and_extracts_rtf_via_platform() {
        assert!(is_office_path(Path::new("/tmp/Report.DOCX")));
        assert!(is_office_path(Path::new("/tmp/Budget.xlsx")));
        assert!(is_office_path(Path::new("/tmp/Deck.pptx")));
        assert!(is_office_path(Path::new("/tmp/Notes.rtf")));
        assert!(!is_office_path(Path::new("/tmp/data.csv")));

        let docx_xml = r#"<w:document><w:body><w:p><w:r><w:t>Hello &amp; Welcome</w:t></w:r></w:p><w:p><w:r><w:t>Second line</w:t></w:r></w:p></w:body></w:document>"#;
        assert_eq!(
            extract_docx_xml_text(docx_xml, 4096),
            "Hello & Welcome\nSecond line"
        );

        let shared_xml = r#"<sst><si><t>Name</t></si><si><t>Score</t></si></sst>"#;
        let shared = extract_xlsx_shared_strings(shared_xml);
        let sheet_xml = r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Alice</t></is></c><c r="B2"><v>42</v></c></row></sheetData></worksheet>"#;
        assert_eq!(
            extract_xlsx_sheet_rows(sheet_xml, &shared, 50),
            "Name | Score\nAlice | 42"
        );

        let slide_xml = r#"<p:sld><a:p><a:r><a:t>Quarter Review</a:t></a:r></a:p><a:p><a:r><a:t>Revenue +18%</a:t></a:r></a:p></p:sld>"#;
        assert_eq!(
            extract_pptx_slide_text(slide_xml, 4096),
            "Quarter Review\nRevenue +18%"
        );

        #[cfg(target_os = "macos")]
        {
            let dir = tempfile::tempdir().unwrap();
            let rtf_path = dir.path().join("note.rtf");
            fs::write(
                &rtf_path,
                r#"{\rtf1\ansi\deff0 {\fonttbl {\f0 Helvetica;}}\f0\fs24 Quarterly Office Note\par Second paragraph}"#,
            )
            .unwrap();
            match extract_office_preview(&rtf_path, 8192, 640).expect("RTF textutil extraction") {
                OfficePreviewContent::Text {
                    format_label,
                    content,
                } => {
                    assert_eq!(format_label, "RTF");
                    assert!(content.contains("Quarterly Office Note"));
                    assert!(content.contains("Second paragraph"));
                }
                other => panic!("expected extracted RTF text, got {other:?}"),
            }
        }
    }
}
