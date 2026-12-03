//! macOS LaunchServices application discovery for file paths.

use std::path::{Path, PathBuf};

/// Returns sorted `(app_name, app_path)` pairs registered to open `path` on macOS.
#[cfg(target_os = "macos")]
pub fn list_applications_for_path(path: &Path) -> Vec<(String, PathBuf)> {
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
                    let ok = CFStringGetCString(cf_path, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100);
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

/// Returns an empty list on non-macOS platforms.
#[cfg(not(target_os = "macos"))]
pub fn list_applications_for_path(_path: &Path) -> Vec<(String, PathBuf)> {
    Vec::new()
}
