// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Directory differences and checksums for local files.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use super::{Item, check, chunks, linked, list};

/// SHA-256 for comparing file contents. Used by scans that need no legacy digest.
pub fn sha256(path: &Path, cancel: &AtomicBool) -> io::Result<String> {
    digest(path, None, cancel).map(|(_, hash)| hash)
}

/// Both checksums refer to the same bytes, even on slow or removable media.
pub struct FileChecksums {
    /// Metadata checked at the end of the read.
    pub item: Item,
    /// Lowercase hexadecimal SHA-256.
    pub sha256: String,
    /// MD5 for comparison with legacy inventories only.
    pub md5: String,
}

/// Compute both checksums in a single cancellable pass over a regular file.
pub fn file_checksums(path: &Path, cancel: &AtomicBool) -> io::Result<FileChecksums> {
    let mut legacy = md5::Context::new();
    let (item, sha256) = digest(path, Some(&mut legacy), cancel)?;
    Ok(FileChecksums {
        item,
        sha256,
        md5: format!("{:x}", legacy.finalize()),
    })
}

fn digest(
    path: &Path,
    mut legacy: Option<&mut md5::Context>,
    cancel: &AtomicBool,
) -> io::Result<(Item, String)> {
    check(cancel)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || linked(&meta) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let item = Item::from_meta(path.to_path_buf(), &meta);
    let mut file = File::open(path)?;
    let mut state = Sha256::new();
    chunks(&mut file, cancel, |buf| {
        state.update(buf);
        if let Some(md5) = &mut legacy {
            md5.consume(buf);
        }
        Ok(())
    })?;
    item.unchanged()?;
    Ok((item, crate::format::hex(&state.finalize())))
}

/// Files with identical length and SHA-256. Folders and unique sizes never need hashing.
/// Keep one member per group when choosing items to recycle.
#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    /// SHA-256 for rechecking before a recycle operation.
    pub digest: String,
    /// At least two files, sorted by path.
    pub files: Vec<Item>,
}

/// Group by size before doing any content reads. Results have a stable order even when the
/// file system enumerates a folder differently on each run.
pub fn duplicates(
    root: &Path,
    recursive: bool,
    cancel: &AtomicBool,
) -> io::Result<Vec<DuplicateGroup>> {
    let mut sizes = BTreeMap::<_, Vec<_>>::new();
    for item in list(root, recursive, None, cancel)? {
        if let Some(bytes) = item.bytes {
            sizes.entry(bytes).or_default().push(item);
        }
    }
    let mut groups = Vec::new();
    for items in sizes.into_values().rev().filter(|v| v.len() > 1) {
        let mut by_digest = BTreeMap::<_, Vec<_>>::new();
        for item in items {
            item.unchanged()?;
            let hash = sha256(&item.path, cancel)?;
            by_digest.entry(hash).or_default().push(item);
        }
        groups.extend(
            by_digest
                .into_iter()
                .filter(|(_, files)| files.len() > 1)
                .map(|(digest, files)| DuplicateGroup { digest, files }),
        );
    }
    Ok(groups)
}

/// One candidate for a one-way copy. The absence of a target means it was missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// A new file, new folder or a file newer than its counterpart.
    pub source: Item,
    /// Existing file to replace, if requested.
    pub existing: Option<Item>,
}

/// The same top-level decision as the pane comparison. A missing directory can be copied
/// in full. Existing directories are left alone, as are type mismatches and destination-only
/// files. The tolerance of two seconds accommodates FAT modification times.
pub fn sync_plan(
    source: &Path,
    destination: &Path,
    newer: bool,
    cancel: &AtomicBool,
) -> io::Result<Vec<Difference>> {
    let from = source.canonicalize()?;
    let to = destination.canonicalize()?;
    if from == to || to.starts_with(&from) || from.starts_with(&to) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut targets = BTreeMap::new();
    for entry in list(destination, false, None, cancel)? {
        targets.insert(entry.name().to_lowercase(), entry);
    }
    let mut changes = Vec::new();
    for item in list(source, false, None, cancel)? {
        check(cancel)?;
        if item.name().is_empty() {
            continue;
        }
        let existing = targets.get(&item.name().to_lowercase());
        if let Some(other) = existing {
            if !(newer
                && item.bytes.is_some()
                && other.bytes.is_some()
                && item
                    .modified
                    .zip(other.modified)
                    .and_then(|(a, b)| a.duration_since(b).ok())
                    .is_some_and(|age| age > Duration::from_secs(2)))
            {
                continue;
            }
        } else if !matches!(fs::symlink_metadata(destination.join(item.name())), Err(e) if e.kind() == io::ErrorKind::NotFound)
        {
            // An existing link, device or inaccessible path is never a missing file.
            continue;
        }
        changes.push(Difference {
            source: item,
            existing: existing.cloned(),
        });
    }
    Ok(changes)
}
