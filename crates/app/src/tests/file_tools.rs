// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Run real previews on a private directory, with a fake Explorer and shell.

use super::*;
use crate::workspace::{ExportDirectory, FindDuplicates, NewExcelWorkbook, NewWordDocument};

fn tools<'a>(
    cx: &'a mut TestAppContext,
    root: &Path,
) -> (Entity<Workspace>, &'a mut VisualTestContext, Arc<FakeShell>) {
    let fs = FakeFs::new();
    let path = root.to_str().unwrap();
    fs.insert_dir(path, vec![file("a.txt", 3), file("b.txt", 3)]);
    for name in ["a.txt", "b.txt"] {
        std::fs::write(root.join(name), b"abc").unwrap();
    }
    let shell = Arc::new(FakeShell::default());
    let (ws, cx) = setup_workspace_with(cx, fs, Arc::clone(&shell), path);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "folder open", loaded(path));
    (ws, cx, shell)
}

fn wait_drawn(cx: &mut VisualTestContext, id: &'static str, shown: bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        cx.run_until_parked();
        if cx.debug_bounds(id).is_some() == shown {
            return;
        }
        assert!(
            cx.debug_bounds("file-tool-error").is_none(),
            "operation failed"
        );
        assert!(Instant::now() < deadline, "waiting for {id}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn preview(cx: &mut VisualTestContext) {
    click_drawn(cx, "file-tool-primary");
    wait_drawn(cx, "file-tool-results", true);
}

fn apply(cx: &mut VisualTestContext) {
    click_drawn(cx, "file-tool-primary");
    wait_drawn(cx, "file-tool-primary", false);
}

#[gpui::test]
fn document_preview_does_not_write_until_applied(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (_ws, cx, _) = tools(cx, dir.path());
    cx.dispatch_action(NewWordDocument);
    preview(cx);
    cx.simulate_keystrokes("escape");
    wait_drawn(cx, "file-tool-primary", false);
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    cx.dispatch_action(NewExcelWorkbook);
    preview(cx);
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    apply(cx);
    let book = dir.path().join(format!("{}.xlsx", t!("cmd.new_excel")));
    assert!(std::fs::read(book).unwrap().starts_with(b"PK"));
}

#[gpui::test]
fn export_writes_the_folder_that_was_previewed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (_ws, cx, _) = tools(cx, dir.path());
    cx.dispatch_action(ExportDirectory);
    preview(cx);
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    apply(cx);
    let file = dir
        .path()
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "csv"))
        .unwrap();
    let contents = std::fs::read_to_string(file).unwrap();
    assert!(contents.starts_with('\u{feff}'));
    for name in ["a.txt", "b.txt"] {
        assert!(contents.contains(name));
    }
}

#[gpui::test]
fn finding_duplicates_never_preselects_a_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (_ws, cx, shell) = tools(cx, dir.path());
    cx.dispatch_action(FindDuplicates);
    preview(cx);
    click_drawn(cx, "file-tool-primary");
    assert!(cx.debug_bounds("file-tool-results").is_some());
    screen::connect(cx);
    screen::click(cx, &t!("tools.keep_newest"));
    screen::Screen::read(cx).named(&format!("{}   ·   1 / 2", t!("tools.keep_one")));
    screen::click(cx, &t!("tools.clear_selection"));
    screen::Screen::read(cx).named(&format!("{}   ·   0 / 2", t!("tools.keep_one")));
    cx.simulate_keystrokes("escape");
    wait_drawn(cx, "file-tool-primary", false);
    assert!(shell.ops().is_empty());
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
}

#[gpui::test]
fn a_long_preview_exposes_full_paths_and_pages_with_the_keyboard(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..40 {
        std::fs::write(
            dir.path()
                .join(format!("long-file-name-for-the-inventory-{i:02}.txt")),
            b"a",
        )
        .unwrap();
    }
    let (_ws, cx, _) = tools(cx, dir.path());
    cx.dispatch_action(ExportDirectory);
    preview(cx);
    screen::connect(cx);
    let rows = |cx: &mut VisualTestContext| {
        screen::Screen::read(cx)
            .labels("ListItem")
            .into_iter()
            .filter(|label| label.starts_with("long-file-name-for-the-inventory-"))
            .collect::<Vec<_>>()
    };
    let first = rows(cx);
    assert!(!first.is_empty() && first.len() < 40, "{first:?}");
    assert!(first.iter().all(|name| {
        Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
    }));
    cx.simulate_keystrokes("pagedown");
    cx.run_until_parked();
    let next = rows(cx);
    assert!(next.iter().any(|name| !first.contains(name)), "{next:?}");
    cx.simulate_keystrokes("pageup");
    cx.run_until_parked();
    assert_eq!(rows(cx), first);
    cx.simulate_keystrokes("escape");
    wait_drawn(cx, "file-tool-primary", false);
    assert_eq!(dir.path().read_dir().unwrap().count(), 42);
}

#[gpui::test]
fn index_prefix_button_replaces_a_preview_before_numbering(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (ws, cx, shell) = tools(cx, root.path());
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    view.update(cx, |e, cx| e.select_index(0, cx));
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    cx.dispatch_action(crate::workspace::IndexFiles);
    wait_drawn(cx, "index-prefix-4", true);
    preview(cx);
    click_drawn(cx, "index-prefix-4");
    wait_drawn(cx, "file-tool-results", false);
    assert!(shell.ops.lock().is_empty());
    preview(cx);
    apply(cx);
    wait_shell_in(cx, "index rename", || !shell.ops.lock().is_empty());
    assert!(matches!(
        shell.ops.lock().as_slice(), [FileOp::RenameMany { items }]
            if items.as_slice() == [(root.path().join("a.txt"), "银行回单-01_a.txt".to_string())]
    ));
}

#[gpui::test]
fn collect_uses_the_selected_directory_and_preset_before_copying(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path().to_str().unwrap();
    let source = root.path().join("2026");
    let output = root.path().join(t!("tools.collected").as_ref());
    std::fs::create_dir_all(source.join("April")).unwrap();
    std::fs::write(source.join("April/statement.PDF"), b"April").unwrap();
    std::fs::write(source.join("April/readme.txt"), b"skip").unwrap();
    std::fs::write(root.path().join("outside.pdf"), b"skip").unwrap();
    let fs = FakeFs::new();
    fs.insert_dir(parent, vec![dir("2026")]);
    let (ws, cx) = setup_workspace(cx, fs, parent);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "folder", loaded(parent));
    view.update(cx, |e, cx| e.select_index(0, cx));
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    cx.dispatch_action(crate::workspace::CollectFiles);
    wait_drawn(cx, "collect-type-2", true);
    click_drawn(cx, "collect-type-2");
    preview(cx);
    assert!(!output.exists());
    apply(cx);
    assert_eq!(
        std::fs::read(output.join("statement.PDF")).unwrap(),
        b"April"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
    assert!(source.join("April/statement.PDF").is_file());
}
