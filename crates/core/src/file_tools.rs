// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Local folder tools. Scans and previews never write to disk. Call these on a worker.
//! Renames, synchronization and recycling go to the app's normal file operation machinery.

use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

mod inventory;
mod names;
mod scan;
pub use inventory::{Document, Inventory, audit_folders, create_document, export_csv, stamp};
pub use names::{Rename, collect_files, organize, rename};
pub use scan::{
    Difference, DuplicateGroup, FileChecksums, duplicates, file_checksums, sha256, sync_plan,
};

#[cfg(test)]
mod tests;

/// One entry as seen when a preview was built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Full path in the source folder.
    pub path: PathBuf,
    /// Folders have no byte count in a directory listing.
    pub bytes: Option<u64>,
    /// Used to compare files, with a tolerance for coarse timestamps.
    pub modified: Option<SystemTime>,
}

impl Item {
    fn from_meta(path: PathBuf, meta: &Metadata) -> Self {
        Self {
            path,
            bytes: meta.is_file().then_some(meta.len()),
            modified: meta.modified().ok(),
        }
    }

    /// The item name, including any extension.
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
    }

    /// Reject a preview if the source changed while it was on screen.
    pub fn unchanged(&self) -> io::Result<()> {
        let meta = fs::symlink_metadata(&self.path)?;
        if linked(&meta)
            || !(meta.is_file() || meta.is_dir())
            || self.modified != meta.modified().ok()
            || self.bytes != meta.is_file().then_some(meta.len())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

/// A proposed destination for one file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// Original item.
    pub source: Item,
    /// Full path, including a new name when needed.
    pub target: PathBuf,
}

fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Check a specific directory again before creating files in it. Never write through a
/// junction or symlink that replaced the destination while a preview was open.
pub fn check_folder(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !linked(&meta) {
        Ok(())
    } else {
        Err(io::ErrorKind::NotADirectory.into())
    }
}

/// Traverse regular files and directories only. Avoid reparse points, hard limits on
/// recursion depth and re-reading a previously collected output directory.
pub fn list(
    root: &Path,
    recursive: bool,
    skip: Option<&Path>,
    cancel: &AtomicBool,
) -> io::Result<Vec<Item>> {
    check_folder(root)?;
    let mut dirs = vec![root.to_path_buf()];
    let mut items = Vec::new();
    while let Some(dir) = dirs.pop() {
        check(cancel)?;
        for entry in fs::read_dir(dir)? {
            check(cancel)?;
            let entry = entry?;
            let path = entry.path();
            if skip == Some(path.as_path()) {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            if linked(&meta) || !(meta.is_file() || meta.is_dir()) {
                continue;
            }
            if recursive && meta.is_dir() {
                dirs.push(path.clone());
            }
            items.push(Item::from_meta(path, &meta));
        }
    }
    items.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(items)
}

/// Create a new file exclusively. A failed write must leave existing files untouched.
pub fn write_new(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let result = write(&mut file).and_then(|()| file.flush());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

/// Read a file incrementally. Both hashing and flat copies poll for cancellation during a
/// single large file, not just when moving on to another one.
fn chunks(
    file: &mut File,
    cancel: &AtomicBool,
    mut consume: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = vec![0; 256 * 1024];
    loop {
        check(cancel)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(());
        }
        consume(&buffer[..n])?;
    }
}

/// Make a single copy from a collection preview. Preserve the original's modification time
/// and never truncate a name taken by another file since the preview.
pub fn copy_collected(change: &Transfer, cancel: &AtomicBool) -> io::Result<()> {
    check(cancel)?;
    check_folder(change.target.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    change.source.unchanged()?;
    let mut original = File::open(&change.source.path)?;
    write_new(&change.target, |file| {
        chunks(&mut original, cancel, |bytes| file.write_all(bytes))?;
        change.source.unchanged()?;
        if let Some(time) = change.source.modified {
            file.set_modified(time)?;
        }
        Ok(())
    })
}
