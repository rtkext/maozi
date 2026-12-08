//! Media decoding (HEIC/HEIF via ImageIO), rich EXIF/ImageIO metadata, and macOS disk image inspection.

use std::path::Path;

/// Decoded RGBA8 pixel buffer and dimensions produced by the platform media decoder.
#[derive(Debug, Clone)]
pub struct DecodedPlatformImage {
    pub orig_width: usize,
    pub orig_height: usize,
    pub tex_width: usize,
    pub tex_height: usize,
    pub rgba: Vec<u8>,
}

/// Probed video stream dimensions, summary fields, and structured `VIDEO` metadata rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoProbe {
    pub width: usize,
    pub height: usize,
    pub codec: Option<String>,
    pub duration_text: Option<String>,
    pub rows: Vec<(String, String)>,
}

/// Returns `true` if `path` has a disk image extension supported for metadata inspection.
pub fn is_disk_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "dmg" | "iso" | "img" | "sparseimage" | "sparsebundle" | "cdr" | "toast"
    )
}

/// Returns `true` if `path` is an SVG vector image.
pub fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "svg" | "svgz"))
}

/// Returns the MIME type if `path` has a supported video extension (`mov`, `mp4`, `mkv`, etc.).
pub fn video_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "mov" => Some("video/quicktime"),
        "mp4" | "m4v" => Some("video/mp4"),
        "mkv" => Some("video/x-matroska"),
        "webm" => Some("video/webm"),
        "avi" => Some("video/x-msvideo"),
        "flv" => Some("video/x-flv"),
        "wmv" => Some("video/x-ms-wmv"),
        "ts" | "mts" | "m2ts" => Some("video/mp2t"),
        "3gp" => Some("video/3gpp"),
        "ogv" => Some("video/ogg"),
        "mpg" | "mpeg" => Some("video/mpeg"),
        _ => None,
    }
}

/// Returns `true` if `path` has a supported video extension.
pub fn is_video_path(path: &Path) -> bool {
    video_mime(path).is_some()
}

/// Returns `true` if `path` is an image extension for which extended metadata should be extracted.
pub fn is_image_metadata_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "ico"
            | "heic"
            | "heif"
            | "hif"
            | "tif"
            | "tiff"
            | "avif"
            | "dng"
            | "cr2"
            | "nef"
            | "arw"
            | "raf"
            | "rw2"
            | "orf"
            | "pef"
            | "srw"
    )
}

/// Formats byte count compactly for metadata panels (matching `format_meta_size`).
fn format_compact_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut val = bytes as f64 / 1024.0;
    let mut u = 0usize;
    while val >= 1024.0 && u < units.len() - 1 {
        val /= 1024.0;
        u += 1;
    }
    if val >= 10.0 {
        format!("{}{}", val.round() as u64, units[u])
    } else {
        format!("{val:.1}{}", units[u])
    }
}

/// Decodes an image file (including HEIC/HEIF/RAW/TIFF) using macOS ImageIO + CoreGraphics.
#[cfg(target_os = "macos")]
pub fn decode_image_with_platform(path: &Path, max_dim: u32) -> Option<DecodedPlatformImage> {
    macos_imageio::decode_image(path, max_dim)
}

#[cfg(not(target_os = "macos"))]
pub fn decode_image_with_platform(_path: &Path, _max_dim: u32) -> Option<DecodedPlatformImage> {
    None
}

/// Extracts extended image & EXIF/GPS metadata rows for display in the `IMAGE` metadata section.
#[cfg(target_os = "macos")]
pub fn read_image_metadata_rows(path: &Path) -> Vec<(String, String)> {
    macos_imageio::extract_image_metadata_rows(path)
}

#[cfg(not(target_os = "macos"))]
pub fn read_image_metadata_rows(_path: &Path) -> Vec<(String, String)> {
    Vec::new()
}

/// Extracts disk image metadata rows (`FORMAT`, `UNCOMPRESSED`, `COMPRESSED`, `CHECKSUM TYPE`, `PARTITIONS`).
#[cfg(target_os = "macos")]
pub fn read_disk_image_metadata_rows(path: &Path) -> Vec<(String, String)> {
    if !path.is_absolute() || !path.exists() {
        return Vec::new();
    }
    let Ok(out) = std::process::Command::new("hdiutil")
        .arg("imageinfo")
        .arg(path)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_hdiutil_imageinfo(&stdout)
}

#[cfg(not(target_os = "macos"))]
pub fn read_disk_image_metadata_rows(_path: &Path) -> Vec<(String, String)> {
    Vec::new()
}

/// Parses `hdiutil imageinfo` text output into structured `DISK IMAGE` metadata rows.
pub(crate) fn parse_hdiutil_imageinfo(text: &str) -> Vec<(String, String)> {
    let mut format_code: Option<String> = None;
    let mut format_desc: Option<String> = None;
    let mut total_bytes: Option<u64> = None;
    let mut compressed_bytes: Option<u64> = None;
    let mut checksum_type: Option<String> = None;
    let mut partition_scheme: Option<String> = None;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        let Some((key, val)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Format" if !val.is_empty() && format_code.is_none() => {
                format_code = Some(val.to_owned());
            }
            "Format Description" if !val.is_empty() && format_desc.is_none() => {
                format_desc = Some(val.to_owned());
            }
            "Total Bytes" if total_bytes.is_none() => {
                total_bytes = val.parse::<u64>().ok();
            }
            "Compressed Bytes" if compressed_bytes.is_none() => {
                compressed_bytes = val.parse::<u64>().ok();
            }
            "Checksum Type" if !val.is_empty() && checksum_type.is_none() => {
                checksum_type = Some(val.to_owned());
            }
            "partition-scheme" if !val.is_empty() && partition_scheme.is_none() => {
                let normalized = val
                    .strip_suffix("_partition_scheme")
                    .unwrap_or(val)
                    .to_owned();
                partition_scheme = Some(normalized);
            }
            _ => {}
        }
    }

    let mut rows = Vec::new();
    match (format_code, format_desc) {
        (Some(code), Some(desc)) => rows.push(("FORMAT".to_owned(), format!("{code} · {desc}"))),
        (Some(code), None) => rows.push(("FORMAT".to_owned(), code)),
        (None, Some(desc)) => rows.push(("FORMAT".to_owned(), desc)),
        (None, None) => {}
    }
    if let Some(total) = total_bytes {
        rows.push(("UNCOMPRESSED".to_owned(), format_compact_bytes(total)));
    }
    if let Some(comp) = compressed_bytes {
        rows.push(("COMPRESSED".to_owned(), format_compact_bytes(comp)));
    }
    if let Some(csum) = checksum_type {
        rows.push(("CHECKSUM TYPE".to_owned(), csum));
    }
    if let Some(part) = partition_scheme {
        rows.push(("PARTITIONS".to_owned(), part));
    }
    rows
}

fn gcd_usize(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

pub(crate) fn find_tool_bin(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path).chain([
        std::path::PathBuf::from("/opt/homebrew/bin"),
        std::path::PathBuf::from("/usr/local/bin"),
        std::path::PathBuf::from("/usr/bin"),
    ]) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn qlmanage_thumbnail_png(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    let dir = tempfile::tempdir().ok()?;
    let status = std::process::Command::new("qlmanage")
        .arg("-t")
        .arg("-s")
        .arg(max_dim.to_string())
        .arg("-o")
        .arg(dir.path())
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let direct = dir.path().join(format!("{name}.png"));
    if direct.is_file() {
        return std::fs::read(direct).ok();
    }
    for entry in std::fs::read_dir(dir.path()).ok()?.flatten() {
        if entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            return std::fs::read(entry.path()).ok();
        }
    }
    None
}

/// Rasterizes an SVG file to PNG bytes (`rsvg-convert` preferred, `qlmanage -t` fallback on macOS).
pub fn render_svg_to_png_bytes(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    if let Some(rsvg) = find_tool_bin("rsvg-convert")
        && let Ok(out) = std::process::Command::new(rsvg)
            .args([
                "-a",
                "-w",
                &max_dim.to_string(),
                "-h",
                &max_dim.to_string(),
                "-f",
                "png",
            ])
            .arg(path)
            .output()
        && out.status.success()
        && !out.stdout.is_empty()
    {
        return Some(out.stdout);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(bytes) = qlmanage_thumbnail_png(path, max_dim) {
            return Some(bytes);
        }
    }
    None
}

/// Extracts intrinsic SVG width/height from `width`/`height` or `viewBox` attributes.
pub fn parse_svg_dimensions_str(svg: &str) -> Option<(usize, usize)> {
    let start = svg.find("<svg")?;
    let tag_end = svg[start..].find('>')? + start;
    let tag = &svg[start..tag_end];

    let parse_attr = |attr: &str| -> Option<f64> {
        let needle = format!("{attr}=");
        let idx = tag.find(&needle)?;
        let rest = &tag[idx + needle.len()..];
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        let raw = inner[..end].trim();
        let num_str = raw.trim_end_matches("px").trim();
        num_str.parse::<f64>().ok().filter(|v| *v > 0.0)
    };

    if let (Some(w), Some(h)) = (parse_attr("width"), parse_attr("height")) {
        return Some((w.round() as usize, h.round() as usize));
    }

    let vb_idx = tag.find("viewBox=")?;
    let rest = &tag[vb_idx + "viewBox=".len()..];
    let quote = rest.chars().next()?;
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    let nums: Vec<f64> = inner[..end]
        .split([' ', ',', '\t', '\n', '\r'])
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
        return Some((nums[2].round() as usize, nums[3].round() as usize));
    }
    None
}

/// Reads metadata rows for an SVG file (`DIMENSIONS`, `ASPECT RATIO`, `FORMAT`).
pub fn read_svg_metadata_rows(path: &Path) -> Vec<(String, String)> {
    let mut rows = vec![("FORMAT".to_owned(), "SVG · Scalable Vector Graphics".to_owned())];
    if let Ok(content) = std::fs::read_to_string(path)
        && let Some((w, h)) = parse_svg_dimensions_str(&content)
        && w > 0
        && h > 0
    {
        rows.insert(0, ("DIMENSIONS".to_owned(), format!("{w}×{h}")));
        let g = gcd_usize(w, h);
        rows.insert(1, ("ASPECT RATIO".to_owned(), format!("{}:{}", w / g, h / g)));
    }
    rows
}

/// Extracts the first video frame as PNG bytes (`ffmpeg` preferred, `qlmanage -t` fallback on macOS).
pub fn extract_video_first_frame_png(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    if let Some(ffmpeg) = find_tool_bin("ffmpeg") {
        let vf = format!(
            "scale='if(gte(iw,ih),min({max_dim},iw),-1)':'if(lt(iw,ih),min({max_dim},ih),-1)'"
        );
        if let Ok(out) = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &vf,
                "-f",
                "image2pipe",
                "-vcodec",
                "png",
                "-",
            ])
            .output()
            && out.status.success()
            && !out.stdout.is_empty()
        {
            return Some(out.stdout);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(bytes) = qlmanage_thumbnail_png(path, max_dim) {
            return Some(bytes);
        }
    }
    None
}

fn format_duration_text(seconds: f64) -> String {
    if seconds <= 0.0 {
        return "0.0 s".to_owned();
    }
    if seconds < 10.0 {
        return format!("{seconds:.1} s");
    }
    let total = seconds.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Parses `ffprobe -show_entries ...` key=value output (`[STREAM]` / `[FORMAT]` blocks) into [`VideoProbe`].
pub fn parse_ffprobe_output(text: &str) -> VideoProbe {
    let mut cur_type: Option<String> = None;
    let mut cur_codec: Option<String> = None;
    let mut cur_w: Option<usize> = None;
    let mut cur_h: Option<usize> = None;
    let mut cur_fps: Option<String> = None;
    let mut cur_sr: Option<String> = None;
    let mut cur_ch: Option<String> = None;

    let mut width = 0usize;
    let mut height = 0usize;
    let mut v_codec: Option<String> = None;
    let mut v_fps: Option<String> = None;
    let mut a_desc: Option<String> = None;
    let mut duration_sec: Option<f64> = None;
    let mut bitrate_bps: Option<u64> = None;
    let mut format_name: Option<String> = None;

    let flush_stream = |st: &mut Option<String>,
                        codec: &mut Option<String>,
                        w: &mut Option<usize>,
                        h: &mut Option<usize>,
                        fps: &mut Option<String>,
                        sr: &mut Option<String>,
                        ch: &mut Option<String>,
                        width: &mut usize,
                        height: &mut usize,
                        v_codec: &mut Option<String>,
                        v_fps: &mut Option<String>,
                        a_desc: &mut Option<String>| {
        match st.as_deref() {
            Some("video") if *width == 0 => {
                *width = w.unwrap_or(0);
                *height = h.unwrap_or(0);
                *v_codec = codec.take();
                *v_fps = fps.take();
            }
            Some("audio") if a_desc.is_none() => {
                let mut parts = Vec::new();
                if let Some(c) = codec.take() {
                    parts.push(c);
                }
                if let Some(rate) = sr.take() {
                    parts.push(format!("{rate} Hz"));
                }
                if let Some(chs) = ch.take() {
                    parts.push(format!("{chs} ch"));
                }
                if !parts.is_empty() {
                    *a_desc = Some(parts.join(" · "));
                }
            }
            _ => {}
        }
        *st = None;
        *codec = None;
        *w = None;
        *h = None;
        *fps = None;
        *sr = None;
        *ch = None;
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line == "[STREAM]" || line == "[/STREAM]" || line == "[FORMAT]" || line == "[/FORMAT]" {
            flush_stream(
                &mut cur_type,
                &mut cur_codec,
                &mut cur_w,
                &mut cur_h,
                &mut cur_fps,
                &mut cur_sr,
                &mut cur_ch,
                &mut width,
                &mut height,
                &mut v_codec,
                &mut v_fps,
                &mut a_desc,
            );
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        if v.is_empty() || v == "N/A" {
            continue;
        }
        match k {
            "codec_type" => cur_type = Some(v.to_owned()),
            "codec_name" => cur_codec = Some(v.to_owned()),
            "width" => cur_w = v.parse::<usize>().ok(),
            "height" => cur_h = v.parse::<usize>().ok(),
            "avg_frame_rate" => cur_fps = Some(v.to_owned()),
            "sample_rate" => cur_sr = Some(v.to_owned()),
            "channels" => cur_ch = Some(v.to_owned()),
            "duration" if duration_sec.is_none() => duration_sec = v.parse::<f64>().ok(),
            "bit_rate" if bitrate_bps.is_none() => bitrate_bps = v.parse::<u64>().ok(),
            "format_name" if format_name.is_none() => format_name = Some(v.to_owned()),
            _ => {}
        }
    }
    flush_stream(
        &mut cur_type,
        &mut cur_codec,
        &mut cur_w,
        &mut cur_h,
        &mut cur_fps,
        &mut cur_sr,
        &mut cur_ch,
        &mut width,
        &mut height,
        &mut v_codec,
        &mut v_fps,
        &mut a_desc,
    );

    let duration_text = duration_sec.map(format_duration_text);
    let mut rows = Vec::new();
    if width > 0 && height > 0 {
        rows.push(("DIMENSIONS".to_owned(), format!("{width}×{height}")));
        let g = gcd_usize(width, height);
        rows.push(("ASPECT RATIO".to_owned(), format!("{}:{}", width / g, height / g)));
    }
    if let Some(dur) = &duration_text {
        rows.push(("DURATION".to_owned(), dur.clone()));
    }
    if let Some(c) = &v_codec {
        rows.push(("VIDEO CODEC".to_owned(), c.to_uppercase()));
    }
    if let Some(fps_raw) = v_fps
        && let Some((num, den)) = fps_raw.split_once('/')
        && let (Ok(n), Ok(d)) = (num.parse::<f64>(), den.parse::<f64>())
        && d > 0.0
    {
        let fps = n / d;
        if fps > 0.0 {
            let txt = if (fps - fps.round()).abs() < 0.05 {
                format!("{} fps", fps.round() as u64)
            } else {
                format!("{fps:.2} fps")
            };
            rows.push(("FRAME RATE".to_owned(), txt));
        }
    }
    if let Some(audio) = a_desc {
        rows.push(("AUDIO".to_owned(), audio));
    }
    if let Some(bps) = bitrate_bps {
        let mbps = bps as f64 / 1_000_000.0;
        let txt = if mbps >= 1.0 {
            format!("{mbps:.1} Mbps")
        } else {
            format!("{} kbps", (bps / 1000).max(1))
        };
        rows.push(("BITRATE".to_owned(), txt));
    }
    if let Some(fmt) = format_name {
        rows.push(("CONTAINER".to_owned(), fmt));
    }

    VideoProbe {
        width,
        height,
        codec: v_codec,
        duration_text,
        rows,
    }
}

/// Probes video dimensions, codec, duration, and metadata rows using `ffprobe`.
pub fn read_video_probe(path: &Path) -> Option<VideoProbe> {
    let ffprobe = find_tool_bin("ffprobe")?;
    let out = std::process::Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels",
            "-show_entries",
            "format=format_name,duration,bit_rate",
            "-of",
            "default",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Some(parse_ffprobe_output(&stdout))
}

#[cfg(target_os = "macos")]
mod macos_imageio {
    use super::{DecodedPlatformImage, gcd_usize};
    use std::{
        ffi::{CStr, CString, c_void},
        path::Path,
        ptr,
    };

    const UTF8: u32 = 0x0800_0100;
    const CF_NUMBER_SINT64: isize = 4;
    const CF_NUMBER_FLOAT64: isize = 6;
    const ALPHA_PREMULTIPLIED_LAST_32_BIG: u32 = 1 | (4 << 12);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: *const c_void;

        fn CFURLCreateFromFileSystemRepresentation(
            alloc: *const c_void,
            buf: *const u8,
            len: isize,
            is_dir: u8,
        ) -> *const c_void;
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: u8,
        ) -> *const c_void;
        fn CFStringGetCString(
            s: *const c_void,
            buf: *mut i8,
            buf_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFNumberCreate(
            alloc: *const c_void,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> *const c_void;
        fn CFNumberGetValue(
            number: *const c_void,
            the_type: isize,
            value_ptr: *mut c_void,
        ) -> u8;
        fn CFDictionaryCreate(
            alloc: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
        fn CFGetTypeID(cf: *const c_void) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFArrayGetTypeID() -> usize;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: *const c_void;
        static kCGImageSourceThumbnailMaxPixelSize: *const c_void;
        static kCGImageSourceCreateThumbnailWithTransform: *const c_void;

        fn CGImageSourceCreateWithURL(url: *const c_void, options: *const c_void) -> *const c_void;
        fn CGImageSourceCopyPropertiesAtIndex(
            isrc: *const c_void,
            index: usize,
            options: *const c_void,
        ) -> *const c_void;
        fn CGImageSourceCreateThumbnailAtIndex(
            isrc: *const c_void,
            index: usize,
            options: *const c_void,
        ) -> *const c_void;
        fn CGImageSourceCreateImageAtIndex(
            isrc: *const c_void,
            index: usize,
            options: *const c_void,
        ) -> *const c_void;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGImageGetWidth(image: *const c_void) -> usize;
        fn CGImageGetHeight(image: *const c_void) -> usize;
        fn CGImageRelease(image: *const c_void);
        fn CGColorSpaceCreateDeviceRGB() -> *const c_void;
        fn CGColorSpaceRelease(space: *const c_void);
        fn CGBitmapContextCreate(
            data: *mut u8,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *const c_void,
            bitmap_info: u32,
        ) -> *const c_void;
        fn CGContextDrawImage(ctx: *const c_void, rect: CGRect, image: *const c_void);
        fn CGContextRelease(ctx: *const c_void);
    }

    struct CfOwned(*const c_void);
    impl Drop for CfOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    unsafe fn cf_str(s: &str) -> CfOwned {
        let p = unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                UTF8,
                0,
            )
        };
        CfOwned(p)
    }

    unsafe fn open_cg_source(path: &Path) -> Option<CfOwned> {
        let path_str = path.to_str()?;
        let c_path = CString::new(path_str).ok()?;
        let url = CfOwned(unsafe {
            CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                c_path.as_ptr().cast::<u8>(),
                c_path.as_bytes().len() as isize,
                0,
            )
        });
        if url.0.is_null() {
            return None;
        }
        let src = CfOwned(unsafe { CGImageSourceCreateWithURL(url.0, ptr::null()) });
        if src.0.is_null() { None } else { Some(src) }
    }

    unsafe fn cf_value_to_string(val: *const c_void) -> Option<String> {
        if val.is_null() {
            return None;
        }
        let tid = unsafe { CFGetTypeID(val) };
        if tid == unsafe { CFStringGetTypeID() } {
            let mut buf = [0i8; 1024];
            if unsafe { CFStringGetCString(val, buf.as_mut_ptr(), buf.len() as isize, UTF8) } != 0 {
                let s = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().ok()?.trim();
                if !s.is_empty() {
                    return Some(s.to_owned());
                }
            }
        } else if tid == unsafe { CFNumberGetTypeID() }
            && let Some(f) = unsafe { cf_value_to_f64(val) }
        {
            if (f - f.round()).abs() < 1e-9 {
                return Some(format!("{}", f.round() as i64));
            }
            return Some(format!("{f}"));
        }
        None
    }

    unsafe fn cf_value_to_f64(val: *const c_void) -> Option<f64> {
        if val.is_null() {
            return None;
        }
        if unsafe { CFGetTypeID(val) } != unsafe { CFNumberGetTypeID() } {
            return None;
        }
        let mut out = 0.0f64;
        let ok = unsafe { CFNumberGetValue(val, CF_NUMBER_FLOAT64, (&raw mut out).cast::<c_void>()) };
        (ok != 0 && out.is_finite()).then_some(out)
    }

    unsafe fn cf_value_to_i64(val: *const c_void) -> Option<i64> {
        if val.is_null() {
            return None;
        }
        if unsafe { CFGetTypeID(val) } != unsafe { CFNumberGetTypeID() } {
            return None;
        }
        let mut out = 0i64;
        let ok = unsafe { CFNumberGetValue(val, CF_NUMBER_SINT64, (&raw mut out).cast::<c_void>()) };
        (ok != 0).then_some(out)
    }

    unsafe fn dict_val(dict: *const c_void, key: &str) -> *const c_void {
        if dict.is_null() || unsafe { CFGetTypeID(dict) } != unsafe { CFDictionaryGetTypeID() } {
            return ptr::null();
        }
        let k = unsafe { cf_str(key) };
        if k.0.is_null() {
            return ptr::null();
        }
        unsafe { CFDictionaryGetValue(dict, k.0) }
    }

    unsafe fn dict_str(dict: *const c_void, key: &str) -> Option<String> {
        unsafe { cf_value_to_string(dict_val(dict, key)) }
    }

    unsafe fn dict_f64(dict: *const c_void, key: &str) -> Option<f64> {
        unsafe { cf_value_to_f64(dict_val(dict, key)) }
    }

    unsafe fn dict_i64(dict: *const c_void, key: &str) -> Option<i64> {
        unsafe { cf_value_to_i64(dict_val(dict, key)) }
    }

    unsafe fn dict_sub(dict: *const c_void, key: &str) -> *const c_void {
        let v = unsafe { dict_val(dict, key) };
        if !v.is_null() && unsafe { CFGetTypeID(v) } == unsafe { CFDictionaryGetTypeID() } {
            v
        } else {
            ptr::null()
        }
    }

    unsafe fn dict_first_array_str(dict: *const c_void, key: &str) -> Option<String> {
        let arr = unsafe { dict_val(dict, key) };
        if arr.is_null() || unsafe { CFGetTypeID(arr) } != unsafe { CFArrayGetTypeID() } {
            return None;
        }
        if unsafe { CFArrayGetCount(arr) } <= 0 {
            return None;
        }
        unsafe { cf_value_to_string(CFArrayGetValueAtIndex(arr, 0)) }
    }

    unsafe fn dict_array_f64s(dict: *const c_void, key: &str) -> Vec<f64> {
        let arr = unsafe { dict_val(dict, key) };
        if arr.is_null() || unsafe { CFGetTypeID(arr) } != unsafe { CFArrayGetTypeID() } {
            return Vec::new();
        }
        let n = unsafe { CFArrayGetCount(arr) };
        (0..n)
            .filter_map(|i| unsafe { cf_value_to_f64(CFArrayGetValueAtIndex(arr, i)) })
            .collect()
    }

    fn format_shutter(sec: f64, with_unit: bool) -> String {
        let core = if sec > 0.0 && sec < 0.5 {
            format!("1/{}", (1.0 / sec).round() as u64)
        } else if (sec - sec.round()).abs() < 0.05 {
            format!("{}", sec.round() as i64)
        } else {
            format!("{sec:.1}")
        };
        if with_unit {
            format!("{core} s")
        } else {
            core
        }
    }

    fn format_taken_date(raw: &str) -> String {
        // Converts EXIF "2026:06:07 21:26:12" -> "07.06.2026, 21:26"
        let trimmed = raw.trim();
        let Some((date_part, time_part)) = trimmed.split_once([' ', 'T']) else {
            return trimmed.to_owned();
        };
        let d_parts: Vec<&str> = date_part.split([':', '-']).collect();
        let t_parts: Vec<&str> = time_part.split(':').collect();
        if d_parts.len() == 3 && t_parts.len() >= 2 {
            format!(
                "{}.{}.{}, {}:{}",
                d_parts[2], d_parts[1], d_parts[0], t_parts[0], t_parts[1]
            )
        } else {
            trimmed.to_owned()
        }
    }

    fn map_exposure_program(code: i64) -> &'static str {
        match code {
            0 => "not defined",
            1 => "manual",
            2 => "normal program",
            3 => "aperture priority",
            4 => "shutter priority",
            5 => "creative program",
            6 => "action program",
            7 => "portrait mode",
            8 => "landscape mode",
            _ => "other",
        }
    }

    fn map_metering_mode(code: i64) -> &'static str {
        match code {
            0 => "unknown",
            1 => "average",
            2 => "center weighted average",
            3 => "spot",
            4 => "multi spot",
            5 => "pattern",
            6 => "partial",
            _ => "other",
        }
    }

    fn map_flash(code: i64) -> String {
        let fired = (code & 1) != 0;
        let ret = (code >> 1) & 3;
        let mode = (code >> 3) & 3;
        let mut parts = vec![if fired { "fired" } else { "not fired" }];
        match ret {
            1 | 2 => parts.push("no return light detection function"),
            3 => parts.push("return light detected"),
            _ => {}
        }
        if (code & 0x20) != 0 {
            parts.push("no flash function");
        }
        match mode {
            1 => parts.push("compulsory flash firing"),
            2 => parts.push("suppressed"),
            3 => parts.push("auto mode"),
            _ => {}
        }
        parts.join(", ")
    }

    pub(super) fn decode_image(path: &Path, max_dim: u32) -> Option<DecodedPlatformImage> {
        unsafe {
            let src = open_cg_source(path)?;
            let props = CfOwned(CGImageSourceCopyPropertiesAtIndex(src.0, 0, ptr::null()));
            let mut raw_w = dict_i64(props.0, "PixelWidth").unwrap_or(0).max(0) as usize;
            let mut raw_h = dict_i64(props.0, "PixelHeight").unwrap_or(0).max(0) as usize;
            let orient = dict_i64(props.0, "Orientation").unwrap_or(1);
            if matches!(orient, 5..=8) {
                std::mem::swap(&mut raw_w, &mut raw_h);
            }

            let max_px = max_dim as i64;
            let num = CfOwned(CFNumberCreate(
                ptr::null(),
                CF_NUMBER_SINT64,
                (&raw const max_px).cast::<c_void>(),
            ));
            let keys = [
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceThumbnailMaxPixelSize,
                kCGImageSourceCreateThumbnailWithTransform,
            ];
            let vals = [kCFBooleanTrue, num.0, kCFBooleanTrue];
            let opts = CfOwned(CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                keys.len() as isize,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            ));

            let mut cg_img = CGImageSourceCreateThumbnailAtIndex(src.0, 0, opts.0);
            if cg_img.is_null() {
                cg_img = CGImageSourceCreateImageAtIndex(src.0, 0, ptr::null());
            }
            if cg_img.is_null() {
                return None;
            }
            let tex_w = CGImageGetWidth(cg_img);
            let tex_h = CGImageGetHeight(cg_img);
            if tex_w == 0 || tex_h == 0 {
                CGImageRelease(cg_img);
                return None;
            }

            let orig_w = if raw_w > 0 { raw_w } else { tex_w };
            let orig_h = if raw_h > 0 { raw_h } else { tex_h };

            let cs = CGColorSpaceCreateDeviceRGB();
            if cs.is_null() {
                CGImageRelease(cg_img);
                return None;
            }
            let mut rgba = vec![0u8; tex_w * tex_h * 4];
            let ctx = CGBitmapContextCreate(
                rgba.as_mut_ptr(),
                tex_w,
                tex_h,
                8,
                tex_w * 4,
                cs,
                ALPHA_PREMULTIPLIED_LAST_32_BIG,
            );
            CGColorSpaceRelease(cs);
            if ctx.is_null() {
                CGImageRelease(cg_img);
                return None;
            }
            CGContextDrawImage(
                ctx,
                CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: tex_w as f64,
                        height: tex_h as f64,
                    },
                },
                cg_img,
            );
            CGContextRelease(ctx);
            CGImageRelease(cg_img);

            // Convert premultiplied RGBA -> straight RGBA for egui::ColorImage::from_rgba_unmultiplied.
            for px in rgba.chunks_exact_mut(4) {
                let a = px[3] as u16;
                if a > 0 && a < 255 {
                    px[0] = ((px[0] as u16 * 255) / a).min(255) as u8;
                    px[1] = ((px[1] as u16 * 255) / a).min(255) as u8;
                    px[2] = ((px[2] as u16 * 255) / a).min(255) as u8;
                }
            }

            Some(DecodedPlatformImage {
                orig_width: orig_w,
                orig_height: orig_h,
                tex_width: tex_w,
                tex_height: tex_h,
                rgba,
            })
        }
    }

    pub(super) fn extract_image_metadata_rows(path: &Path) -> Vec<(String, String)> {
        unsafe {
            let Some(src) = open_cg_source(path) else {
                return Vec::new();
            };
            let props = CfOwned(CGImageSourceCopyPropertiesAtIndex(src.0, 0, ptr::null()));
            if props.0.is_null() {
                return Vec::new();
            }
            let mut w = dict_i64(props.0, "PixelWidth").unwrap_or(0).max(0) as usize;
            let mut h = dict_i64(props.0, "PixelHeight").unwrap_or(0).max(0) as usize;
            if w == 0 || h == 0 {
                return Vec::new();
            }
            let orient = dict_i64(props.0, "Orientation").unwrap_or(1);
            if matches!(orient, 5..=8) {
                std::mem::swap(&mut w, &mut h);
            }

            let exif = dict_sub(props.0, "{Exif}");
            let tiff = dict_sub(props.0, "{TIFF}");
            let gps = dict_sub(props.0, "{GPS}");

            let mut rows = Vec::new();
            rows.push(("DIMENSIONS".to_owned(), format!("{w}×{h}")));
            rows.push((
                "MEGAPIXELS".to_owned(),
                format!("{:.1} MP", (w as f64 * h as f64) / 1_000_000.0),
            ));
            let g = gcd_usize(w, h);
            rows.push(("ASPECT RATIO".to_owned(), format!("{}:{}", w / g, h / g)));

            if let Some(prof) = dict_str(props.0, "ProfileName") {
                rows.push(("COLOR PROFILE".to_owned(), prof));
            }
            if let Some(model) = dict_str(props.0, "ColorModel") {
                rows.push(("COLOR MODEL".to_owned(), model));
            }
            if let Some(depth) = dict_str(props.0, "Depth") {
                rows.push(("BIT DEPTH".to_owned(), depth));
            }

            let iso_opt = dict_first_array_str(exif, "ISOSpeedRatings");
            let fnum_opt = dict_f64(exif, "FNumber");
            let exp_time_opt = dict_f64(exif, "ExposureTime");
            let lens_model = dict_str(exif, "LensModel");

            if let Some(iso) = &iso_opt {
                rows.push(("ISO".to_owned(), iso.clone()));
            }
            if let Some(fnum) = fnum_opt {
                rows.push(("APERTURE".to_owned(), format!("f/{fnum}")));
            }
            if let Some(sec) = exp_time_opt {
                rows.push(("SHUTTER SPEED".to_owned(), format_shutter(sec, true)));
            }

            let make = dict_str(tiff, "Make");
            let model = dict_str(tiff, "Model");
            match (make, model) {
                (Some(mk), Some(md)) => {
                    let cam = if md.to_ascii_lowercase().starts_with(&mk.to_ascii_lowercase()) {
                        md
                    } else {
                        format!("{mk} {md}")
                    };
                    rows.push(("CAMERA".to_owned(), cam));
                }
                (None, Some(md)) | (Some(md), None) => rows.push(("CAMERA".to_owned(), md)),
                _ => {}
            }
            if let Some(lens) = &lens_model {
                rows.push(("LENS".to_owned(), lens.clone()));
            }
            if let Some(dt) = dict_str(exif, "DateTimeOriginal") {
                rows.push(("TAKEN".to_owned(), format_taken_date(&dt)));
            }
            if iso_opt.is_some() || exp_time_opt.is_some() || fnum_opt.is_some() {
                let mut parts = Vec::new();
                if let Some(iso) = &iso_opt {
                    parts.push(format!("ISO {iso}"));
                }
                if let Some(sec) = exp_time_opt {
                    parts.push(format_shutter(sec, false));
                }
                if let Some(fnum) = fnum_opt {
                    parts.push(format!("f/{fnum:.1}"));
                }
                rows.push(("EXPOSURE".to_owned(), parts.join(" · ")));
            }
            if let Some(fl) = dict_f64(exif, "FocalLength") {
                rows.push(("FOCAL LENGTH".to_owned(), format!("{fl:.1} mm")));
            }
            if let Some(sw) = dict_str(tiff, "Software") {
                rows.push(("SOFTWARE".to_owned(), sw));
            }
            if let Some(bias) = dict_f64(exif, "ExposureBiasValue") {
                let s = if bias.abs() < 1e-6 {
                    "0 EV".to_owned()
                } else {
                    format!("{bias:+.1} EV")
                };
                rows.push(("EXPOSURE COMPENSATION".to_owned(), s));
            }
            if let Some(prog) = dict_i64(exif, "ExposureProgram") {
                rows.push(("EXPOSURE PROGRAM".to_owned(), map_exposure_program(prog).to_owned()));
            }
            if let Some(mm) = dict_i64(exif, "MeteringMode") {
                rows.push(("METERING MODE".to_owned(), map_metering_mode(mm).to_owned()));
            }
            if let Some(flash) = dict_i64(exif, "Flash") {
                rows.push(("FLASH".to_owned(), map_flash(flash)));
            }
            if let Some(wb) = dict_i64(exif, "WhiteBalance") {
                rows.push((
                    "WHITE BALANCE".to_owned(),
                    if wb == 0 {
                        "auto white balance".to_owned()
                    } else {
                        "manual white balance".to_owned()
                    },
                ));
            }
            if let Some(eq) = dict_i64(exif, "FocalLenIn35mmFilm") {
                rows.push(("35MM EQUIVALENT".to_owned(), format!("{eq} mm")));
            }
            let spec = dict_array_f64s(exif, "LensSpecification");
            if spec.len() >= 4 {
                rows.push((
                    "LENS SPECIFICATION".to_owned(),
                    format!("{}-{} mm, f/{}-{}", spec[0], spec[1], spec[2], spec[3]),
                ));
            }
            if let Some(lm) = dict_str(exif, "LensMake") {
                rows.push(("LENS MAKER".to_owned(), lm));
            }
            if let Some(tz) = dict_str(exif, "OffsetTimeOriginal").or_else(|| dict_str(exif, "OffsetTime")) {
                rows.push(("CAPTURE TIME ZONE".to_owned(), tz));
            }
            if let Some(alt) = dict_f64(gps, "Altitude") {
                let below = dict_i64(gps, "AltitudeRef").unwrap_or(0) == 1;
                let suffix = if below {
                    "meters below sea level"
                } else {
                    "meters above sea level"
                };
                rows.push(("GPS ALTITUDE".to_owned(), format!("{alt} {suffix}")));
            }
            if let Some(dpi_w) = dict_f64(props.0, "DPIWidth") {
                rows.push((
                    "HORIZONTAL RESOLUTION".to_owned(),
                    format!("{} pixels per inch", dpi_w.round() as i64),
                ));
            }
            if let Some(dpi_h) = dict_f64(props.0, "DPIHeight") {
                rows.push((
                    "VERTICAL RESOLUTION".to_owned(),
                    format!("{} pixels per inch", dpi_h.round() as i64),
                ));
            }
            if let Some(ru) = dict_i64(tiff, "ResolutionUnit") {
                let unit = match ru {
                    2 => "inch",
                    3 => "cm",
                    _ => "none",
                };
                rows.push(("RESOLUTION UNIT".to_owned(), unit.to_owned()));
            }
            if let Some(em) = dict_i64(exif, "ExposureMode") {
                let val = match em {
                    0 => "auto exposure",
                    1 => "manual exposure",
                    2 => "auto bracket",
                    _ => "other",
                };
                rows.push(("EXPOSURE MODE".to_owned(), val.to_owned()));
            }
            if let Some(lens) = lens_model {
                rows.push(("LENS MODEL".to_owned(), lens));
            }
            if let (Some(lat), Some(lon)) = (dict_f64(gps, "Latitude"), dict_f64(gps, "Longitude")) {
                let lat_ref = dict_str(gps, "LatitudeRef").unwrap_or_else(|| {
                    if lat < 0.0 { "S" } else { "N" }.to_owned()
                });
                let lon_ref = dict_str(gps, "LongitudeRef").unwrap_or_else(|| {
                    if lon < 0.0 { "W" } else { "E" }.to_owned()
                });
                rows.push((
                    "LOCATION".to_owned(),
                    format!("{:.4}°{}, {:.4}°{}", lat.abs(), lat_ref, lon.abs(), lon_ref),
                ));
            }
            rows
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_disk_image_path, is_image_metadata_path, parse_hdiutil_imageinfo};
    use std::path::Path;

    #[test]
    fn parses_hdiutil_imageinfo_output_into_disk_image_rows() {
        let sample = "\
Class Name: CUDIFDiskImage
Size Information:
\tTotal Bytes: 239075328
\tCompressed Bytes: 69206016
Checksum Type: CRC32
Format: UDZO
partitions:
\tpartition-scheme: GUID_partition_scheme
Format Description: UDIF read-only compressed (zlib)
";
        let rows = parse_hdiutil_imageinfo(sample);
        assert_eq!(
            rows,
            vec![
                ("FORMAT".to_owned(), "UDZO · UDIF read-only compressed (zlib)".to_owned()),
                ("UNCOMPRESSED".to_owned(), "228MB".to_owned()),
                ("COMPRESSED".to_owned(), "66MB".to_owned()),
                ("CHECKSUM TYPE".to_owned(), "CRC32".to_owned()),
                ("PARTITIONS".to_owned(), "GUID".to_owned()),
            ]
        );
        assert!(is_disk_image_path(Path::new("/tmp/Installer.DMG")));
        assert!(is_image_metadata_path(Path::new("/tmp/photo.HEIC")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decodes_and_extracts_metadata_via_macos_imageio() {
        // Build a minimal valid BMP on disk (pure Rust, no external files needed) and verify RGBA decode + metadata.
        let dir = tempfile::tempdir().unwrap();
        let bmp = dir.path().join("red.bmp");
        let mut data = vec![0u8; 54 + 4];
        let total_len = data.len() as u32;
        data[0..2].copy_from_slice(b"BM");
        data[2..6].copy_from_slice(&total_len.to_le_bytes());
        data[10..14].copy_from_slice(&54u32.to_le_bytes());
        data[14..18].copy_from_slice(&40u32.to_le_bytes());
        data[18..22].copy_from_slice(&1i32.to_le_bytes()); // width = 1
        data[22..26].copy_from_slice(&1i32.to_le_bytes()); // height = 1
        data[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes
        data[28..30].copy_from_slice(&32u16.to_le_bytes()); // 32-bit BGRA
        data[54..58].copy_from_slice(&[0, 0, 255, 255]); // red pixel (B, G, R, A)
        std::fs::write(&bmp, &data).unwrap();

        let dec = super::decode_image_with_platform(&bmp, 1280).expect("ImageIO decode");
        assert_eq!((dec.orig_width, dec.orig_height), (1, 1));
        assert_eq!((dec.tex_width, dec.tex_height), (1, 1));
        assert_eq!(dec.rgba, vec![255, 0, 0, 255]);

        let rows = super::read_image_metadata_rows(&bmp);
        assert!(rows.iter().any(|(k, v)| k == "DIMENSIONS" && v == "1×1"));
        assert!(rows.iter().any(|(k, v)| k == "ASPECT RATIO" && v == "1:1"));
    }

    #[test]
    fn parses_svg_dimensions_and_ffprobe_video_metadata() {
        let svg_wh = r#"<svg xmlns="http://www.w3.org/2000/svg" width="240px" height="120px">"#;
        assert_eq!(super::parse_svg_dimensions_str(svg_wh), Some((240, 120)));

        let svg_vb = r#"<svg viewBox="0 0 1920 1080" xmlns="http://www.w3.org/2000/svg">"#;
        assert_eq!(super::parse_svg_dimensions_str(svg_vb), Some((1920, 1080)));

        assert!(super::is_video_path(Path::new("/tmp/clip.MOV")));
        assert!(super::is_video_path(Path::new("/tmp/movie.mkv")));
        assert!(super::is_svg_path(Path::new("/tmp/logo.SVG")));
        assert!(super::is_image_metadata_path(Path::new("/tmp/raw.DNG")));

        let probe_txt = "\
[STREAM]
codec_name=h264
codec_type=video
width=1920
height=1080
avg_frame_rate=60/1
[/STREAM]
[STREAM]
codec_name=aac
codec_type=audio
sample_rate=48000
channels=2
[/STREAM]
[FORMAT]
format_name=mov,mp4,m4a
duration=14.200000
bit_rate=12400000
[/FORMAT]
";
        let probe = super::parse_ffprobe_output(probe_txt);
        assert_eq!((probe.width, probe.height), (1920, 1080));
        assert_eq!(probe.codec.as_deref(), Some("h264"));
        assert_eq!(probe.duration_text.as_deref(), Some("0:14"));
        assert!(probe.rows.iter().any(|(k, v)| k == "DIMENSIONS" && v == "1920×1080"));
        assert!(probe.rows.iter().any(|(k, v)| k == "FRAME RATE" && v == "60 fps"));
        assert!(probe.rows.iter().any(|(k, v)| k == "AUDIO" && v == "aac · 48000 Hz · 2 ch"));
    }
}
