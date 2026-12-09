//! Filesystem, time, permission, and default-application metadata helpers.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Returns the user's home directory path as a UTF-8 lossy string.
pub fn home_directory() -> Option<String> {
    crate::env::user_home_dir().map(|h| h.to_string_lossy().into_owned())
}

/// Returns the user's primary Trash files directory (`~/.Trash` on macOS, `$XDG_DATA_HOME/Trash/files` on Linux).
pub fn trash_directory() -> Option<PathBuf> {
    crate::trash::trash_files_dir()
}

/// Returns the `(volume_or_dev, file_id_or_ino)` identity of `path` using `symlink_metadata` / Win32 handle info.
#[cfg(unix)]
pub fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// Returns `(dwVolumeSerialNumber, nFileIndex)` on Windows without following reparse points.
#[cfg(windows)]
pub fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};

    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const INVALID_HANDLE: isize = -1;

    #[repr(C)]
    struct FileTime {
        _low: u32,
        _high: u32,
    }
    #[repr(C)]
    struct ByHandleFileInformation {
        _file_attributes: u32,
        _creation_time: FileTime,
        _last_access_time: FileTime,
        _last_write_time: FileTime,
        volume_serial_number: u32,
        _file_size_high: u32,
        _file_size_low: u32,
        _number_of_links: u32,
        file_index_high: u32,
        file_index_low: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *const c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: *mut c_void,
        ) -> *mut c_void;
        fn GetFileInformationByHandle(
            file: *mut c_void,
            file_information: *mut ByHandleFileInformation,
        ) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_ALL,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        );
        if handle.is_null() || handle as isize == INVALID_HANDLE {
            return None;
        }
        let mut info: ByHandleFileInformation = std::mem::zeroed();
        let ok = GetFileInformationByHandle(handle, &mut info);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let index = (u64::from(info.file_index_high) << 32) | u64::from(info.file_index_low);
        Some((u64::from(info.volume_serial_number), index))
    }
}

/// Returns `None` on non-Unix, non-Windows targets.
#[cfg(not(any(unix, windows)))]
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

#[cfg(any(all(unix, not(target_os = "macos")), windows, test))]
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(any(all(unix, not(target_os = "macos")), windows, test))]
fn tm_pair_offset_secs(local_ymd_hms: [i32; 6], utc_ymd_hms: [i32; 6]) -> i64 {
    let local_days = days_from_civil(
        i64::from(local_ymd_hms[0]),
        i64::from(local_ymd_hms[1]),
        i64::from(local_ymd_hms[2]),
    );
    let utc_days = days_from_civil(
        i64::from(utc_ymd_hms[0]),
        i64::from(utc_ymd_hms[1]),
        i64::from(utc_ymd_hms[2]),
    );
    let local_secs = local_days * 86_400
        + i64::from(local_ymd_hms[3]) * 3600
        + i64::from(local_ymd_hms[4]) * 60
        + i64::from(local_ymd_hms[5]);
    let utc_secs = utc_days * 86_400
        + i64::from(utc_ymd_hms[3]) * 3600
        + i64::from(utc_ymd_hms[4]) * 60
        + i64::from(utc_ymd_hms[5]);
    local_secs - utc_secs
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

/// Returns the local timezone offset from GMT in seconds using POSIX `localtime_r`/`gmtime_r`.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn local_gmt_offset_secs(unix_secs: i64) -> i64 {
    unsafe extern "C" {
        fn tzset();
        fn localtime_r(timep: *const i64, result: *mut i32) -> *mut i32;
        fn gmtime_r(timep: *const i64, result: *mut i32) -> *mut i32;
    }
    // Over-sized buffer guarantees enough space for `struct tm` (including glibc/musl trailing fields).
    let mut local_tm = [0i32; 32];
    let mut utc_tm = [0i32; 32];
    let t = unix_secs;
    unsafe {
        tzset();
        if localtime_r(&t, local_tm.as_mut_ptr()).is_null()
            || gmtime_r(&t, utc_tm.as_mut_ptr()).is_null()
        {
            return 0;
        }
    }
    // First 6 POSIX `struct tm` `c_int` fields: [tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year].
    let local_ymd_hms = [
        local_tm[5] + 1900,
        local_tm[4] + 1,
        local_tm[3],
        local_tm[2],
        local_tm[1],
        local_tm[0],
    ];
    let utc_ymd_hms = [
        utc_tm[5] + 1900,
        utc_tm[4] + 1,
        utc_tm[3],
        utc_tm[2],
        utc_tm[1],
        utc_tm[0],
    ];
    tm_pair_offset_secs(local_ymd_hms, utc_ymd_hms)
}

/// Returns the local timezone offset from GMT in seconds at `unix_secs` via Win32 timezone APIs.
#[cfg(windows)]
pub fn local_gmt_offset_secs(unix_secs: i64) -> i64 {
    use std::ffi::c_void;

    const FILETIME_UNIX_EPOCH_SECS: i64 = 11_644_473_600;
    const INTERVALS_PER_SEC: u64 = 10_000_000;

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct FileTime {
        low_date_time: u32,
        high_date_time: u32,
    }
    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(lp_file_time: *const FileTime, lp_system_time: *mut SystemTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            lp_time_zone_information: *const c_void,
            lp_universal_time: *const SystemTime,
            lp_local_time: *mut SystemTime,
        ) -> i32;
    }

    let Some(win_secs) = unix_secs
        .checked_add(FILETIME_UNIX_EPOCH_SECS)
        .and_then(|s| u64::try_from(s).ok())
    else {
        return 0;
    };
    let Some(ticks) = win_secs.checked_mul(INTERVALS_PER_SEC) else {
        return 0;
    };
    let ft = FileTime {
        low_date_time: ticks as u32,
        high_date_time: (ticks >> 32) as u32,
    };
    let mut utc_st = SystemTime::default();
    let mut local_st = SystemTime::default();
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc_st) == 0 {
            return 0;
        }
        if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc_st, &mut local_st) == 0 {
            return 0;
        }
    }
    let to_ymd_hms = |st: SystemTime| {
        [
            i32::from(st.year),
            i32::from(st.month),
            i32::from(st.day),
            i32::from(st.hour),
            i32::from(st.minute),
            i32::from(st.second),
        ]
    };
    tm_pair_offset_secs(to_ymd_hms(local_st), to_ymd_hms(utc_st))
}

#[cfg(not(any(unix, windows)))]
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

/// Returns the default application display name for `path` on Linux (`xdg-mime` / `.desktop`).
#[cfg(all(unix, not(target_os = "macos")))]
pub fn default_app_for_path(path: &Path) -> Option<String> {
    crate::apps::linux_default_app_for_path(path)
}

/// Returns the default application display name for `path` on Windows (`AssocQueryStringW`).
#[cfg(windows)]
pub fn default_app_for_path(path: &Path) -> Option<String> {
    if path.is_dir() {
        return Some("Explorer".to_owned());
    }
    let ext = path.extension().and_then(|e| e.to_str())?;
    let dot_ext = PathBuf::from(format!(".{ext}"));
    crate::apps::windows_assoc_query_string(&dot_ext, 4)
}

/// Returns `None` on other targets.
#[cfg(not(any(unix, windows)))]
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
    use super::{file_identity, local_gmt_offset_secs, tm_pair_offset_secs};
    use std::fs;

    #[test]
    fn computes_timezone_offsets_across_day_boundaries() {
        assert_eq!(
            tm_pair_offset_secs([2026, 3, 1, 1, 30, 0], [2026, 2, 28, 22, 30, 0]),
            3 * 3600
        );
        assert_eq!(
            tm_pair_offset_secs([2025, 12, 31, 19, 0, 0], [2026, 1, 1, 0, 0, 0]),
            -5 * 3600
        );
        let offset = local_gmt_offset_secs(1_760_000_000);
        assert!((-12 * 3600..=14 * 3600).contains(&offset));
    }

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
