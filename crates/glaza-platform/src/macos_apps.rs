//! Cross-platform application discovery (`LaunchServices` on macOS, XDG `.desktop` on Linux, Shell Assoc on Windows).

use std::path::{Path, PathBuf};

/// Parsed metadata from an XDG `.desktop` application entry.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub mime_types: Vec<String>,
}

/// Parses `[Desktop Entry]` fields (`Name=`, `Exec=`, `MimeType=`, `NoDisplay=`, `Hidden=`).
#[allow(dead_code)]
pub(crate) fn parse_desktop_entry(contents: &str) -> Option<DesktopEntry> {
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut mime_types = Vec::new();
    let mut hidden = false;
    let mut entry_type: Option<String> = None;

    for raw in contents.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Type" => entry_type = Some(val.to_owned()),
            "NoDisplay" | "Hidden" if val.eq_ignore_ascii_case("true") => hidden = true,
            "Name" if name.is_none() && !val.is_empty() => name = Some(val.to_owned()),
            "Exec" if exec.is_none() && !val.is_empty() => exec = Some(val.to_owned()),
            "MimeType" => {
                for m in val.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                    mime_types.push(m.to_ascii_lowercase());
                }
            }
            _ => {}
        }
    }

    if hidden || entry_type.as_deref() != Some("Application") {
        return None;
    }
    Some(DesktopEntry {
        name: name?,
        exec: exec?,
        mime_types,
    })
}

/// Looks up the default `.desktop` id for `mime` in `mimeapps.list` contents.
#[allow(dead_code)]
pub(crate) fn parse_mimeapps_default(contents: &str, mime: &str) -> Option<String> {
    let target = mime.to_ascii_lowercase();
    let mut in_default = false;
    for raw in contents.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_default = matches!(line, "[Default Applications]" | "[Added Associations]");
            continue;
        }
        if in_default
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(&target)
        {
            return v
                .split(';')
                .map(str::trim)
                .find(|s| s.ends_with(".desktop"))
                .map(str::to_owned);
        }
    }
    None
}

#[allow(dead_code)]
fn infer_mime_for_path(path: &Path) -> String {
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
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("pdf") => "application/pdf".to_owned(),
        Some("png") => "image/png".to_owned(),
        Some("jpg" | "jpeg") => "image/jpeg".to_owned(),
        Some("svg") => "image/svg+xml".to_owned(),
        Some("mp4" | "m4v") => "video/mp4".to_owned(),
        Some("mkv") => "video/x-matroska".to_owned(),
        Some("mp3") => "audio/mpeg".to_owned(),
        Some("json") => "application/json".to_owned(),
        Some("html" | "htm") => "text/html".to_owned(),
        Some("md") => "text/markdown".to_owned(),
        _ => "text/plain".to_owned(),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn xdg_application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = crate::env::xdg_data_home_dir() {
        dirs.push(data_home.join("applications"));
    }
    if let Ok(xdg_dirs) = std::env::var("XDG_DATA_DIRS") {
        for base in std::env::split_paths(&xdg_dirs) {
            dirs.push(base.join("applications"));
        }
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn linux_default_app_for_path(path: &Path) -> Option<String> {
    let mime = infer_mime_for_path(path);
    let mut desktop_id: Option<String> = None;
    if let Some(xdg_mime) = crate::tools::find_tool("xdg-mime")
        && let Ok(out) = std::process::Command::new(xdg_mime)
            .args(["query", "default", &mime])
            .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.ends_with(".desktop") {
            desktop_id = Some(s);
        }
    }
    if desktop_id.is_none()
        && let Some(cfg) = crate::env::user_config_base_dir()
        && let Ok(raw) = std::fs::read_to_string(cfg.join("mimeapps.list"))
    {
        desktop_id = parse_mimeapps_default(&raw, &mime);
    }
    let id = desktop_id?;
    for dir in xdg_application_dirs() {
        let cand = dir.join(&id);
        if let Ok(raw) = std::fs::read_to_string(&cand)
            && let Some(entry) = parse_desktop_entry(&raw)
        {
            return Some(entry.name);
        }
    }
    Some(id.trim_end_matches(".desktop").to_owned())
}

#[cfg(windows)]
pub(crate) fn windows_assoc_query_string(ext_or_progid: &Path, assoc_str: u32) -> Option<String> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};

    const ASSOCF_NONE: u32 = 0;

    #[link(name = "shlwapi")]
    unsafe extern "system" {
        fn AssocQueryStringW(
            flags: u32,
            str_type: u32,
            psz_assoc: *const u16,
            psz_extra: *const u16,
            psz_out: *mut u16,
            pcch_out: *mut u32,
        ) -> i32;
    }

    let assoc_wide: Vec<u16> = ext_or_progid
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let open_wide: Vec<u16> = "open\0".encode_utf16().collect();
    let mut len: u32 = 0;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            assoc_str,
            assoc_wide.as_ptr(),
            open_wide.as_ptr(),
            ptr::null_mut(),
            &mut len,
        )
    };
    let _ = std::ptr::null::<c_void>();
    if hr < 0 && len == 0 || len == 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let hr2 = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            assoc_str,
            assoc_wide.as_ptr(),
            open_wide.as_ptr(),
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if hr2 < 0 {
        return None;
    }
    let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..nul]).trim().to_owned();
    if text.is_empty() { None } else { Some(text) }
}

/// Returns sorted `(app_name, app_path_or_desktop_file)` pairs registered to open `path`.
pub fn list_applications_for_path(path: &Path) -> Vec<(String, PathBuf)> {
    #[cfg(target_os = "macos")]
    {
        use std::collections::BTreeMap;
        use std::ffi::{CStr, CString, c_void};
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFURLCreateFromFileSystemRepresentation(
                alloc: *const c_void,
                buf: *const u8,
                len: isize,
                is_dir: u8,
            ) -> *const c_void;
            fn CFURLCopyFileSystemPath(url: *const c_void, style: isize) -> *const c_void;
            fn CFStringGetCString(
                s: *const c_void,
                buf: *mut i8,
                buf_size: isize,
                encoding: u32,
            ) -> u8;
            fn CFArrayGetCount(array: *const c_void) -> isize;
            fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
            fn CFRelease(cf: *const c_void);
        }
        #[link(name = "CoreServices", kind = "framework")]
        unsafe extern "C" {
            fn LSCopyApplicationURLsForURL(in_url: *const c_void, role_mask: u32) -> *const c_void;
        }

        let mut apps = BTreeMap::new();
        let Some(path_str) = path.to_str() else {
            return Vec::new();
        };
        let Ok(c_path) = CString::new(path_str) else {
            return Vec::new();
        };
        unsafe {
            let url = CFURLCreateFromFileSystemRepresentation(
                std::ptr::null(),
                c_path.as_ptr().cast::<u8>(),
                c_path.as_bytes().len() as isize,
                u8::from(path.is_dir()),
            );
            if !url.is_null() {
                let list = LSCopyApplicationURLsForURL(url, 0xFFFF_FFFF);
                CFRelease(url);
                if !list.is_null() {
                    let count = CFArrayGetCount(list);
                    for idx in 0..count {
                        let app_url = CFArrayGetValueAtIndex(list, idx);
                        if app_url.is_null() {
                            continue;
                        }
                        let cf_path = CFURLCopyFileSystemPath(app_url, 0);
                        if cf_path.is_null() {
                            continue;
                        }
                        let mut buf = [0i8; 1024];
                        let ok = CFStringGetCString(
                            cf_path,
                            buf.as_mut_ptr(),
                            buf.len() as isize,
                            0x0800_0100,
                        );
                        CFRelease(cf_path);
                        if ok != 0
                            && let Ok(app_str) = CStr::from_ptr(buf.as_ptr()).to_str()
                        {
                            let pb = PathBuf::from(app_str);
                            if let Some(name) = pb.file_stem().and_then(|s| s.to_str()) {
                                apps.entry(name.to_owned()).or_insert(pb);
                            }
                        }
                    }
                    CFRelease(list);
                }
            }
        }
        apps.into_iter().collect()
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::collections::BTreeMap;
        let mime = infer_mime_for_path(path);
        let mime_super = mime.split('/').next().map(|s| format!("{s}/*"));
        let mut apps = BTreeMap::new();
        for dir in xdg_application_dirs() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let desktop_path = entry.path();
                if desktop_path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&desktop_path) else {
                    continue;
                };
                let Some(parsed) = parse_desktop_entry(&raw) else {
                    continue;
                };
                let matches_mime = parsed.mime_types.iter().any(|m| {
                    m == &mime || mime_super.as_deref().is_some_and(|sup| m == sup)
                });
                if matches_mime {
                    apps.entry(parsed.name).or_insert(desktop_path);
                }
            }
        }
        apps.into_iter().collect()
    }

    #[cfg(windows)]
    {
        if path.is_dir() {
            return vec![("Explorer".to_owned(), PathBuf::from("explorer.exe"))];
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return Vec::new();
        };
        let dot_ext = PathBuf::from(format!(".{ext}"));
        let Some(exe) = windows_assoc_query_string(&dot_ext, 2) else {
            return Vec::new();
        };
        let exe_path = PathBuf::from(&exe);
        let name = windows_assoc_query_string(&dot_ext, 4)
            .or_else(|| {
                exe_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| exe.clone());
        vec![(name, exe_path)]
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_desktop_entry, parse_mimeapps_default};

    #[test]
    fn parses_xdg_desktop_entries_and_mimeapps() {
        let desktop = "[Desktop Entry]\nType=Application\nName=Neovim\nExec=nvim %F\nMimeType=text/plain;text/markdown;\n";
        let parsed = parse_desktop_entry(desktop).unwrap();
        assert_eq!(parsed.name, "Neovim");
        assert_eq!(parsed.exec, "nvim %F");
        assert_eq!(parsed.mime_types, vec!["text/plain", "text/markdown"]);

        let hidden = "[Desktop Entry]\nType=Application\nNoDisplay=true\nName=Hidden\nExec=foo\n";
        assert!(parse_desktop_entry(hidden).is_none());

        let mimeapps = "[Default Applications]\ntext/markdown=md-viewer.desktop;nvim.desktop;\n";
        assert_eq!(
            parse_mimeapps_default(mimeapps, "text/markdown"),
            Some("md-viewer.desktop".to_owned())
        );
    }
}
