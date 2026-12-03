//! UTF-8 text preview handler with byte and line truncation.

use crate::{
    highlight::detect_language,
    model::{MAX_TEXT_BYTES, MAX_TEXT_LINES, PreviewData},
};
use anyhow::{Context, Result};
use std::{fs, io::Read, path::Path};

/// Reads up to `MAX_TEXT_BYTES` and `MAX_TEXT_LINES` from a file if it appears to be UTF-8 text.
///
/// Returns `Ok(None)` when the file contains NUL bytes or invalid non-truncated UTF-8.
pub fn read_text_preview(path: &Path, total_bytes: u64) -> Result<Option<PreviewData>> {
    let mut file = fs::File::open(path)
        .with_context(|| format!("Could not open {}", path.display()))?;
    let mut buf = Vec::with_capacity(MAX_TEXT_BYTES.min(total_bytes as usize) + 1);
    file.by_ref()
        .take((MAX_TEXT_BYTES + 1) as u64)
        .read_to_end(&mut buf)?;

    let probe_len = buf.len().min(8192);
    if buf[..probe_len].contains(&0) {
        return Ok(None);
    }

    let mut truncated = buf.len() > MAX_TEXT_BYTES;
    if truncated {
        buf.truncate(MAX_TEXT_BYTES);
    }
    let text = match std::str::from_utf8(&buf) {
        Ok(s) => s.to_owned(),
        Err(err) => {
            if truncated && err.error_len().is_none() {
                std::str::from_utf8(&buf[..err.valid_up_to()])
                    .unwrap_or_default()
                    .to_owned()
            } else {
                return Ok(None);
            }
        }
    };

    let mut lines_out = String::new();
    let mut line_count = 0usize;
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        if idx >= MAX_TEXT_LINES {
            truncated = true;
            break;
        }
        lines_out.push_str(line);
        line_count += 1;
    }
    if line_count == 0 && !text.is_empty() {
        line_count = 1;
    }

    Ok(Some(PreviewData::Text {
        language: detect_language(path).to_owned(),
        content: lines_out,
        lines: line_count,
        total_bytes,
        truncated,
    }))
}
