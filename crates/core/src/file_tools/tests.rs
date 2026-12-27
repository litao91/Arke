// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

use std::time::Duration;

use super::*;
use tempfile::tempdir;

fn stop() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn stacked_sync_plan_copies_missing_and_optionally_strictly_newer_only() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    for dir in [a.path(), b.path()] {
        for name in ["equal", "newer", "older", "two"] {
            let newer = if dir == a.path() { "newer" } else { "older" };
            let seconds = if name == newer {
                3
            } else {
                u64::from(name == "two" && dir == a.path()) * 2
            };
            File::create_new(dir.join(name))
                .unwrap()
                .set_modified(at + Duration::from_secs(seconds))
                .unwrap();
        }
        fs::create_dir(dir.join("both")).unwrap();
    }
    fs::write(a.path().join("both/leave"), "as is").unwrap();
    fs::write(a.path().join("missing"), "add me").unwrap();
    fs::create_dir(a.path().join("whole")).unwrap();
    fs::write(a.path().join("whole/nested"), "once").unwrap();
    fs::write(b.path().join("keep"), "destination only").unwrap();
    let missing = sync_plan(a.path(), b.path(), false, &stop()).unwrap();
    assert_eq!(missing.len(), 2);
    assert!(missing.iter().all(|p| p.existing.is_none()));
    let plan = sync_plan(a.path(), b.path(), true, &stop()).unwrap();
    let names: Vec<_> = plan.iter().map(|p| p.source.name()).collect();
    assert_eq!(names, ["missing", "newer", "whole"]);
    assert_eq!(plan[1].existing.as_ref().unwrap().name(), "newer");
    let reverse = sync_plan(b.path(), a.path(), true, &stop()).unwrap();
    assert_eq!(reverse[0].source.name(), "keep");
    assert_eq!(reverse[1].source.name(), "older");
    assert!(sync_plan(a.path(), a.path(), true, &stop()).is_err());
    assert!(sync_plan(a.path(), &a.path().join("both"), false, &stop()).is_err());
}

#[test]
fn rename_preserves_extension_and_numbers_in_input_order() {
    let dir = tempdir().unwrap();
    let files = ["Proof.1.XLSX", "folder.2"].map(|p| dir.path().join(p));
    fs::write(&files[0], "content").unwrap();
    fs::create_dir(&files[1]).unwrap();
    let pattern = Rename::Pattern {
        prefix: "20261227_".into(),
        find: "oo".into(),
        replace: "OO".into(),
        suffix: "_final".into(),
        sequence: true,
    };
    let changes = rename(&files, &pattern, &stop()).unwrap();
    assert!(
        changes[0]
            .target
            .ends_with("20261227_PrOOf.1_final_01.XLSX")
    );
    assert!(changes[1].target.ends_with("20261227_folder.2_final_02"));
    let index = Rename::Index {
        prefix: "PBC-".into(),
        start: 23,
        digits: 4,
        separator: "_".into(),
        date: "20261227".into(),
    };
    let changes = rename(&files, &index, &stop()).unwrap();
    assert!(changes[1].target.ends_with("PBC-0024_20261227_folder.2"));
    fs::write(&changes[0].target, "taken").unwrap();
    assert_eq!(
        rename(&files, &index, &stop()).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), "content");
}

#[test]
fn collect_skips_output_filters_by_extension_and_never_clobbers() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let dest = root.join("collected");
    for folder in ["a", "b", "collected"] {
        fs::create_dir(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("file.pdf"), folder).unwrap();
    }
    fs::write(root.join("a/ignore.jpg"), "no").unwrap();
    fs::write(root.join("FILE.TxT"), "yes").unwrap();
    let plan = collect_files(root, &dest, ".PDF; *.txt", &stop()).unwrap();
    assert_eq!(plan.len(), 3);
    for change in &plan {
        copy_collected(change, &stop()).unwrap();
    }
    assert_eq!(
        fs::read_to_string(dest.join("file.pdf")).unwrap(),
        "collected"
    );
    assert_eq!(fs::read_to_string(dest.join("file_1.pdf")).unwrap(), "a");
    assert_eq!(fs::read_to_string(dest.join("file_2.pdf")).unwrap(), "b");
    assert_eq!(fs::read_to_string(dest.join("FILE.TxT")).unwrap(), "yes");
    assert!(copy_collected(&plan[0], &stop()).is_err());
    assert!(collect_files(root, root, "", &stop()).is_err());
    let plan = collect_files(root, &dest, "txt", &stop()).unwrap();
    fs::write(&plan[0].source.path, "changed since preview").unwrap();
    assert!(copy_collected(&plan[0], &stop()).is_err());
    assert!(!plan[0].target.exists());
}

#[test]
fn organize_ignores_subdirectories_and_prior_work() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let folders = std::array::from_fn(|i| format!("{i}"));
    fs::create_dir(root.join("0")).unwrap();
    for name in [
        "0/test.csv",
        "test.csv",
        "image.PNG",
        "test.XLSX",
        "unknown",
    ] {
        fs::write(root.join(name), "keep").unwrap();
    }
    let changes = organize(root, &folders, &stop()).unwrap();
    let listed: Vec<_> = changes
        .iter()
        .map(|t| t.target.strip_prefix(root).unwrap())
        .collect();
    assert_eq!(
        listed,
        ["3/image.PNG", "0/test.XLSX", "7/unknown"].map(Path::new)
    );
    assert!(!root.join("3").exists());
}

#[test]
fn grouping_requires_matching_content_and_honors_cancellation() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("sub")).unwrap();
    for (name, text) in [
        ("a", "abc"),
        ("b", "cba"),
        ("sub/c", "abc"),
        ("d", "unique"),
    ] {
        fs::write(root.join(name), text).unwrap();
    }
    assert!(duplicates(root, false, &stop()).unwrap().is_empty());
    let groups = duplicates(root, true, &stop()).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].files.len(), 2);
    assert_eq!(
        groups[0].digest,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let both = file_checksums(&root.join("a"), &stop()).unwrap();
    assert_eq!(both.sha256, groups[0].digest);
    assert_eq!(both.item.bytes, Some(3));
    assert_eq!(both.md5, "900150983cd24fb0d6963f7d28e17f72");
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        duplicates(root, true, &cancelled).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(sha256(&root.join("a"), &cancelled).is_err());
}

#[cfg(unix)]
#[test]
fn scans_do_not_follow_symlink_cycles_or_replace_link_targets() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let other = tempdir().unwrap();
    fs::write(other.path().join("real"), "data").unwrap();
    symlink(root.path(), root.path().join("cycle")).unwrap();
    symlink(other.path().join("real"), root.path().join("alias")).unwrap();
    symlink(other.path(), root.path().join("linked")).unwrap();
    assert!(list(root.path(), true, None, &stop()).unwrap().is_empty());
    assert!(collect_files(root.path(), &root.path().join("linked"), "", &stop()).is_err());
    assert!(sha256(&root.path().join("alias"), &stop()).is_err());
}

#[test]
fn office_templates_open_and_inventory_contains_metadata() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let excel = root.join("workbook.xlsx");
    let word = root.join("letter.docx");
    create_document(&excel, Document::Excel).unwrap();
    create_document(&word, Document::Word).unwrap();
    assert!(create_document(&excel, Document::Excel).is_err());
    let book = crate::office::read_workbook(File::open(excel).unwrap(), 0).unwrap();
    assert_eq!(book.names, ["Sheet1"]);
    crate::office::read_document(File::open(word).unwrap()).unwrap();
    let pages = crate::pdf_text::fixtures::pdf(&[&["one"], &["two"]], false);
    fs::write(root.join("=formula,example.pdf"), pages).unwrap();
    let files = list(root, true, None, &stop()).unwrap();
    let output = root.join("pbc.csv");
    export_csv(
        &output,
        root,
        &files,
        Inventory::Audit { hash: true },
        |_| "check \"one\"".into(),
        |_| Some([2026, 12, 27, 8, 30, 2]),
        &stop(),
    )
    .unwrap();
    let csv = fs::read_to_string(output).unwrap();
    assert!(csv.starts_with('\u{feff}'));
    assert!(csv.contains("\"'=formula,example.pdf\""));
    assert!(csv.contains("\"2026-12-27 08:30:02\",\"2\",\"check \"\"one\"\"\""));
    assert!(csv.contains("\"Sheet1\""));
    assert_eq!(csv.lines().count(), 4);
    assert!(
        csv.lines()
            .skip(1)
            .all(|s| s.rsplit_once(',').unwrap().1.len() == 66)
    );
}

#[test]
fn audit_names_cannot_escape_and_aborted_export_is_removed() {
    let root = tempdir().unwrap();
    assert!(audit_folders(root.path(), "../escape").is_err());
    assert!(audit_folders(root.path(), "CON").is_err());
    let folders = audit_folders(root.path(), "2026").unwrap();
    assert_eq!(folders.len(), 11);
    assert!(folders[2].starts_with(&folders[1]));
    assert!(
        folders
            .iter()
            .all(|p| p.starts_with(root.path().join("2026")))
    );
    assert_eq!(stamp([2026, 12, 27, 8, 30, 2]), "20261227_083002");
    let path = root.path().join("partial.csv");
    write_new(&path, |f| {
        f.write_all(b"partial")?;
        Err(io::ErrorKind::Interrupted.into())
    })
    .unwrap_err();
    assert!(!path.exists());
}
