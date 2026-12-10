//! Binary file hex-dump preview and MIME/type probing handler.

use crate::model::{MAX_PREVIEW_HEX_BYTES, PreviewData};
use anyhow::Result;
use maozi_platform::shell::describe_file_with_tool;
use std::{fs::File, io::Read, path::Path};

/// Reads up to `MAX_PREVIEW_HEX_BYTES` alongside `file` description and MIME type.
pub async fn read_binary_metadata(
    path: &Path,
    path_str: &str,
    total_bytes: u64,
) -> Result<PreviewData> {
    read_binary_preview(path, path_str, total_bytes, MAX_PREVIEW_HEX_BYTES).await
}

/// Reads up to `max_hex_bytes` for hex-dump rendering alongside `file` metadata.
pub async fn read_binary_preview(
    path: &Path,
    path_str: &str,
    total_bytes: u64,
    max_hex_bytes: usize,
) -> Result<PreviewData> {
    let prefix_path = path.to_path_buf();
    let read_task = tokio::task::spawn_blocking(move || read_prefix_bytes(&prefix_path, max_hex_bytes));
    let (desc_opt, mime_opt, bytes_res) = tokio::join!(
        describe_file_with_tool(path, "-b"),
        describe_file_with_tool(path, "-bI"),
        read_task,
    );
    let desc = desc_opt.unwrap_or_else(|| "Binary file".to_owned());
    let mime = mime_opt.unwrap_or_else(|| "application/octet-stream".to_owned());
    let bytes = bytes_res.unwrap_or_default();
    Ok(PreviewData::Binary {
        path: path_str.to_owned(),
        mime,
        description: desc,
        total_bytes,
        bytes,
    })
}

fn read_prefix_bytes(path: &Path, max_bytes: usize) -> Vec<u8> {
    if max_bytes == 0 {
        return Vec::new();
    }
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(max_bytes.min(32 * 1024));
    let _ = file.take(max_bytes as u64).read_to_end(&mut out);
    out
}

/// Formats a byte slice into canonical 16-byte `offset  hex  ascii` hex-dump text.
pub fn format_hex_dump_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row_idx, chunk) in bytes.chunks(16).enumerate() {
        let offset = row_idx * 16;
        out.push_str(&format!("{offset:08x}   "));
        for i in 0..16 {
            if let Some(b) = chunk.get(i) {
                out.push_str(&format!("{b:02x}"));
            } else {
                out.push_str("  ");
            }
            if i + 1 < 16 {
                out.push(' ');
            }
        }
        out.push_str("   ");
        for &b in chunk {
            let ch = if (0x20..=0x7e).contains(&b) {
                b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push('\n');
    }
    out
}
