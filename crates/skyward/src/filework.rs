//! Copying, moving, deleting and relabeling on a thread of its own, telling
//! the screen how far it has come.

use crate::relabel;
use anyhow::Result;
use sha2::{Digest, Sha256};
use skyward_files::{Cancelled, Clash, Ownership, Progress, Relabeling};
use std::fs::File;
use std::io::Read;
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most often how far the work has come is told.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

pub enum Task {
    Copy { from: Vec<PathBuf>, into: PathBuf, clash: Clash, ownership: Ownership },
    Move { from: Vec<PathBuf>, into: PathBuf, clash: Clash, ownership: Ownership },
    Delete { paths: Vec<PathBuf> },
    /// Unpack a zip archive into a new folder beside it.
    Extract { archive: PathBuf, into: PathBuf },
    /// Give the data partition's files the labels the rules in `rules`
    /// give them.
    Relabel { rules: Vec<PathBuf> },
    /// Read a file once and give its SHA-256 as lowercase hexadecimal.
    Hash { path: PathBuf },
    /// Read a zip archive through and check every entry's CRC.
    VerifyZip { path: PathBuf },
}

#[derive(Clone)]
pub enum End {
    Done,
    /// Stopped as asked.
    Stopped,
    Failed(String),
    /// The SHA-256 of the file read, in lowercase hexadecimal.
    Hashed(String),
    /// Every entry of a zip passed its CRC check, with what was checked.
    ZipChecked(skyward_install::ZipReport),
}

#[derive(Clone)]
pub enum Event {
    Progress(Progress),
    Relabeling(Relabeling),
    Ended(End),
}

pub struct Worker {
    cancel: Arc<AtomicBool>,
    /// The screen lets it go once the work has ended.
    worker: skyward_sys::worker::Worker<Event>,
}

impl Worker {
    pub fn start(task: Task) -> Result<Worker> {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let worker = skyward_sys::worker::Worker::start("files", move |tell| {
            let mut told = Instant::now() - PROGRESS_EVERY;
            let mut last = None;
            let mut report = |event: Event| {
                if told.elapsed() >= PROGRESS_EVERY {
                    told = Instant::now();
                    tell.tell(event.clone());
                }
                last = Some(event);
            };
            let mut progress = |p: Progress| report(Event::Progress(p));
            let ended: Result<End> = match task {
                Task::Copy { from, into, clash, ownership } => {
                    skyward_files::copy(&from, &into, clash, ownership, &stop, &mut progress).map(|_| End::Done)
                }
                Task::Move { from, into, clash, ownership } => {
                    skyward_files::move_into(&from, &into, clash, ownership, &stop, &mut progress).map(|_| End::Done)
                }
                Task::Delete { paths } => skyward_files::delete(&paths, &stop, &mut progress).map(|_| End::Done),
                Task::Extract { archive, into } => {
                    let mut p = |e: skyward_install::ExtractProgress| {
                        progress(Progress {
                            bytes: e.bytes,
                            total_bytes: e.total_bytes,
                            entries: e.finished,
                            total_entries: e.total_entries,
                            finished: e.finished,
                        });
                    };
                    skyward_install::extract_zip(&archive, &into, &|| stop.load(Ordering::Relaxed), &mut p).map(|_| End::Done)
                }
                Task::Relabel { rules } => relabel::run(&rules, &stop, &mut |r| report(Event::Relabeling(r))).map(|_| End::Done),
                Task::Hash { path } => hash_file(&path, &stop, &mut progress).map(End::Hashed),
                Task::VerifyZip { path } => {
                    let mut p = |e: skyward_install::ExtractProgress| {
                        progress(Progress {
                            bytes: e.bytes,
                            total_bytes: e.total_bytes,
                            entries: e.finished,
                            total_entries: e.total_entries,
                            finished: e.finished,
                        });
                    };
                    skyward_install::verify_zip(&path, &|| stop.load(Ordering::Relaxed), &mut p).map(End::ZipChecked)
                }
            };
            // Work that stops or fails shows how far it came in the end.
            if let Some(event) = last {
                tell.tell(event);
            }
            let end = match ended {
                Ok(end) => end,
                Err(e) if e.is::<Cancelled>() || e.is::<skyward_install::ExtractCancelled>() => End::Stopped,
                Err(e) => End::Failed(format!("{e:#}")),
            };
            tell.tell(Event::Ended(end));
        })?;
        Ok(Worker { cancel, worker })
    }

    /// Readable while events wait.
    pub fn fd(&self) -> RawFd {
        self.worker.fd()
    }

    /// The events since the last call.
    pub fn events(&self) -> Vec<Event> {
        self.worker.events()
    }

    /// Ask the work to stop; it does between two chunks of a file.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Read `path` once in 1 MiB pieces and give its SHA-256 as lowercase
/// hexadecimal, reporting how many bytes went in and stopping between
/// pieces when asked.
fn hash_file(path: &Path, stop: &AtomicBool, progress: &mut impl FnMut(Progress)) -> Result<String> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut done = 0u64;
    progress(Progress { bytes: 0, total_bytes: total, entries: 0, total_entries: 1, finished: 0 });
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Cancelled.into());
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(Progress { bytes: done, total_bytes: total, entries: 0, total_entries: 1, finished: 0 });
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashing_reads_a_file_and_stops_when_asked() {
        let path = std::env::temp_dir().join(format!("skyward-hash-test-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        let stop = AtomicBool::new(false);
        let mut last = None;
        let digest = hash_file(&path, &stop, &mut |p| last = Some(p)).unwrap();
        assert_eq!(digest, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(last.map(|p| (p.bytes, p.total_bytes)), Some((3, 3)));
        stop.store(true, Ordering::Relaxed);
        let err = hash_file(&path, &stop, &mut |_| {}).unwrap_err();
        assert!(err.is::<Cancelled>(), "{err:#}");
        std::fs::remove_file(&path).unwrap();
    }
}
