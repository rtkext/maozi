//! Data models and limits for file previews, metadata, and search results.

use std::sync::Arc;

/// Maximum UTF-8 bytes read for text file previews.
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
/// Maximum number of lines included in a text file preview.
pub const MAX_TEXT_LINES: usize = 2000;
/// Maximum image file size (in bytes) decoded for preview.
pub const MAX_IMAGE_BYTES: u64 = 24 * 1024 * 1024;
/// Maximum width or height (in pixels) for downscaled side-pane preview images.
pub const MAX_PREVIEW_IMAGE_DIM: u32 = 640;
/// Maximum width or height (in pixels) for Quick Look modal images (Retina-ready).
pub const MAX_QUICKLOOK_IMAGE_DIM: u32 = 2400;
/// Maximum width or height (in pixels) for Retina-crisp Quick Look PDF/Office pages.
pub const MAX_QUICKLOOK_PDF_DIM: u32 = 2200;
/// Maximum prefix bytes read for side-pane binary hex dump previews (8 KiB = 512 rows).
pub const MAX_PREVIEW_HEX_BYTES: usize = 8 * 1024;
/// Maximum prefix bytes read for Quick Look modal hex dumps (32 KiB = 2048 rows).
pub const MAX_QUICKLOOK_HEX_BYTES: usize = 32 * 1024;
/// Maximum file size (in bytes) hashed for metadata checksums.
pub const MAX_CHECKSUM_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum number of entries returned in a directory preview.
pub const MAX_DIR_ITEMS: usize = 300;
/// Maximum search results returned by file and content searches.
pub const MAX_SEARCH_RESULTS: usize = 200;

/// Configurable size, resolution, and line limits for preview / Quick Look loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewLimits {
    pub max_image_bytes: u64,
    pub max_image_dim: u32,
    pub max_pdf_dim: u32,
    pub max_text_bytes: usize,
    pub max_text_lines: usize,
    pub max_hex_bytes: usize,
}

impl Default for PreviewLimits {
    fn default() -> Self {
        Self::for_preview()
    }
}

impl PreviewLimits {
    /// Lightweight limits for the shared side preview pane (faster decode, lower memory).
    pub fn for_preview() -> Self {
        Self {
            max_image_bytes: MAX_IMAGE_BYTES,
            max_image_dim: MAX_PREVIEW_IMAGE_DIM,
            max_pdf_dim: MAX_PREVIEW_IMAGE_DIM,
            max_text_bytes: MAX_TEXT_BYTES,
            max_text_lines: MAX_TEXT_LINES,
            max_hex_bytes: MAX_PREVIEW_HEX_BYTES,
        }
    }

    /// Higher-resolution limits for the Glaza Quick Look modal with the configured `max_file_mb` ceiling.
    pub fn for_quicklook(max_file_mb: u64) -> Self {
        let clamped_mb = max_file_mb.clamp(1, 1024);
        let max_bytes = clamped_mb * 1024 * 1024;
        Self {
            max_image_bytes: max_bytes,
            max_image_dim: MAX_QUICKLOOK_IMAGE_DIM,
            max_pdf_dim: MAX_QUICKLOOK_PDF_DIM,
            max_text_bytes: (max_bytes as usize).clamp(MAX_TEXT_BYTES, 2 * 1024 * 1024),
            max_text_lines: MAX_TEXT_LINES.max(8000),
            max_hex_bytes: MAX_QUICKLOOK_HEX_BYTES,
        }
    }
}

/// Single entry within a directory preview listing.
#[derive(Debug, Clone)]
pub struct PreviewDirItem {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub hidden: bool,
    pub size: u64,
}

/// Decoded preview payload for a filesystem path.
#[derive(Debug, Clone)]
pub enum PreviewData {
    Directory {
        items: Vec<PreviewDirItem>,
        total: usize,
        truncated: bool,
    },
    Text {
        language: String,
        content: String,
        lines: usize,
        total_bytes: u64,
        truncated: bool,
    },
    Image {
        mime: String,
        orig_width: usize,
        orig_height: usize,
        tex_width: usize,
        tex_height: usize,
        rgba: Vec<u8>,
        total_bytes: u64,
    },
    Video {
        mime: String,
        codec: Option<String>,
        duration_text: Option<String>,
        orig_width: usize,
        orig_height: usize,
        tex_width: usize,
        tex_height: usize,
        rgba: Vec<u8>,
        total_bytes: u64,
    },
    Pdf {
        page: usize,
        page_count: usize,
        orig_width: usize,
        orig_height: usize,
        tex_width: usize,
        tex_height: usize,
        page_sizes: Vec<(u16, u16)>,
        source_pdf_bytes: Option<Arc<Vec<u8>>>,
        rgba: Vec<u8>,
        total_bytes: u64,
    },
    Document {
        format: String,
        content: String,
        lines: usize,
        total_bytes: u64,
        truncated: bool,
    },
    Archive {
        format: String,
        entries: Vec<String>,
        total_bytes: u64,
        truncated: bool,
    },
    Binary {
        path: String,
        mime: String,
        description: String,
        total_bytes: u64,
        bytes: Vec<u8>,
    },
    Plugin {
        plugin: String,
        lines: Vec<String>,
        total_bytes: u64,
    },
    Empty {
        message: String,
    },
    Cancelled,
}

impl PreviewData {
    /// Returns original `(width, height)` if this preview holds an image, video frame, or PDF page.
    pub fn raster_dimensions(&self) -> Option<(usize, usize)> {
        match self {
            Self::Image {
                orig_width,
                orig_height,
                ..
            }
            | Self::Video {
                orig_width,
                orig_height,
                ..
            }
            | Self::Pdf {
                orig_width,
                orig_height,
                ..
            } => Some((*orig_width, *orig_height)),
            _ => None,
        }
    }

    /// Takes the CPU RGBA buffer (shrinking it to zero) for GPU texture upload.
    pub fn take_raster_rgba(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        match self {
            Self::Image {
                tex_width,
                tex_height,
                rgba,
                ..
            }
            | Self::Video {
                tex_width,
                tex_height,
                rgba,
                ..
            }
            | Self::Pdf {
                tex_width,
                tex_height,
                rgba,
                ..
            } if !rgba.is_empty() => {
                let bytes = std::mem::take(rgba);
                rgba.shrink_to_fit();
                Some((*tex_width, *tex_height, bytes))
            }
            _ => None,
        }
    }
}

/// Best-effort fast MIME guess from extension/directory status for plugin rule matching.
pub fn guess_mime_for_path(path: &std::path::Path, is_dir: bool) -> Option<&'static str> {
    if is_dir {
        return Some("inode/directory");
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "txt" | "log" | "cfg" | "conf" | "ini" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "rs" => "text/x-rust",
        "py" => "text/x-python",
        "js" | "mjs" | "cjs" => "text/javascript",
        "ts" | "tsx" => "text/typescript",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "json" | "jsonc" => "application/json",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "rtf" => "application/rtf",
        "odt" => "application/vnd.oasis.opendocument.text",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "pages" => "application/vnd.apple.pages",
        "numbers" => "application/vnd.apple.numbers",
        "key" => "application/vnd.apple.keynote",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" | "heif" | "hif" => "image/heic",
        "avif" => "image/avif",
        "tif" | "tiff" => "image/tiff",
        "dng" => "image/x-adobe-dng",
        "cr2" | "nef" | "arw" | "raf" | "rw2" | "orf" | "pef" | "srw" => "image/x-raw",
        "svg" | "svgz" => "image/svg+xml",
        "dmg" => "application/x-apple-diskimage",
        "iso" => "application/x-iso9660-image",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "flv" => "video/x-flv",
        "wmv" => "video/x-ms-wmv",
        "mts" | "m2ts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "ogv" => "video/ogg",
        "mpg" | "mpeg" => "video/mpeg",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "parquet" => "application/vnd.apache.parquet",
        _ => return None,
    };
    Some(mime)
}

/// Summary metadata for a file or folder.
#[derive(Debug, Clone)]
pub struct FileMetadata {
    pub kind: String,
    pub size_text: String,
    pub created: String,
    pub modified: String,
    pub path: String,
    pub perms: String,
    pub opens_with: Option<String>,
    pub checksum: Option<String>,
    pub image_rows: Vec<(String, String)>,
    pub video_rows: Vec<(String, String)>,
    pub document_rows: Vec<(String, String)>,
    pub disk_image_rows: Vec<(String, String)>,
}

/// Single match from a filename or content search.
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub path: String,
    pub name: String,
    pub dir: bool,
    pub line: Option<usize>,
    pub snippet: Option<String>,
}
