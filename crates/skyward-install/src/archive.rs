//! Unpacking a zip archive into a new folder for the file manager: every
//! entry keeps its path under the folder, paths that try to leave it are
//! refused, and existing folders are never merged into or overwritten.

use anyhow::{bail, Context, Result};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

/// How far unpacking has come: bytes and files written, and entries seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtractProgress {
    pub bytes: u64,
    pub total_bytes: u64,
    pub finished: u64,
    pub total_entries: u64,
}

/// Unpacking stopped because the caller asked it to.
#[derive(Debug)]
pub struct ExtractCancelled;

impl fmt::Display for ExtractCancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unpacking was stopped")
    }
}

impl std::error::Error for ExtractCancelled {}

/// Unpack `archive` into `into`, which must not exist yet. `cancelled`
/// is asked between chunks; `progress` hears how far it has come.
pub fn extract_zip(
    archive: &Path,
    into: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(ExtractProgress),
) -> Result<(u64, u64)> {
    if into.exists() {
        bail!("{} already exists", into.display());
    }
    let file = File::open(archive).with_context(|| format!("open {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file).with_context(|| format!("read {}", archive.display()))?;
    let total_entries = zip.len() as u64;
    let mut total_bytes = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).with_context(|| format!("read entry {i} of {}", archive.display()))?;
        if !entry.is_dir() {
            total_bytes = total_bytes.saturating_add(entry.size());
        }
    }
    fs::create_dir_all(into).with_context(|| format!("make {}", into.display()))?;
    let mut bytes = 0u64;
    let mut finished = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for i in 0..zip.len() {
        if cancelled() {
            return Err(ExtractCancelled.into());
        }
        let mut entry = zip.by_index(i).with_context(|| format!("read entry {i} of {}", archive.display()))?;
        // Links are left out: an archive for the owner's own storage should
        // not be able to place links pointing outside the new folder.
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            continue;
        }
        let Some(name) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            bail!("the archive names a path outside its folder: {}", entry.name());
        };
        let target = into.join(&name);
        if entry.is_dir() {
            fs::create_dir_all(&target).with_context(|| format!("make {}", target.display()))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).with_context(|| format!("make {}", parent.display()))?;
        }
        let mut out = File::create(&target).with_context(|| format!("make {}", target.display()))?;
        loop {
            if cancelled() {
                return Err(ExtractCancelled.into());
            }
            let read = match entry.read(&mut buf) {
                Ok(0) => break,
                Ok(read) => read,
                Err(e) => return Err(e).with_context(|| format!("read {}", entry.name())),
            };
            out.write_all(&buf[..read]).with_context(|| format!("write {}", target.display()))?;
            bytes = bytes.saturating_add(read as u64);
            progress(ExtractProgress { bytes, total_bytes, finished, total_entries });
        }
        drop(out);
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777));
        }
        finished += 1;
        progress(ExtractProgress { bytes, total_bytes, finished, total_entries });
    }
    Ok((bytes, finished))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn archive(at: &Path) {
        let mut w = zip::ZipWriter::new(File::create(at).unwrap());
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        w.start_file("hello.txt", opts).unwrap();
        w.write_all(b"hello skyward").unwrap();
        w.add_directory("sub", opts).unwrap();
        w.start_file("sub/a.bin", opts).unwrap();
        w.write_all(&[1u8, 2, 3, 4]).unwrap();
        w.finish().unwrap();
    }

    #[test]
    fn every_entry_lands_under_the_new_folder_and_progress_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("pack.zip");
        archive(&zip);
        let into = dir.path().join("pack");
        let mut seen = Vec::new();
        let (bytes, files) = extract_zip(&zip, &into, &|| false, &mut |p| seen.push(p)).unwrap();
        assert_eq!((bytes, files), (17, 2));
        assert_eq!(fs::read(into.join("hello.txt")).unwrap(), b"hello skyward");
        assert_eq!(fs::read(into.join("sub/a.bin")).unwrap(), [1, 2, 3, 4]);
        let last = seen.last().unwrap();
        assert_eq!((last.finished, last.total_entries, last.bytes), (2, 3, 17));
    }

    #[test]
    fn an_existing_folder_is_not_touched_and_stopping_cancels() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("pack.zip");
        archive(&zip);
        let into = dir.path().join("pack");
        fs::create_dir(&into).unwrap();
        fs::write(into.join("hello.txt"), b"old").unwrap();
        let why = extract_zip(&zip, &into, &|| false, &mut |_| {}).unwrap_err();
        assert!(format!("{why:#}").contains("already exists"), "{why:#}");
        assert_eq!(fs::read(into.join("hello.txt")).unwrap(), b"old");
        fs::remove_dir_all(&into).unwrap();
        let why = extract_zip(&zip, &into, &|| true, &mut |_| {}).unwrap_err();
        assert!(why.is::<ExtractCancelled>(), "{why:#}");
    }
}
