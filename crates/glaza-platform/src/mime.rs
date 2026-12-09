//! Shared extension-based and magic-byte MIME detection and `file`-like descriptions.

use std::{fs, io::Read, path::Path};

/// Best-effort fast MIME guess from extension and directory status.
pub fn guess_mime_for_path(path: &Path, is_dir: bool) -> Option<&'static str> {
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

/// Sniffs `(mime, description)` from leading file bytes using magic-header inspection.
pub fn sniff_mime_and_description(head: &[u8]) -> (&'static str, &'static str) {
    if head.starts_with(b"%PDF-") {
        ("application/pdf", "PDF document")
    } else if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        ("image/png", "PNG image data")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "JPEG image data")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        ("image/gif", "GIF image data")
    } else if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        ("image/webp", "WebP image")
    } else if head.starts_with(&[0x50, 0x4b, 0x03, 0x04])
        || head.starts_with(&[0x50, 0x4b, 0x05, 0x06])
    {
        ("application/zip", "Zip archive data")
    } else if head.starts_with(&[0x7f, b'E', b'L', b'F']) {
        ("application/x-elf", "ELF binary")
    } else if head.starts_with(&[0xcf, 0xfa, 0xed, 0xfe])
        || head.starts_with(&[0xfe, 0xed, 0xfa, 0xcf])
    {
        ("application/x-mach-binary", "Mach-O binary")
    } else if head.starts_with(b"MZ") {
        ("application/vnd.microsoft.portable-executable", "PE32 executable")
    } else if head.is_empty() {
        ("inode/x-empty", "empty")
    } else if !head.contains(&0) && std::str::from_utf8(head).is_ok() {
        ("text/plain", "UTF-8 text")
    } else {
        ("application/octet-stream", "data")
    }
}

/// Pure-Rust `file`-equivalent MIME or short human-readable description for `path`.
pub fn describe_file_builtin(path: &Path, want_mime: bool) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.is_dir() {
        return Some(if want_mime {
            "inode/directory".to_owned()
        } else {
            "directory".to_owned()
        });
    }
    let mut buf = [0u8; 512];
    let n = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    let (mime, desc) = sniff_mime_and_description(&buf[..n]);
    Some(if want_mime { mime } else { desc }.to_owned())
}

/// Resolves the MIME type of `path` (`inode/directory`, `xdg-mime` on Linux, extension table, or magic sniff).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn infer_mime_for_path(path: &Path) -> String {
    if path.is_dir() {
        return "inode/directory".to_owned();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(xdg_mime) = crate::tools::find_tool("xdg-mime")
        && let Ok(out) = std::process::Command::new(xdg_mime)
            .args(["query", "filetype"])
            .arg(path)
            .output()
        && out.status.success()
    {
        let queried = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
        if !queried.is_empty() {
            return queried;
        }
    }
    if let Some(ext_mime) = guess_mime_for_path(path, false) {
        return ext_mime.to_owned();
    }
    if let Some(sniffed) = describe_file_builtin(path, true) {
        return sniffed;
    }
    "text/plain".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{
        describe_file_builtin, guess_mime_for_path, infer_mime_for_path, sniff_mime_and_description,
    };
    use std::{fs, path::Path};

    #[test]
    fn detects_mime_by_extension_and_magic_bytes() {
        assert_eq!(
            guess_mime_for_path(Path::new("/tmp/readme.md"), false),
            Some("text/markdown")
        );
        assert_eq!(
            guess_mime_for_path(Path::new("/tmp/folder"), true),
            Some("inode/directory")
        );
        assert_eq!(sniff_mime_and_description(b"%PDF-1.7\n").0, "application/pdf");
        assert_eq!(sniff_mime_and_description(b"\x7fELF").0, "application/x-elf");
        assert_eq!(
            sniff_mime_and_description(b"MZ\x90\x00").0,
            "application/vnd.microsoft.portable-executable"
        );

        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("doc.bin");
        fs::write(&pdf, b"%PDF-1.5\n").unwrap();
        assert_eq!(describe_file_builtin(&pdf, true).as_deref(), Some("application/pdf"));
        assert_eq!(infer_mime_for_path(&pdf), "application/pdf");
        assert_eq!(infer_mime_for_path(Path::new("/tmp/missing.json")), "application/json");
    }
}
