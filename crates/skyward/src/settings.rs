//! Where what the pages keep between starts lives: the settings, and the
//! WLAN networks joined with their passwords, each in a file of the
//! recovery's own on /metadata, which every phone here has, which needs no
//! screen lock to open, and which is there before the data partition opens,
//! in fastboot too. Skyward keeps /metadata read-only; it is writable only
//! while a file is written.

use anyhow::{Context, Result};
use skyward_block::mount;
use skyward_net::saved::SavedNetworks;
use skyward_ui::font::Fonts;
use skyward_ui::settings::{Kept, Settings};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const METADATA: &str = "/metadata";
const CACHE: &str = "/cache";
/// The networks joined. Their passwords are in it, so it is root's alone
/// to read and to write.
const NETWORKS_MODE: u32 = 0o600;

/// Where the recovery keeps its files on this phone: `/metadata`, where the
/// phone has that partition, and `/cache` on a phone that has none (the
/// Xiaomi MI 8, whose A-only retrofit layout never had /metadata). The cache
/// is mounted only while a file is read or written, and survives starts.
fn storage() -> (&'static str, &'static str) {
    if Path::new(skyward_block::BY_NAME).join("metadata").exists() {
        ("metadata", METADATA)
    } else {
        ("cache", CACHE)
    }
}

fn settings_file() -> String {
    format!("{}/skyward/settings.json", storage().1)
}

fn networks_file() -> String {
    format!("{}/skyward/networks.json", storage().1)
}

/// What the settings file holds. The recovery starts as well where it
/// cannot be read, as with /metadata damaged, so why goes to the kernel
/// log.
pub fn read() -> Result<Kept> {
    match with_metadata(read_file) {
        Ok(kept) => Ok(kept),
        Err(e) => {
            skyward_sys::kmsg(&format!("the settings were not read: {e:#}"))?;
            Ok(Kept::Unreadable)
        }
    }
}

fn read_file() -> Result<Kept> {
    let file = settings_file();
    match fs::read_to_string(&file) {
        Ok(text) => match Settings::read(&text) {
            Ok(settings) => Ok(Kept::Held(Box::new(settings))),
            Err(e) => {
                skyward_sys::kmsg(&format!("{file} does not read as settings, and is written afresh: {e:#}"))?;
                Ok(Kept::Nothing)
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kept::Nothing),
        Err(e) => Err(e).with_context(|| format!("read {file}")),
    }
}

/// What the file of networks holds, read as the settings are.
pub fn read_networks() -> Result<Kept<SavedNetworks>> {
    match with_metadata(read_networks_file) {
        Ok(kept) => Ok(kept),
        Err(e) => {
            skyward_sys::kmsg(&format!("the networks kept were not read: {e:#}"))?;
            Ok(Kept::Unreadable)
        }
    }
}

fn read_networks_file() -> Result<Kept<SavedNetworks>> {
    let file = networks_file();
    match fs::read_to_string(&file) {
        Ok(text) => match SavedNetworks::read(&text) {
            Ok(networks) => Ok(Kept::Held(Box::new(networks))),
            Err(e) => {
                skyward_sys::kmsg(&format!("{file} does not read as networks, and is written afresh: {e:#}"))?;
                Ok(Kept::Nothing)
            }
        },
        // A file is written even with no network to keep, so that one
        // missing later tells of a storage partition made afresh.
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kept::Nothing),
        Err(e) => Err(e).with_context(|| format!("read {file}")),
    }
}

/// Write `settings` whole: into a file beside theirs, flushed, then moved
/// over it, with /metadata writable only meanwhile.
pub fn write(settings: &Settings) -> Result<()> {
    let file = settings_file();
    write_whole(&file, settings.text().as_bytes(), None)
}

/// Write `networks` whole, as the settings are written, into a file no one
/// but root reads.
pub fn write_networks(networks: &SavedNetworks) -> Result<()> {
    let file = networks_file();
    write_whole(&file, networks.text().as_bytes(), Some(NETWORKS_MODE))
}

/// The rollback record of super's partition tables, kept beside the
/// settings on the same storage partition.
fn super_metadata_file() -> String {
    format!("{}/skyward/super-metadata.img", storage().1)
}

/// Read the super partition table backup, or nothing where none was made.
pub fn read_super_metadata() -> Result<Option<Vec<u8>>> {
    with_metadata(|| {
        let file = super_metadata_file();
        match fs::read(&file) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {file}")),
        }
    })
}

/// Write the super partition table backup whole, as the settings are
/// written: into a file beside it, flushed, then moved over it.
pub fn write_super_metadata(data: &[u8]) -> Result<()> {
    write_whole(&super_metadata_file(), data, None)
}

/// The largest custom interface font file accepted, in bytes.
pub const CUSTOM_FONT_MAX: u64 = 64 * 1024 * 1024;

/// The custom interface typeface kept beside the settings.
fn custom_font_file() -> String {
    format!("{}/skyward/custom-font.ttf", storage().1)
}

/// The custom interface typeface the settings ask for, read from the file
/// kept beside them; nothing where none was kept. The bytes are copied out
/// while the storage partition is mounted and the file is closed before it
/// is let go, so the unmount does not find it busy; the faces then live in
/// memory for the rest of the start.
pub fn load_custom_font(mono: &Path) -> Result<Option<Fonts>> {
    let data = with_metadata(|| {
        let file = custom_font_file();
        match fs::read(&file) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {file}")),
        }
    })?;
    match data {
        Some(data) => Fonts::load_owned(data, mono).map(Some).context("load the kept custom font"),
        None => Ok(None),
    }
}

/// Keep a copy of the custom interface typeface beside the settings, written
/// whole: into a file beside it, flushed, then moved over it.
pub fn write_custom_font(data: &[u8]) -> Result<()> {
    write_whole(&custom_font_file(), data, None)
}

/// Take away the kept custom interface typeface, if one is there.
pub fn remove_custom_font() -> Result<()> {
    with_metadata(|| {
        let root = Path::new(storage().1);
        mount::remount_writable(root, true)?;
        let file = custom_font_file();
        let removed = match fs::remove_file(&file) {
            Ok(()) => File::open(Path::new(&file).parent().expect("the font file is in a folder"))
                .and_then(|folder| folder.sync_all())
                .with_context(|| format!("sync the folder of {file}")),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("remove {file}")),
        };
        let back = mount::remount_writable(root, false);
        removed?;
        back
    })
}

fn write_whole(file: &str, data: &[u8], mode: Option<u32>) -> Result<()> {
    with_metadata(|| {
        let root = Path::new(storage().1);
        mount::remount_writable(root, true)?;
        let wrote = write_file(file, data, mode);
        let back = mount::remount_writable(root, false);
        wrote?;
        back
    })
}

/// Write `data` into a file beside `file`, then move it over `file`. With a
/// `mode`, the file is made anew with it, so that what an earlier write
/// left behind lends it no other.
fn write_file(file: &str, data: &[u8], mode: Option<u32>) -> Result<()> {
    let writing = format!("{file}.new");
    let folder = Path::new(file).parent().context("the settings file is in a folder")?;
    fs::create_dir_all(folder).with_context(|| format!("make {}", folder.display()))?;
    let mut made = match mode {
        None => File::create(&writing).with_context(|| format!("make {writing}"))?,
        Some(mode) => {
            match fs::remove_file(&writing) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e).with_context(|| format!("take away {writing}")),
                _ => {}
            }
            OpenOptions::new().write(true).create_new(true).mode(mode).open(&writing).with_context(|| format!("make {writing}"))?
        }
    };
    made.write_all(data).with_context(|| format!("write {writing}"))?;
    made.sync_all().with_context(|| format!("write {writing}"))?;
    fs::rename(&writing, file).with_context(|| format!("move {writing} over {file}"))?;
    File::open(folder).and_then(|folder| folder.sync_all()).with_context(|| format!("write {}", folder.display()))
}

/// Do `work` on the storage partition (`/metadata`, or `/cache` where the
/// phone has none), mounted read-only for the moment where it is not
/// mounted, as in fastboot, and taken away again after.
fn with_metadata<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    let (partition, path) = storage();
    let at = Path::new(path);
    if mount::is_mount_point(at)? {
        return work();
    }
    mount::mount_ro(&Path::new(skyward_block::BY_NAME).join(partition), at)?;
    let done = work();
    mount::umount(at)?;
    done
}
