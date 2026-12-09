//! Minimal pure-Rust ZIP central-directory reader and extractor over `flate2`.
//!
//! Limitations (callers fall back to external `unzip` on error):
//! - Supports Store (`0`) and Deflate (`8`) compression only.
//! - Rejects individual entries larger than 128 MiB (`MAX_ENTRY_BYTES`).
//! - Does not verify CRC-32 checksums or parse ZIP64 extra fields.

use anyhow::{Context, Result, bail, ensure};
use flate2::read::DeflateDecoder;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
};

const SIG_EOCD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const SIG_CD: u32 = 0x0201_4b50;
const SIG_LFH: u32 = 0x0403_4b50;

#[derive(Debug, Clone)]
struct ZipCentralEntry {
    name: String,
    method: u16,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
    is_dir: bool,
    encrypted: bool,
}

fn le_u16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_central_directory(file: &mut File) -> Result<Vec<ZipCentralEntry>> {
    let file_len = file.metadata()?.len();
    ensure!(file_len >= 22, "Not a valid ZIP archive");

    // End of Central Directory record can sit within the last 64 KiB + 22 bytes (max comment 65535).
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)?;

    let eocd_rel = (0..=tail_len - 22)
        .rev()
        .find(|&i| tail[i..i + 4] == SIG_EOCD)
        .context("ZIP End-of-Central-Directory record not found")?;

    let eocd = &tail[eocd_rel..];
    let total_entries = usize::from(le_u16(&eocd[10..12]));
    let cd_size = u64::from(le_u32(&eocd[12..16]));
    let cd_offset = u64::from(le_u32(&eocd[16..20]));

    ensure!(
        cd_offset != u64::from(u32::MAX) && cd_size != u64::from(u32::MAX),
        "ZIP64 archives require external tool fallback"
    );
    ensure!(cd_offset + cd_size <= file_len, "Corrupt ZIP central directory bounds");

    file.seek(SeekFrom::Start(cd_offset))?;
    let mut cd = vec![0u8; cd_size as usize];
    file.read_exact(&mut cd)?;

    let mut pos = 0usize;
    let mut entries = Vec::with_capacity(total_entries.min(4096));
    while pos + 46 <= cd.len() {
        ensure!(le_u32(&cd[pos..pos + 4]) == SIG_CD, "Invalid ZIP central directory entry");
        let flags = le_u16(&cd[pos + 8..pos + 10]);
        let method = le_u16(&cd[pos + 10..pos + 12]);
        let compressed_size = u64::from(le_u32(&cd[pos + 20..pos + 24]));
        let uncompressed_size = u64::from(le_u32(&cd[pos + 24..pos + 28]));
        let name_len = usize::from(le_u16(&cd[pos + 28..pos + 30]));
        let extra_len = usize::from(le_u16(&cd[pos + 30..pos + 32]));
        let comment_len = usize::from(le_u16(&cd[pos + 32..pos + 34]));
        let local_header_offset = u64::from(le_u32(&cd[pos + 42..pos + 46]));

        let name_start = pos + 46;
        let next = name_start + name_len + extra_len + comment_len;
        ensure!(next <= cd.len(), "Truncated ZIP central directory header");

        let raw_name = String::from_utf8_lossy(&cd[name_start..name_start + name_len]).into_owned();
        let is_dir = raw_name.ends_with('/');
        entries.push(ZipCentralEntry {
            name: raw_name,
            method,
            compressed_size,
            uncompressed_size,
            local_header_offset,
            is_dir,
            encrypted: (flags & 1) != 0,
        });
        pos = next;
    }

    Ok(entries)
}

fn read_entry_payload(file: &mut File, entry: &ZipCentralEntry) -> Result<Vec<u8>> {
    ensure!(!entry.encrypted, "Encrypted ZIP entries are not supported in built-in reader");
    ensure!(entry.uncompressed_size <= 128 * 1024 * 1024, "ZIP entry exceeds 128 MiB cap");

    file.seek(SeekFrom::Start(entry.local_header_offset))?;
    let mut lfh = [0u8; 30];
    file.read_exact(&mut lfh)?;
    ensure!(le_u32(&lfh[0..4]) == SIG_LFH, "Invalid ZIP local file header");

    let fname_len = u64::from(le_u16(&lfh[26..28]));
    let extra_len = u64::from(le_u16(&lfh[28..30]));
    file.seek(SeekFrom::Current((fname_len + extra_len) as i64))?;

    let mut limited = file.take(entry.compressed_size);
    let mut out = Vec::with_capacity(entry.uncompressed_size as usize);
    match entry.method {
        0 => {
            limited.read_to_end(&mut out)?;
        }
        8 => {
            let mut decoder = DeflateDecoder::new(limited);
            decoder.read_to_end(&mut out)?;
        }
        other => bail!("Unsupported ZIP compression method: {other}"),
    }
    Ok(out)
}

fn sanitize_relative_path(raw: &str) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for comp in Path::new(&raw.replace('\\', "/")).components() {
        match comp {
            Component::Normal(seg) => rel.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if rel.as_os_str().is_empty() {
        None
    } else {
        Some(rel)
    }
}

/// Lists up to `limit` entry paths in a ZIP archive using pure Rust.
pub fn list_zip_entries(path: &Path, limit: usize) -> Option<(Vec<String>, bool)> {
    let mut file = File::open(path).ok()?;
    let entries = read_central_directory(&mut file).ok()?;
    let mut out = Vec::new();
    let mut truncated = false;
    for entry in entries {
        if out.len() >= limit {
            truncated = true;
            break;
        }
        if !entry.name.is_empty() {
            out.push(entry.name);
        }
    }
    Some((out, truncated))
}

/// Reads a single member from a ZIP archive into UTF-8 text (Store or Deflate).
pub fn read_zip_member_utf8(path: &Path, member: &str) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let entries = read_central_directory(&mut file).ok()?;
    let target = entries.iter().find(|e| e.name == member)?;
    let bytes = read_entry_payload(&mut file, target).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Extracts all safe entries of a ZIP archive into `dest_dir` (Store & Deflate).
pub fn extract_zip_to_dir(archive: &Path, dest_dir: &Path) -> Result<()> {
    let mut file = File::open(archive)?;
    let entries = read_central_directory(&mut file)?;
    ensure!(!entries.is_empty(), "ZIP archive is empty");
    for entry in entries {
        let Some(rel) = sanitize_relative_path(&entry.name) else {
            continue;
        };
        let target = dest_dir.join(rel);
        if entry.is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = read_entry_payload(&mut file, &entry)?;
        fs::write(&target, bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{extract_zip_to_dir, list_zip_entries, read_zip_member_utf8};
    use flate2::{Compression, write::DeflateEncoder};
    use std::{fs, io::Write};

    fn make_test_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut zip = Vec::new();
        let mut central = Vec::new();

        for &(name, data, deflate) in entries {
            let offset = zip.len() as u32;
            let crc = crc_ieee32(data);
            let (method, payload): (u16, Vec<u8>) = if deflate {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data).unwrap();
                (8, enc.finish().unwrap())
            } else {
                (0, data.to_vec())
            };
            let comp_len = payload.len() as u32;
            let uncomp_len = data.len() as u32;
            let name_bytes = name.as_bytes();
            let name_len = name_bytes.len() as u16;

            // Local file header
            zip.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&method.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&crc.to_le_bytes());
            zip.extend_from_slice(&comp_len.to_le_bytes());
            zip.extend_from_slice(&uncomp_len.to_le_bytes());
            zip.extend_from_slice(&name_len.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(name_bytes);
            zip.extend_from_slice(&payload);

            // Central directory entry
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&comp_len.to_le_bytes());
            central.extend_from_slice(&uncomp_len.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = zip.len() as u32;
        let cd_size = central.len() as u32;
        let count = entries.len() as u16;
        zip.extend_from_slice(&central);

        // End of central directory
        zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&count.to_le_bytes());
        zip.extend_from_slice(&count.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_offset.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    fn crc_ieee32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    #[test]
    fn lists_reads_and_extracts_stored_and_deflated_zip_without_unzip_cli() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("demo.zip");
        let payload = make_test_zip(&[
            ("hello.txt", b"stored text", false),
            ("nested/doc.xml", b"<w:t>deflated xml payload</w:t>", true),
            ("../escape.txt", b"should not escape", false),
        ]);
        fs::write(&zip_path, payload).unwrap();

        let (listed, truncated) = list_zip_entries(&zip_path, 200).unwrap();
        assert!(!truncated);
        assert!(listed.contains(&"hello.txt".to_owned()));
        assert!(listed.contains(&"nested/doc.xml".to_owned()));

        let xml = read_zip_member_utf8(&zip_path, "nested/doc.xml").unwrap();
        assert_eq!(xml, "<w:t>deflated xml payload</w:t>");

        let out_dir = dir.path().join("extracted");
        fs::create_dir(&out_dir).unwrap();
        extract_zip_to_dir(&zip_path, &out_dir).unwrap();
        assert_eq!(fs::read_to_string(out_dir.join("hello.txt")).unwrap(), "stored text");
        assert_eq!(
            fs::read_to_string(out_dir.join("nested/doc.xml")).unwrap(),
            "<w:t>deflated xml payload</w:t>"
        );
        assert!(!dir.path().join("escape.txt").exists());
    }
}
