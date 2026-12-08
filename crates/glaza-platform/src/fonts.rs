//! System font discovery, path/name resolution, and SFNT header validation.

use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
};

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;
const PREFERRED_FONT_PREFIXES: &[&str] = &[
    "jetbrains",
    "cascadia",
    "sfmono",
    "sf mono",
    "fira",
    "hack",
    "iosevka",
    "meslo",
    "menlo",
    "monaco",
    "geist",
    "ibmplex",
    "sourcecode",
    "victor",
    "inconsolata",
    "roboto",
    "courier",
];

/// Installed font entry discovered from standard OS font directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFont {
    pub name: String,
    pub path: PathBuf,
}

/// Standard OS font directories searched in priority order (user fonts first).
pub fn standard_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = crate::env::user_home_dir();
    if cfg!(target_os = "macos") {
        if let Some(h) = &home {
            dirs.push(h.join("Library/Fonts"));
        }
        dirs.push(PathBuf::from("/Library/Fonts"));
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
    } else if cfg!(target_os = "windows") {
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            dirs.push(
                PathBuf::from(local_app_data)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            );
        }
        let windir = env::var_os("WINDIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        dirs.push(windir.join("Fonts"));
    } else {
        if let Some(h) = &home {
            dirs.push(h.join(".local/share/fonts"));
            dirs.push(h.join(".fonts"));
        }
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        dirs.push(PathBuf::from("/usr/share/fonts"));
    }
    dirs
}

/// Validates that `bytes` has a supported TrueType/OpenType/TTC header and table directory.
pub fn is_valid_sfnt_font_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let tag = &bytes[0..4];
    match tag {
        // TrueType (`\0\1\0\0`, `true`, `typ1`) or OpenType CFF (`OTTO`)
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1" => {
            let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
            num_tables >= 4 && bytes.len() >= 12 + num_tables * 16
        }
        // TrueType Collection (`ttcf`)
        b"ttcf" => {
            if bytes.len() < 16 {
                return false;
            }
            let num_fonts = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            num_fonts >= 1 && bytes.len() >= 12 + num_fonts * 4
        }
        _ => false,
    }
}

/// Reads and validates an on-disk `.ttf` / `.otf` / `.ttc` font file.
pub fn read_validated_font_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Cannot read font file '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("Font path is not a file: {}", path.display()));
    }
    if meta.len() < 12 {
        return Err(format!("Font file is empty or too small: {}", path.display()));
    }
    if meta.len() > MAX_FONT_BYTES {
        return Err(format!(
            "Font file exceeds 64 MB limit: {}",
            path.display()
        ));
    }
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read font '{}': {e}", path.display()))?;
    if !is_valid_sfnt_font_bytes(&bytes) {
        return Err(format!(
            "Invalid or unsupported font format (expected TTF/OTF/TTC): {}",
            path.display()
        ));
    }
    Ok(bytes)
}

fn is_supported_font_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
}

fn normalize_font_key(raw: &str) -> String {
    let stem = raw
        .trim()
        .strip_suffix(".ttf")
        .or_else(|| raw.trim().strip_suffix(".otf"))
        .or_else(|| raw.trim().strip_suffix(".ttc"))
        .unwrap_or(raw.trim());
    stem.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn collect_fonts_in_dir(
    dir: &Path,
    depth: usize,
    seen_names: &mut HashSet<String>,
    out: &mut Vec<DiscoveredFont>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            if depth < 2 {
                collect_fonts_in_dir(&path, depth + 1, seen_names, out);
            }
            continue;
        }
        if !path.is_file() || !is_supported_font_ext(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let trimmed = stem.trim();
        if trimmed.is_empty() || trimmed.starts_with('.') {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen_names.insert(key) {
            out.push(DiscoveredFont {
                name: trimmed.to_owned(),
                path,
            });
        }
    }
}

/// Discovers installed `.ttf`/`.otf`/`.ttc` fonts across standard OS font directories.
pub fn discover_system_fonts() -> Vec<DiscoveredFont> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in standard_font_dirs() {
        if dir.is_dir() {
            collect_fonts_in_dir(&dir, 0, &mut seen, &mut out);
        }
    }
    out.sort_by(|a, b| {
        let a_low = a.name.to_ascii_lowercase();
        let b_low = b.name.to_ascii_lowercase();
        let a_prio = PREFERRED_FONT_PREFIXES
            .iter()
            .position(|p| a_low.starts_with(p))
            .unwrap_or(usize::MAX);
        let b_prio = PREFERRED_FONT_PREFIXES
            .iter()
            .position(|p| b_low.starts_with(p))
            .unwrap_or(usize::MAX);
        a_prio.cmp(&b_prio).then_with(|| a_low.cmp(&b_low))
    });
    out
}

/// Discovers and reads the bytes of a preferred installed monospace font across OS font dirs.
pub fn find_default_monospace_font_bytes() -> Option<Vec<u8>> {
    for font in discover_system_fonts() {
        let lower = font.name.to_ascii_lowercase();
        let norm = normalize_font_key(&font.name);
        if PREFERRED_FONT_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix) || norm.starts_with(&prefix.replace(' ', "")))
            && let Ok(bytes) = read_validated_font_bytes(&font.path)
        {
            return Some(bytes);
        }
    }
    None
}

fn expand_tilde_path(raw: &str) -> PathBuf {
    crate::env::expand_home_path(raw)
}

fn looks_like_explicit_font_path(spec: &str) -> bool {
    let p = Path::new(spec);
    p.is_absolute()
        || spec.starts_with("~/")
        || spec.starts_with("./")
        || spec.starts_with("../")
        || spec.contains('/')
        || spec.contains('\\')
        || p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "woff" | "woff2" | "dfont"
            )
        })
}

/// Resolves `spec` (font path or family/file name) to an existing validated font file `(path, bytes)`.
pub fn resolve_and_validate_font(spec: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("Font name or file path cannot be empty".to_owned());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Font name contains invalid control characters".to_owned());
    }

    if looks_like_explicit_font_path(trimmed) {
        let path = expand_tilde_path(trimmed);
        if !path.is_file() {
            return Err(format!("Font file not found: {}", path.display()));
        }
        let bytes = read_validated_font_bytes(&path)?;
        return Ok((path, bytes));
    }

    let fonts = discover_system_fonts();
    let lower = trimmed.to_ascii_lowercase();

    // 1. Exact case-insensitive stem match.
    if let Some(found) = fonts.iter().find(|f| f.name.to_ascii_lowercase() == lower) {
        let bytes = read_validated_font_bytes(&found.path)?;
        return Ok((found.path.clone(), bytes));
    }

    // 2. Space/hyphen-insensitive match (e.g. "JetBrains Mono" -> "JetBrainsMono-Regular").
    let norm = normalize_font_key(trimmed);
    if !norm.is_empty() {
        let mut best: Option<&DiscoveredFont> = None;
        for f in &fonts {
            let f_norm = normalize_font_key(&f.name);
            if f_norm == norm {
                best = Some(f);
                break;
            }
            if best.is_none()
                && (f_norm == format!("{norm}regular")
                    || (f_norm.starts_with(&norm) && f_norm.ends_with("regular")))
            {
                best = Some(f);
            }
        }
        if let Some(found) = best {
            let bytes = read_validated_font_bytes(&found.path)?;
            return Ok((found.path.clone(), bytes));
        }
    }

    // 3. macOS CoreText lookup by PostScript or display family name.
    #[cfg(target_os = "macos")]
    if let Some(ct_path) = macos_coretext_font_path(trimmed)
        && ct_path.is_file()
    {
        let bytes = read_validated_font_bytes(&ct_path)?;
        return Ok((ct_path, bytes));
    }

    Err(format!(
        "Font '{trimmed}' was not found (enter an installed font name or a valid .ttf/.otf/.ttc path)"
    ))
}

#[cfg(target_os = "macos")]
fn macos_coretext_font_path(name: &str) -> Option<PathBuf> {
    use std::{ffi::c_void, os::unix::ffi::OsStrExt, ptr};

    const UTF8_ENCODING: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: u8,
        ) -> *const c_void;
        fn CFURLGetFileSystemRepresentation(
            url: *const c_void,
            resolve_against_base: u8,
            buffer: *mut u8,
            max_buf_len: isize,
        ) -> u8;
        fn CFGetTypeID(cf: *const c_void) -> usize;
        fn CFURLGetTypeID() -> usize;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        static kCTFontURLAttribute: *const c_void;
        fn CTFontDescriptorCreateWithNameAndSize(name: *const c_void, size: f64) -> *const c_void;
        fn CTFontDescriptorCopyAttribute(
            descriptor: *const c_void,
            attribute: *const c_void,
        ) -> *const c_void;
    }

    unsafe {
        let cf_name = CFStringCreateWithBytes(
            ptr::null(),
            name.as_ptr(),
            name.len() as isize,
            UTF8_ENCODING,
            0,
        );
        if cf_name.is_null() {
            return None;
        }
        let desc = CTFontDescriptorCreateWithNameAndSize(cf_name, 0.0);
        CFRelease(cf_name);
        if desc.is_null() {
            return None;
        }
        let url = CTFontDescriptorCopyAttribute(desc, kCTFontURLAttribute);
        CFRelease(desc);
        if url.is_null() {
            return None;
        }
        if CFGetTypeID(url) != CFURLGetTypeID() {
            CFRelease(url);
            return None;
        }
        let mut buf = vec![0u8; 4096];
        let ok = CFURLGetFileSystemRepresentation(url, 1, buf.as_mut_ptr(), buf.len() as isize);
        CFRelease(url);
        if ok == 0 {
            return None;
        }
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let os_str = std::ffi::OsStr::from_bytes(&buf[..nul]);
        Some(PathBuf::from(os_str))
    }
}

#[cfg(test)]
mod tests {
    use super::{is_valid_sfnt_font_bytes, resolve_and_validate_font};
    use std::fs;

    #[test]
    fn validates_font_headers_and_rejects_missing_or_corrupt_inputs() {
        assert!(resolve_and_validate_font("").is_err());
        assert!(resolve_and_validate_font("   \t ").is_err());
        assert!(resolve_and_validate_font("bad\0name").is_err());
        assert!(resolve_and_validate_font("/tmp/definitely_missing_font_12345.ttf").is_err());
        assert!(resolve_and_validate_font("DefinitelyMissingFontFamilyXYZ123").is_err());

        assert!(!is_valid_sfnt_font_bytes(b"not a font"));
        assert!(!is_valid_sfnt_font_bytes(&[0u8; 20]));

        // Fake file with .ttf extension must fail SFNT validation.
        let dir = tempfile::tempdir().unwrap();
        let fake_ttf = dir.path().join("FakeFont.ttf");
        fs::write(&fake_ttf, b"<html>not actually a font</html>").unwrap();
        let err = resolve_and_validate_font(fake_ttf.to_str().unwrap()).unwrap_err();
        assert!(err.contains("Invalid") || err.contains("format"));

        // Minimal synthetic TrueType SFNT header passes validation.
        let mut sfnt = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x04];
        sfnt.resize(12 + 4 * 16, 0);
        assert!(is_valid_sfnt_font_bytes(&sfnt));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn resolves_builtin_macos_font_by_family_name() {
        let (path, bytes) = resolve_and_validate_font("Menlo").expect("Menlo font must resolve");
        assert!(path.is_file());
        assert!(is_valid_sfnt_font_bytes(&bytes));
    }
}
