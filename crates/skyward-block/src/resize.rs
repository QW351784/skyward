//! Growing a filesystem to fill the partition it sits on, once that
//! partition's boundary has been made larger.
//!
//! `resize2fs` grows ext2/ext3/ext4 offline; the recovery's `resize.f2fs`
//! (a link to `fsck.f2fs` in Lineage's ramdisk) grows f2fs to the size of
//! its block device when no target size is given. Nothing is formatted or
//! moved, and a filesystem that cannot grow in place is refused.

use crate::tools::{self, Ran};
use anyhow::{bail, Result};
use std::path::Path;

const RESIZE_EXT: &str = "resize2fs";
const RESIZE_F2FS: &str = "resize.f2fs";

/// The program and its fixed options for growing `filesystem`, or why it
/// cannot be grown in place.
pub fn program_for(filesystem: &str) -> Result<(&'static str, &'static [&'static str])> {
    match filesystem {
        "ext2" | "ext3" | "ext4" => Ok((RESIZE_EXT, &[])),
        "f2fs" => Ok((RESIZE_F2FS, &[])),
        other => bail!("{other} cannot be grown in place; only ext4 and f2fs can"),
    }
}

/// Grow the filesystem on `device` to the whole block device. The partition
/// must be unmounted and its device writable. Gives the program's output; a
/// non-zero exit is an error carrying what the program said.
pub fn grow(device: &Path, filesystem: &str) -> Result<Ran> {
    let (name, options) = program_for(filesystem)?;
    let mut args: Vec<String> = options.iter().map(|o| o.to_string()).collect();
    args.push(tools::path(device)?);
    let ran = tools::find(name)?.run(&args)?;
    if ran.status != 0 {
        bail!("{name} ended with status {}: {}", ran.status, ran.said.trim());
    }
    Ok(ran)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ext_and_f2fs_have_their_own_growers_and_others_are_refused() {
        assert_eq!(program_for("ext4").unwrap(), ("resize2fs", &[][..]));
        assert_eq!(program_for("ext2").unwrap(), ("resize2fs", &[][..]));
        assert_eq!(program_for("f2fs").unwrap(), ("resize.f2fs", &[][..]));
        for fs in ["erofs", "vfat", "ntfs", ""] {
            let why = program_for(fs).unwrap_err().to_string();
            assert!(why.contains("cannot be grown in place"), "{fs}: {why}");
        }
    }
}