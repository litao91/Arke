// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Rename, index, file by type and collect. These functions only prepare previews.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::{Item, Transfer, check, check_folder, linked, list};
use crate::path::validate_file_name;

/// Batch rename rules, evaluated in selection order.
#[derive(Clone, Debug)]
pub enum Rename {
    /// Literal, case-sensitive replacement in the stem. Folders use the entire name.
    Pattern {
        /// Text before the stem.
        prefix: String,
        /// Leave empty for no replacement.
        find: String,
        /// Text to substitute.
        replace: String,
        /// Text after the stem.
        suffix: String,
        /// Append _01, _02, etc.
        sequence: bool,
    },
    /// Prepend an audit index to an intact file name.
    Index {
        /// Working-paper or project code.
        prefix: String,
        /// First index.
        start: u32,
        /// Minimum digits in the index, 1 through 6.
        digits: usize,
        /// Between index, optional date and original name.
        separator: String,
        /// Date in the local calendar, or empty.
        date: String,
    },
}

fn stem_ext(name: &str) -> (&str, &str) {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    (stem, &name[stem.len()..])
}

pub(super) fn validate(name: &str) -> io::Result<()> {
    validate_file_name(name).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
}

impl Rename {
    fn name(&self, item: &Item, offset: usize) -> io::Result<String> {
        let original = item.name();
        let name = match self {
            Self::Pattern {
                prefix,
                find,
                replace,
                suffix,
                sequence,
            } => {
                let (stem, ext) = if item.bytes.is_none() {
                    (original, "")
                } else {
                    stem_ext(original)
                };
                let changed = if find.is_empty() {
                    stem.to_owned()
                } else {
                    stem.replace(find, replace)
                };
                let number = if *sequence {
                    format!("_{:02}", offset + 1)
                } else {
                    String::new()
                };
                format!("{prefix}{changed}{suffix}{number}{ext}")
            }
            Self::Index {
                prefix,
                start,
                digits,
                separator,
                date,
            } => {
                if !(1..=6).contains(digits) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                let n = u32::try_from(offset)
                    .ok()
                    .and_then(|i| start.checked_add(i))
                    .ok_or(io::ErrorKind::InvalidInput)?;
                let dated = if date.is_empty() {
                    String::new()
                } else {
                    format!("{date}{separator}")
                };
                format!("{prefix}{n:0digits$}{separator}{dated}{original}")
            }
        };
        validate(&name)?;
        Ok(name)
    }
}

/// Windows names are case-insensitive. Check the planned names as well as unselected
/// neighbours before starting any part of a batch. Case-only renames are allowed.
pub fn rename(paths: &[PathBuf], rules: &Rename, cancel: &AtomicBool) -> io::Result<Vec<Transfer>> {
    let mut changes = Vec::new();
    let mut taken = HashSet::new();
    for (offset, path) in paths.iter().enumerate() {
        check(cancel)?;
        let meta = fs::symlink_metadata(path)?;
        if linked(&meta) || !(meta.is_file() || meta.is_dir()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let source = Item::from_meta(path.clone(), &meta);
        validate(source.name())?;
        let name = rules.name(&source, offset)?;
        if name == source.name() {
            continue;
        }
        let target = path.with_file_name(&name);
        if !taken.insert(target.to_string_lossy().to_lowercase())
            || (name.to_lowercase() != source.name().to_lowercase() && target.try_exists()?)
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                target.display().to_string(),
            ));
        }
        changes.push(Transfer { source, target });
    }
    Ok(changes)
}

fn category(path: &Path) -> usize {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xls" | "csv" | "xlsm" | "ods" => 0,
        "pdf" => 1,
        "docx" | "doc" | "pptx" | "ppt" | "rtf" | "odt" | "odp" => 2,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" | "avif" => 3,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" => 4,
        "txt" | "md" | "json" | "xml" | "py" | "ps1" | "js" | "html" | "css" | "log" | "rs"
        | "ts" => 5,
        "mp4" | "mov" | "avi" | "mkv" | "mp3" | "wav" | "flac" | "m4a" | "webm" => 6,
        _ => 7,
    }
}

/// Move only loose files, skipping names already filed. Folder names in order are
/// spreadsheets, PDF, documents, images, archives, text, media and other.
pub fn organize(
    root: &Path,
    folders: &[String; 8],
    cancel: &AtomicBool,
) -> io::Result<Vec<Transfer>> {
    let mut changes = Vec::new();
    for folder in folders {
        validate(folder)?;
        let path = root.join(folder);
        if path.try_exists()? {
            check_folder(&path)?;
        }
    }
    for source in list(root, false, None, cancel)? {
        if source.bytes.is_none() {
            continue;
        }
        let target = root
            .join(&folders[category(&source.path)])
            .join(source.name());
        if source.name().is_empty() || target.try_exists()? {
            continue;
        }
        changes.push(Transfer { source, target });
    }
    Ok(changes)
}

/// A destination may be new or inside the source. Resolve its parent before walking so
/// an existing collection cannot feed the next run, even via another spelling of its path.
pub fn collect_files(
    root: &Path,
    destination: &Path,
    extensions: &str,
    cancel: &AtomicBool,
) -> io::Result<Vec<Transfer>> {
    check(cancel)?;
    let root_real = root.canonicalize()?;
    let exists = destination.try_exists()?;
    let dest_real = if exists {
        check_folder(destination)?;
        destination.canonicalize()?
    } else {
        let parent = destination.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let leaf = destination
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(io::ErrorKind::InvalidInput)?;
        validate(leaf)?;
        parent.canonicalize()?.join(leaf)
    };
    if root_real.starts_with(&dest_real) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let skip = dest_real
        .strip_prefix(&root_real)
        .ok()
        .map(|rel| root.join(rel));
    let mut taken = HashSet::new();
    if exists {
        for entry in fs::read_dir(destination)? {
            check(cancel)?;
            taken.insert(entry?.file_name().to_string_lossy().to_lowercase());
        }
    }
    let filter: HashSet<_> = extensions
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '；'))
        .map(|s| s.trim_start_matches(['*', '.']).to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut counters = HashMap::<String, usize>::new();
    let mut changes = Vec::new();
    for source in list(root, true, skip.as_deref(), cancel)? {
        check(cancel)?;
        if source.bytes.is_none() {
            continue;
        }
        let (stem, ext) = stem_ext(source.name());
        if !filter.is_empty() && !filter.contains(&ext.trim_start_matches('.').to_lowercase()) {
            continue;
        }
        let mut name = source.name().to_owned();
        let next = counters.entry(name.to_lowercase()).or_default();
        while !taken.insert(name.to_lowercase()) {
            *next += 1;
            name = format!("{stem}_{next}{ext}");
        }
        validate(&name)?;
        changes.push(Transfer {
            source,
            target: destination.join(name),
        });
    }
    Ok(changes)
}
