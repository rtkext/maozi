//! Binary file description and MIME probing handler.

use crate::model::PreviewData;
use anyhow::Result;
use glaza_platform::shell::describe_file_with_tool;
use std::path::Path;

/// Probes binary file description and MIME type using platform `file` utilities.
pub async fn read_binary_metadata(
    path: &Path,
    path_str: &str,
    total_bytes: u64,
) -> Result<PreviewData> {
    let desc = describe_file_with_tool(path, "-b")
        .await
        .unwrap_or_else(|| "Binary file".to_owned());
    let mime = describe_file_with_tool(path, "-bI")
        .await
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    Ok(PreviewData::Binary {
        path: path_str.to_owned(),
        mime,
        description: desc,
        total_bytes,
    })
}
