//! Filesystem, time, permission, and default-application metadata helpers.

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Returns the user's `HOME` directory path as a UTF-8 lossy string.
pub fn home_directory() -> Option<String> {
    env::var_os("HOME").map(|h| PathBuf::from(h).to_string_lossy().into_owned())
}

/// Returns the user's `.Trash` directory path if `HOME` is set.
pub fn trash_directory() -> Option<PathBuf> {
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".Trash"))
}

/// Returns the `(dev, ino)` identity of `path` using `symlink_metadata`, or `None` on non-Unix platforms.
#[cfg(unix)]
pub fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// Returns `None` on non-Unix platforms where `(dev, ino)` is unavailable.
#[cfg(not(unix))]
pub fn file_identity(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// Formats file permissions as a 9-character `rwxrwxrwx` string.
#[cfg(unix)]
pub fn format_unix_perms(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let chars = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    chars
        .into_iter()
        .map(|(bit, ch)| if mode & bit != 0 { ch } else { '-' })
        .collect()
}

/// Formats file permissions as a 9-character `rwx` string on non-Unix platforms.
#[cfg(not(unix))]
pub fn format_unix_perms(meta: &fs::Metadata) -> String {
    if meta.permissions().readonly() {
        "r--r--r--".to_owned()
    } else {
        "rw-r--r--".to_owned()
    }
}

/// Formats a `SystemTime` in local time as `DD.MM.YYYY, HH:MM`.
pub fn format_system_time_meta(st: SystemTime) -> String {
    let secs = match st.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    let offset = local_gmt_offset_secs(secs);
    let local = secs + offset;
    let mins = local.div_euclid(60);
    let hours = mins.div_euclid(60).rem_euclid(24);
    let m = mins.rem_euclid(60);
    let days = local.div_euclid(86400);

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = y + i64::from(mo <= 2);
    format!("{d:02}.{mo:02}.{yr:04}, {hours:02}:{m:02}")
}

/// Returns the local timezone offset from GMT in seconds at `unix_secs`.
#[cfg(target_os = "macos")]
pub fn local_gmt_offset_secs(unix_secs: i64) -> i64 {
    use std::ffi::c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFTimeZoneCopyDefault() -> *const c_void;
        fn CFTimeZoneGetSecondsFromGMT(tz: *const c_void, at: f64) -> f64;
        fn CFRelease(cf: *const c_void);
    }
    unsafe {
        let tz = CFTimeZoneCopyDefault();
        if tz.is_null() {
            return 0;
        }
        // CoreFoundation CFAbsoluteTime epoch is 2001-01-01 00:00:00 UTC (978307200s after Unix epoch).
        let abs_time = (unix_secs as f64) - 978_307_200.0;
        let offset = CFTimeZoneGetSecondsFromGMT(tz, abs_time) as i64;
        CFRelease(tz);
        offset
    }
}

/// Returns `0` (UTC) on non-macOS platforms.
#[cfg(not(target_os = "macos"))]
pub fn local_gmt_offset_secs(_unix_secs: i64) -> i64 {
    0
}

/// Returns the default application display name for `path` via macOS LaunchServices.
#[cfg(target_os = "macos")]
pub fn default_app_for_path(path: &Path) -> Option<String> {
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
        fn CFRelease(cf: *const c_void);
    }
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSCopyDefaultApplicationURLForURL(
            in_url: *const c_void,
            role_mask: u32,
            out_err: *mut *const c_void,
        ) -> *const c_void;
    }

    let c_path = CString::new(path.to_str()?).ok()?;
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            c_path.as_ptr().cast::<u8>(),
            c_path.as_bytes().len() as isize,
            u8::from(path.is_dir()),
        );
        if url.is_null() {
            return None;
        }
        let app_url = LSCopyDefaultApplicationURLForURL(url, 0xFFFF_FFFF, std::ptr::null_mut());
        CFRelease(url);
        if app_url.is_null() {
            return None;
        }
        let cf_path = CFURLCopyFileSystemPath(app_url, 0);
        CFRelease(app_url);
        if cf_path.is_null() {
            return None;
        }
        let mut buf = [0i8; 1024];
        let ok = CFStringGetCString(cf_path, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100);
        CFRelease(cf_path);
        if ok == 0 {
            return None;
        }
        let app_path = CStr::from_ptr(buf.as_ptr()).to_str().ok()?;
        Path::new(app_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned)
    }
}

/// Returns `None` on non-macOS platforms.
#[cfg(not(target_os = "macos"))]
pub fn default_app_for_path(_path: &Path) -> Option<String> {
    None
}

/// Creates a symbolic link at `dst` pointing to `src` (file or directory).
pub fn symlink_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)
    }
    #[cfg(windows)]
    {
        if src.is_dir() {
            std::os::windows::fs::symlink_dir(src, dst)
        } else {
            std::os::windows::fs::symlink_file(src, dst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::file_identity;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn file_identity_persists_across_rename() {
        let root = tempfile::tempdir().unwrap();
        let orig = root.path().join("doc.txt");
        let moved = root.path().join("doc_moved.txt");
        fs::write(&orig, "hello").unwrap();
        let id_before = file_identity(&orig).unwrap();
        fs::rename(&orig, &moved).unwrap();
        assert_eq!(file_identity(&moved).unwrap(), id_before);
    }
}
