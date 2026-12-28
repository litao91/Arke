// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Local file tool requests. Both preparing and applying a plan run on workers. The
//! main thread only displays the plan and dispatches native Arke operations.

use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arke_core::file_tools::{
    self as files, Difference, Document, DuplicateGroup, Inventory, Item, Rename, Transfer,
};
use arke_core::path::validate_file_name;

use super::{Tool, ToolEvent};
use crate::shell::{FileOp, Shell};

pub(super) type Tags = BTreeMap<PathBuf, Vec<String>>;

/// Files marked for recycling, indexed within each group of an immutable scan.
/// A group's remaining copies can be checked without scanning its visible rows.
#[derive(Clone, Default)]
pub(super) struct DuplicateChecks {
    by_group: BTreeMap<usize, HashSet<usize>>,
    count: usize,
}

impl DuplicateChecks {
    pub(super) fn len(&self) -> usize {
        self.count
    }

    pub(super) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn contains(&self, (group, file): (usize, usize)) -> bool {
        self.by_group
            .get(&group)
            .is_some_and(|files| files.contains(&file))
    }

    /// The last copy cannot be checked, but any checked copy can be unchecked.
    pub(super) fn can_check(&self, (group, file): (usize, usize), copies: usize) -> bool {
        file < copies
            && self.by_group.get(&group).map_or(copies > 1, |files| {
                files.len() + 1 < copies || files.contains(&file)
            })
    }

    pub(super) fn set(&mut self, key @ (group, file): (usize, usize), copies: usize, wanted: bool) {
        if wanted {
            if self.can_check(key, copies) && self.by_group.entry(group).or_default().insert(file) {
                self.count += 1;
            }
        } else if let Some(files) = self.by_group.get_mut(&group)
            && files.remove(&file)
        {
            self.count -= 1;
            if files.is_empty() {
                self.by_group.remove(&group);
            }
        }
    }
}

/// A snapshot of the folder, selection and form. Changing tabs, panes or selection cannot
/// redirect the operation after the user has reviewed its paths.
pub(super) struct Request {
    pub tool: Tool,
    pub folder: PathBuf,
    pub pair: Option<[PathBuf; 2]>,
    pub selected: Vec<PathBuf>,
    pub fields: Vec<String>,
    pub flags: [bool; 2],
    pub stamp: String,
    pub tags: Tags,
}

pub(super) enum Plan {
    Sync {
        changes: Vec<Difference>,
        destination: PathBuf,
    },
    Rename(Vec<Transfer>),
    Organize(Vec<Transfer>),
    Collect(Vec<Transfer>),
    Duplicates {
        groups: Vec<DuplicateGroup>,
        rows: Vec<(usize, usize)>,
    },
    Export {
        kind: Inventory,
        root: PathBuf,
        target: PathBuf,
        items: Vec<Item>,
        tags: Tags,
    },
    Document(PathBuf, Document),
    Folders(Vec<PathBuf>),
    Report {
        lines: Vec<String>,
        save: Option<PathBuf>,
    },
}

impl Plan {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Rename(changes) | Self::Organize(changes) | Self::Collect(changes) => {
                changes.len()
            }
            Self::Sync { changes, .. } => changes.len(),
            Self::Duplicates { rows, .. } => rows.len(),
            Self::Export { items, .. } => items.len(),
            Self::Document(..) => 1,
            Self::Folders(paths) => paths.len(),
            Self::Report { lines, .. } => lines.len(),
        }
    }

    pub(super) fn target(&self) -> Option<&Path> {
        match self {
            Self::Export { target, .. } | Self::Document(target, _) => Some(target),
            _ => None,
        }
    }

    pub(super) fn line(&self, i: usize, root: &Path) -> String {
        let relative = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
        match self {
            Self::Rename(changes) | Self::Organize(changes) | Self::Collect(changes) => {
                let t = &changes[i];
                format!("{}   →   {}", relative(&t.source.path), relative(&t.target))
            }
            Self::Sync { changes, .. } => {
                let change = &changes[i];
                let tag = if change.existing.is_none() {
                    t!("tools.missing")
                } else {
                    t!("tools.newer")
                };
                format!("{tag}   ·   {}", change.source.name())
            }
            Self::Duplicates { groups, rows } => {
                let (group, file) = rows[i];
                let item = &groups[group].files[file];
                format!(
                    "#{}   ·   {}   ·   {}",
                    group + 1,
                    arke_core::format::format_size(item.bytes.unwrap_or_default()),
                    relative(&item.path)
                )
            }
            Self::Export { items, .. } => relative(&items[i].path),
            Self::Document(path, _) => relative(path),
            Self::Folders(paths) => relative(&paths[i]),
            Self::Report { lines, .. } => lines[i].clone(),
        }
    }

    /// Rows are grouped in the same order as the scan. On a tie keep the first path
    /// in that order, even if the filesystem reports no modification times.
    pub(super) fn redundant_copies(&self) -> DuplicateChecks {
        let mut selected = DuplicateChecks::default();
        if let Self::Duplicates { groups, .. } = self {
            for (g, group) in groups.iter().enumerate() {
                let files = &group.files;
                let keep = (0..files.len()).rev().max_by_key(|&i| files[i].modified);
                for i in 0..files.len() {
                    if Some(i) != keep {
                        selected.set((g, i), files.len(), true);
                    }
                }
            }
        }
        selected
    }
}

fn local(path: &Path) -> bool {
    path.is_absolute() && !arke_core::site::off_disk(path)
}

fn group_tags(root: &Path, tags: Tags) -> Vec<String> {
    let mut by_tag: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (path, labels) in tags {
        if let Ok(rel) = path.strip_prefix(root) {
            for label in labels {
                by_tag
                    .entry(label)
                    .or_default()
                    .push(rel.display().to_string());
            }
        }
    }
    let mut lines = Vec::new();
    for (label, paths) in by_tag {
        lines.push(format!("## {label} ({})", paths.len()));
        lines.extend(
            paths
                .into_iter()
                .enumerate()
                .map(|(i, path)| format!("{}. {path}", i + 1)),
        );
    }
    if !lines.is_empty() {
        lines.insert(0, root.display().to_string());
    }
    lines
}

fn report(lines: Vec<String>) -> Plan {
    Plan::Report { lines, save: None }
}

#[cfg(windows)]
fn locks(paths: &[PathBuf]) -> io::Result<Plan> {
    let mut lines = Vec::new();
    for path in paths {
        for holder in crate::platform::sys::programs_using(path) {
            lines.push(format!(
                "{}   ·   PID {}   ·   {}",
                holder.app,
                holder.pid,
                path.display()
            ));
        }
    }
    Ok(report(lines))
}

#[cfg(not(windows))]
fn locks(_: &[PathBuf]) -> io::Result<Plan> {
    Err(io::ErrorKind::Unsupported.into())
}

fn checksums(
    paths: &[PathBuf],
    expected: &str,
    shell: &dyn Shell,
    cancel: &AtomicBool,
) -> io::Result<Plan> {
    let mut lines = Vec::new();
    let mut first = None;
    let mut same = true;
    let expected = expected.trim();
    for path in paths {
        let files::FileChecksums {
            item,
            sha256: sha,
            md5,
        } = files::file_checksums(path, cancel)?;
        if let Some(value) = &first {
            same &= value == &sha;
        } else {
            first = Some(sha.clone());
        }
        if !expected.is_empty() {
            same &= sha.eq_ignore_ascii_case(expected) || md5.eq_ignore_ascii_case(expected);
        }
        lines.push(path.display().to_string());
        let size = arke_core::format::format_size(item.bytes.unwrap_or_default());
        lines.push(
            item.modified
                .and_then(|time| shell.local_parts(time))
                .map_or_else(
                    || size.clone(),
                    |[y, m, d, h, min, s]| {
                        format!("{size}   ·   {y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}")
                    },
                ),
        );
        lines.push(format!("SHA-256   {sha}"));
        lines.push(format!("MD5   {md5}"));
    }
    if paths.len() > 1 || !expected.is_empty() {
        let verdict = if same {
            t!("tools.match")
        } else {
            t!("tools.different")
        };
        lines.insert(0, verdict.into_owned());
    }
    Ok(report(lines))
}

impl Request {
    #[expect(
        clippy::too_many_lines,
        reason = "Each tool has its own preview rules in this exhaustive dispatch"
    )]
    pub(super) fn prepare(mut self, shell: &dyn Shell, cancel: &AtomicBool) -> io::Result<Plan> {
        let root = &self.folder;
        if !local(root) || self.selected.iter().any(|p| !local(p)) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let [one, two] = self.flags;
        let field = |n| self.fields.get(n).map_or("", String::as_str);
        let date = self.stamp.get(..8).unwrap_or_default();
        let output = |label: &str, ext: &str| root.join(format!("{label}_{}.{ext}", self.stamp));
        match self.tool {
            Tool::All => Err(io::ErrorKind::InvalidInput.into()),
            Tool::Names => Ok(report(
                self.selected
                    .iter()
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .collect(),
            )),
            Tool::Sync => {
                let [mut source, mut destination] = self.pair.ok_or(io::ErrorKind::InvalidInput)?;
                if one {
                    std::mem::swap(&mut source, &mut destination);
                }
                if !local(&source) || !local(&destination) {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                let changes = files::sync_plan(&source, &destination, two, cancel)?;
                Ok(Plan::Sync {
                    changes,
                    destination,
                })
            }
            Tool::Duplicates => {
                let groups = files::duplicates(root, one, cancel)?;
                let rows = groups
                    .iter()
                    .enumerate()
                    .flat_map(|(g, group)| (0..group.files.len()).map(move |f| (g, f)))
                    .collect();
                Ok(Plan::Duplicates { groups, rows })
            }
            Tool::Collect => {
                let dest = PathBuf::from(field(0).trim());
                if !local(&dest) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                files::collect_files(root, &dest, field(1), cancel).map(Plan::Collect)
            }
            Tool::Organize => {
                let names = [
                    t!("tools.sheets"),
                    t!("tools.pdf"),
                    t!("tools.documents"),
                    t!("tools.images"),
                    t!("tools.archives"),
                    t!("tools.text"),
                    t!("tools.media"),
                    t!("tools.other"),
                ]
                .map(std::borrow::Cow::into_owned);
                files::organize(root, &names, cancel).map(Plan::Organize)
            }
            Tool::Rename | Tool::Index => {
                let rules = if self.tool == Tool::Index {
                    Rename::Index {
                        prefix: field(0).into(),
                        start: field(1)
                            .trim()
                            .parse()
                            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?,
                        digits: field(2)
                            .trim()
                            .parse()
                            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?,
                        separator: field(3).into(),
                        date: if one { date.into() } else { String::new() },
                    }
                } else {
                    Rename::Pattern {
                        prefix: if one {
                            format!("{date}_{}", field(0))
                        } else {
                            field(0).into()
                        },
                        find: field(1).into(),
                        replace: field(2).into(),
                        suffix: field(3).into(),
                        sequence: two,
                    }
                };
                files::rename(&self.selected, &rules, cancel).map(Plan::Rename)
            }
            Tool::Word | Tool::Excel => {
                let kind = if self.tool == Tool::Word {
                    Document::Word
                } else {
                    Document::Excel
                };
                let mut name = field(0).trim().to_owned();
                validate_file_name(&name).map_err(io::Error::other)?;
                if !name.to_ascii_lowercase().ends_with(kind.extension()) {
                    name.push_str(kind.extension());
                }
                validate_file_name(&name).map_err(io::Error::other)?;
                let path = root.join(name);
                if path.try_exists()? {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                Ok(Plan::Document(path, kind))
            }
            Tool::Directory | Tool::Inventory => {
                let mut items = files::list(root, one, None, cancel)?;
                let (kind, target) = if self.tool == Tool::Inventory {
                    items.retain(|i| i.bytes.is_some());
                    (Inventory::Audit { hash: two }, output("PBC", "csv"))
                } else {
                    (Inventory::Directory, output("Files", "csv"))
                };
                Ok(Plan::Export {
                    kind,
                    root: self.folder,
                    target,
                    items,
                    tags: self.tags,
                })
            }
            Tool::Folders => {
                let mut wanted = Vec::new();
                for path in files::audit_folders(root, field(0))? {
                    if path.try_exists()? {
                        files::check_folder(&path)?;
                    } else {
                        wanted.push(path);
                    }
                }
                Ok(Plan::Folders(wanted))
            }
            Tool::Tags => Ok(Plan::Report {
                lines: group_tags(root, self.tags),
                save: Some(output("Tags", "txt")),
            }),
            Tool::Checksums => checksums(&self.selected, field(0), shell, cancel),
            Tool::Locks => {
                if self.selected.is_empty() {
                    self.selected.push(self.folder);
                }
                locks(&self.selected)
            }
        }
    }
}

fn ensure_dir(path: &Path) -> io::Result<()> {
    if !path.try_exists()? {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        files::check_folder(parent)?;
        std::fs::create_dir(path)?;
    }
    files::check_folder(path)
}

fn unchanged(cancel: &AtomicBool, source: &Item) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    source.unchanged()
}

fn validate_duplicates(
    groups: &[DuplicateGroup],
    checked: &DuplicateChecks,
    cancel: &AtomicBool,
) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for (&g, chosen) in &checked.by_group {
        let group = groups.get(g).ok_or(io::ErrorKind::InvalidInput)?;
        if chosen.iter().any(|&f| f >= group.files.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut kept = false;
        for (f, file) in group.files.iter().enumerate() {
            let recycle = chosen.contains(&f);
            if kept && !recycle {
                continue;
            }
            unchanged(cancel, file)?;
            if files::sha256(&file.path, cancel)? != group.digest {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if recycle {
                paths.push(file.path.clone());
            } else {
                kept = true;
            }
        }
        if !kept {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    Ok(paths)
}

impl Plan {
    /// Applying returns work that must pass through Arke (copy conflicts, undo, recycling), or
    /// the files we created exclusively. A partial collection can still be undone.
    #[expect(
        clippy::too_many_lines,
        reason = "Each preview variant has its validation and operation in one arm"
    )]
    pub(super) fn apply(
        &self,
        selection: &DuplicateChecks,
        shell: &Arc<dyn Shell>,
        cancel: &AtomicBool,
    ) -> io::Result<ToolEvent> {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match self {
            Self::Rename(changes) => {
                let mut items = Vec::new();
                for change in changes {
                    unchanged(cancel, &change.source)?;
                    let name = change
                        .target
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or(io::ErrorKind::InvalidInput)?;
                    if name.to_lowercase() != change.source.name().to_lowercase()
                        && change.target.try_exists()?
                    {
                        return Err(io::ErrorKind::AlreadyExists.into());
                    }
                    items.push((change.source.path.clone(), name.to_owned()));
                }
                Ok(ToolEvent::Run(vec![FileOp::RenameMany { items }]))
            }
            Self::Sync {
                changes,
                destination,
            } => {
                files::check_folder(destination)?;
                let mut sources = Vec::new();
                for change in changes {
                    unchanged(cancel, &change.source)?;
                    if let Some(existing) = &change.existing {
                        existing.unchanged()?;
                    } else if destination.join(change.source.name()).try_exists()? {
                        return Err(io::ErrorKind::AlreadyExists.into());
                    }
                    sources.push(change.source.path.clone());
                }
                Ok(ToolEvent::Run(vec![FileOp::Copy {
                    sources,
                    dest: destination.clone(),
                }]))
            }
            Self::Organize(changes) => {
                let mut dirs = BTreeMap::<PathBuf, Vec<PathBuf>>::new();
                for change in changes {
                    unchanged(cancel, &change.source)?;
                    if change.target.try_exists()? {
                        return Err(io::ErrorKind::AlreadyExists.into());
                    }
                    let parent = change.target.parent().ok_or(io::ErrorKind::InvalidInput)?;
                    dirs.entry(parent.to_path_buf())
                        .or_default()
                        .push(change.source.path.clone());
                }
                for dir in dirs.keys() {
                    ensure_dir(dir)?;
                }
                let ops = dirs
                    .into_iter()
                    .map(|(dest, sources)| FileOp::Move { sources, dest })
                    .collect();
                Ok(ToolEvent::Run(ops))
            }
            Self::Duplicates { groups, .. } => {
                validate_duplicates(groups, selection, cancel).map(ToolEvent::Recycle)
            }
            Self::Collect(changes) => {
                let dest = changes
                    .first()
                    .and_then(|t| t.target.parent())
                    .ok_or(io::ErrorKind::InvalidInput)?;
                ensure_dir(dest)?;
                let mut made = Vec::new();
                for change in changes {
                    if let Err(err) = files::copy_collected(change, cancel) {
                        return Ok(ToolEvent::Changed {
                            made,
                            problem: Some(format!("{} — {err}", change.target.display())),
                        });
                    }
                    made.push(change.target.clone());
                }
                Ok(ToolEvent::Changed {
                    made,
                    problem: None,
                })
            }
            Self::Export {
                kind,
                root,
                target,
                items,
                tags,
            } => {
                files::check_folder(root)?;
                files::export_csv(
                    target,
                    root,
                    items,
                    *kind,
                    |path| {
                        tags.get(path)
                            .map_or_else(String::new, |labels| labels.join(" / "))
                    },
                    |time| shell.local_parts(time),
                    cancel,
                )?;
                Ok(ToolEvent::created(target))
            }
            Self::Document(path, kind) => {
                files::check_folder(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
                files::create_document(path, *kind)?;
                Ok(ToolEvent::created(path))
            }
            Self::Folders(paths) => {
                for path in paths {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    ensure_dir(path)?;
                }
                // The template can merge into an existing project. Never undo by removing
                // an entire tree that someone may have populated in the meantime.
                Ok(ToolEvent::Changed {
                    made: Vec::new(),
                    problem: None,
                })
            }
            Self::Report { lines, save } => {
                let path = save.as_ref().ok_or(io::ErrorKind::InvalidInput)?;
                files::write_new(path, |f| {
                    f.write_all(b"\xef\xbb\xbf")?;
                    for line in lines {
                        writeln!(f, "{line}\r")?;
                    }
                    Ok(())
                })?;
                Ok(ToolEvent::created(path))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_duplicates_are_eligible_for_recycling() {
        let root = tempfile::tempdir().unwrap();
        let files = ["a", "b", "c"].map(|s| root.path().join(s));
        for path in &files {
            std::fs::write(path, "abc").unwrap();
        }
        let stop = AtomicBool::new(false);
        let groups = files::duplicates(root.path(), false, &stop).unwrap();
        let mut selected = DuplicateChecks::default();
        selected.set((0, 0), 3, true);
        selected.set((0, 2), 3, true);
        let validate = |checked: &DuplicateChecks| validate_duplicates(&groups, checked, &stop);
        assert_eq!(
            validate(&selected).unwrap(),
            [files[0].clone(), files[2].clone()]
        );
        // Reject invalid or stale choices independently of the dialog's safeguards.
        for (group, file) in [(0, 1), (0, 3), (1, 0)] {
            let mut invalid = selected.clone();
            invalid.by_group.entry(group).or_default().insert(file);
            assert!(validate(&invalid).is_err());
        }
        // Even a change with identical size and timestamp must invalidate the plan.
        let kept = &files[1];
        let time = kept.metadata().unwrap().modified().unwrap();
        std::fs::write(kept, "xyz").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(kept)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(validate(&selected).is_err());
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"abc");
    }

    #[test]
    fn duplicate_checks_keep_the_last_copy_and_ignore_repeated_events() {
        let mut selected = DuplicateChecks::default();
        for file in [0, 0, 3, 2, 1] {
            selected.set((0, file), 3, true);
        }
        assert_eq!(selected.len(), 2);
        assert!(selected.can_check((0, 0), 3));
        assert!(!selected.can_check((0, 1), 3));
        assert!(!selected.can_check((1, 0), 1));
        for file in [0, 0, 2] {
            selected.set((0, file), 3, false);
        }
        assert!(selected.is_empty());
        assert!(selected.by_group.is_empty());
        assert!(selected.can_check((0, 1), 3));
    }

    #[test]
    fn redundant_copies_keep_one_newest_per_group_including_ties() {
        use std::time::{Duration, UNIX_EPOCH};

        let item = |name: &str, time| Item {
            path: name.into(),
            bytes: Some(3),
            modified: Some(UNIX_EPOCH + Duration::from_secs(time)),
        };
        let groups = [
            vec![item("a", 1), item("b", 5), item("c", 3)],
            vec![item("d", 2), item("e", 2)],
        ]
        .into_iter()
        .map(|files| DuplicateGroup {
            digest: String::new(),
            files,
        })
        .collect();
        let plan = Plan::Duplicates {
            groups,
            rows: vec![(0, 0), (0, 1), (0, 2), (1, 0), (1, 1)],
        };
        let selected = plan.redundant_copies();
        assert_eq!(selected.len(), 3);
        for key in [(0, 0), (0, 2), (1, 1)] {
            assert!(selected.contains(key));
        }
        assert!(!selected.can_check((0, 1), 3));
        assert!(!selected.can_check((1, 0), 2));
    }

    #[test]
    fn tag_report_counts_each_label_and_uses_relative_paths() {
        let root = Path::new("project");
        let tags = BTreeMap::from([
            (
                root.join("invoice.pdf"),
                vec!["todo".into(), "review".into()],
            ),
            (root.join("report.xlsx"), vec!["review".into()]),
            (PathBuf::from("elsewhere"), vec!["other".into()]),
        ]);
        let lines = group_tags(root, tags);
        assert_eq!(
            lines,
            [
                "project",
                "## review (2)",
                "1. invoice.pdf",
                "2. report.xlsx",
                "## todo (1)",
                "1. invoice.pdf"
            ]
        );
    }
}
