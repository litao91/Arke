// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Layout changes through the title bar and keyboard, and the state a workspace saves.

use gpui::{Modifiers, MouseButton, Pixels, Point, point, px, size};

use super::*;
use crate::settings::{PaneLayout, Session, SettingsStore, TabLayout};
use crate::workspace::{
    PaneGrid, PaneRows, PaneSingle, SameFolderInOtherPane, SwapPanes, SyncFiles, ToggleSplit,
};

const FIRST: &str = "first";
const SECOND: &str = "documents";
const THIRD: &str = "downloads";
const FOURTH: &str = "fourth";

const CELLS: [&str; 4] = ["pane-cell-0", "pane-cell-1", "pane-cell-2", "pane-cell-3"];

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, Arc<FakeShell>) {
    window_on(cx, FakeFs::new())
}

fn window_on(
    cx: &mut TestAppContext,
    fs: Arc<FakeFs>,
) -> (Entity<Workspace>, &mut VisualTestContext, Arc<FakeShell>) {
    for name in [FIRST, SECOND, THIRD, FOURTH] {
        fs.insert_dir(name, vec![file(&format!("{name}.txt"), 2)]);
    }
    let home = crate::platform::paths::home();
    if let Some(root) = home.ancestors().last() {
        fs.insert_many(root, 1);
    }
    let shell = Arc::new(FakeShell::default());
    for (name, kind) in [
        (SECOND, KnownFolder::Documents),
        (THIRD, KnownFolder::Downloads),
    ] {
        shell.extra_places.lock().push(Place {
            label: name.into(),
            path: name.into(),
            kind: PlaceKind::Folder(kind),
        });
    }
    let (ws, cx) = setup_workspace_with(cx, fs, Arc::clone(&shell), FIRST);
    cx.simulate_resize(size(px(1500.), px(880.)));
    let first = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &first, "first folder", loaded(FIRST));
    wait_until(cx, &first, "known folders", |e| {
        e.places.iter().any(|p| p.path == Path::new(THIRD))
    });
    settle(cx);
    (ws, cx, shell)
}

fn open_grid(ws: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<Entity<Explorer>> {
    cx.dispatch_action(PaneGrid);
    settle(cx);
    let views = ws.update(cx, |ws, _| ws.pane_views());
    assert_eq!(views.len(), 4);
    views[3].update(cx, |e, cx| e.navigate(FOURTH.into(), NavKind::New, cx));
    for (view, path) in views.iter().zip([FIRST, SECOND, THIRD, FOURTH]) {
        wait_until(cx, view, "slot's listing", loaded(path));
    }
    settle(cx);
    views
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    settle(cx);
}

#[gpui::test]
fn title_switches_keep_slot_identity_and_focus_visible(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    click(cx, "pane-grid");
    let all = ws.update(cx, |ws, _| ws.pane_views());
    assert_eq!(all.len(), 4);
    let [a, b, c, d] = CELLS.map(|name| cx.debug_bounds(name).unwrap());
    assert_eq!((a.left(), b.left()), (c.left(), d.left()));
    assert_eq!((a.top(), c.top()), (b.top(), d.top()));
    assert!(b.left() >= a.right() && c.top() >= a.bottom());
    assert!(a.size.width > px(250.) && a.size.height > px(180.));
    cx.simulate_keystrokes("alt-4");
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), all[3]);

    click(cx, "pane-rows");
    assert_eq!(
        ws.update(cx, |ws, _| ws.pane_views()),
        [all[0].clone(), all[2].clone()]
    );
    assert_eq!(ws.update(cx, |ws, _| ws.active_pane()), 0);
    assert!(cx.debug_bounds("pane-row-gutter").is_some());
    assert!(cx.debug_bounds("pane-gutter").is_none());
    cx.simulate_keystrokes("alt-3 alt-2");
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), all[2]);
    click(cx, "pane-single");
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views()), [all[0].clone()]);
    assert!(cx.debug_bounds("pane-row-gutter").is_none());
    click(cx, "pane-columns");
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views()), all[..2]);
    assert!(cx.debug_bounds("pane-gutter").is_some());
    click(cx, "pane-grid");
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views()), all);
}

#[gpui::test]
fn four_columns_share_the_grid_folders_and_keep_their_own_dividers(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    let grid = CELLS.map(|name| cx.debug_bounds(name).unwrap());
    click(cx, "pane-four-columns");
    let columns = CELLS.map(|name| cx.debug_bounds(name).unwrap());
    for pair in columns.windows(2) {
        assert_eq!(pair[0].top(), pair[1].top());
        assert_eq!(pair[0].bottom(), pair[1].bottom());
        assert!(pair[0].right() <= pair[1].left());
        assert!((pair[1].size.width - pair[0].size.width).abs() < px(2.));
    }
    assert_eq!(columns[0].top(), grid[0].top());
    assert_eq!(columns[3].bottom(), grid[3].bottom());
    assert!(cx.debug_bounds("pane-row-gutter").is_none());
    for (i, handle) in ["pane-gutter", "pane-gutter-2", "pane-gutter-3"]
        .iter()
        .enumerate()
    {
        let before = CELLS.map(|name| cx.debug_bounds(name).unwrap());
        let from = cx.debug_bounds(handle).unwrap().center();
        drag(cx, from, from + point(px(22.), px(0.)));
        let after = CELLS.map(|name| cx.debug_bounds(name).unwrap());
        assert!(after[i].size.width > before[i].size.width + px(12.));
        assert!(after[i + 1].size.width < before[i + 1].size.width - px(12.));
        for j in 0..4 {
            if j != i && j != i + 1 {
                assert!((before[j].size.width - after[j].size.width).abs() < px(2.));
            }
        }
    }
    let saved = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    let saved: Session = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    let split = saved.tabs[0].grid.unwrap();
    assert_eq!(split.layout, PaneLayout::FourColumns);
    assert!(split.column_splits.is_some());
    let resized = CELLS.map(|name| cx.debug_bounds(name).unwrap());
    click(cx, "pane-grid");
    assert_eq!(grid, CELLS.map(|name| cx.debug_bounds(name).unwrap()));
    click(cx, "pane-four-columns");
    assert_eq!(resized, CELLS.map(|name| cx.debug_bounds(name).unwrap()));
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views()), views);
}

#[gpui::test]
fn large_preview_keeps_the_source_column_and_restores_the_original_cells(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    for four in [false, true] {
        if four {
            click(cx, "pane-four-columns");
        }
        let before = CELLS.map(|name| cx.debug_bounds(name).unwrap());
        let area = before[3].right() - before[0].left();
        for slot in [3, 0, 2, 1] {
            pick_first(cx, slot, Modifiers::none());
            cx.simulate_keystrokes("space");
            settle(cx);
            let preview = cx.debug_bounds("pane-large-preview").unwrap();
            let card = cx.debug_bounds("quick-look").unwrap();
            assert!((card.size.height - preview.size.height).abs() < px(2.));
            assert!((card.size.width - preview.size.width).abs() < px(2.));
            assert!((card.top() - before[0].top()).abs() < px(2.));
            assert!(card.bottom() >= before[3].bottom() - px(20.));
            assert!((card.size.width / area - if four { 0.75 } else { 0.5 }).abs() < 0.03);
            for (i, cell) in CELLS.iter().enumerate() {
                let visible = i == slot || (!four && i % 2 == slot % 2);
                assert_eq!(cx.debug_bounds(cell).is_some(), visible);
            }
            assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), views[slot]);
            assert!(cx.debug_bounds("pane-gutter").is_none());
            cx.simulate_keystrokes(if slot % 2 == 0 { "escape" } else { "space" });
            settle(cx);
            assert!(cx.debug_bounds("pane-large-preview").is_none());
            assert_eq!(before, CELLS.map(|name| cx.debug_bounds(name).unwrap()));
        }
    }
}

#[gpui::test]
fn preview_button_after_selection_uses_the_regular_panel_in_both_grids(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    for layout in ["pane-grid", "pane-four-columns"] {
        click(cx, layout);
        // Each pane has this button. Select a file in the same cell as the
        // button that the test window found.
        let button = cx.debug_bounds("toggle-preview").unwrap().center();
        let slot = CELLS
            .iter()
            .position(|cell| cx.debug_bounds(cell).unwrap().contains(&button))
            .unwrap();
        pick_first(cx, slot, Modifiers::none());
        click(cx, "toggle-preview");
        assert!(!views[slot].update(cx, |v, _| v.quick_look.open));
        assert!(cx.debug_bounds("shared-preview").is_some());
        assert!(cx.debug_bounds("pane-info-value-0").is_some());
        click(cx, "pane-info-toggle");
        assert!(cx.debug_bounds("pane-info-value-0").is_none());
        assert!(cx.debug_bounds("pane-info-toggle").is_some());

        // Space temporarily takes the same location. Its controls and the
        // saved state of the regular pane are independent.
        cx.simulate_keystrokes("space");
        settle(cx);
        assert!(cx.debug_bounds("quick-look").is_some());
        assert!(cx.debug_bounds("pane-info-toggle").is_none());
        cx.simulate_keystrokes("space");
        settle(cx);
        assert!(cx.debug_bounds("pane-info-value-0").is_none());
        click(cx, "pane-info-toggle");
        assert!(cx.debug_bounds("pane-info-value-0").is_some());
        click(cx, "close-preview-pane");
        assert!(cx.debug_bounds("pane-large-preview").is_none());
    }
}

#[gpui::test]
fn preview_details_follow_the_pane_across_layouts_and_empty_selections(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    open_grid(&ws, cx);
    click(cx, "toggle-preview");
    pick_first(cx, 0, Modifiers::none());
    assert!(cx.debug_bounds("pane-info-value-0").is_some());
    click(cx, "pane-info-toggle");
    for layout in ["pane-four-columns", "pane-single"] {
        click(cx, layout);
        assert!(cx.debug_bounds("pane-info-toggle").is_some());
        assert!(cx.debug_bounds("pane-info-value-0").is_none());
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    click(cx, "pane-info-toggle");
    assert!(!crate::prefs::preview_info_hidden());
    assert!(cx.debug_bounds("pane-info-value-0").is_none());
    cx.simulate_keystrokes("home");
    settle(cx);
    assert!(cx.debug_bounds("pane-info-value-0").is_some());
}

#[gpui::test]
fn folder_copy_uses_the_main_pair_and_labels_both_directions(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    open_grid(&ws, cx);
    cx.simulate_keystrokes("alt-4");
    screen::connect(cx);
    for other in [SECOND, THIRD] {
        cx.dispatch_action(SyncFiles);
        let check = |cx: &mut VisualTestContext, source, destination| {
            let frame = screen::Screen::read(cx);
            frame.named(&format!("{}   ·   {source}", t!("tools.source")));
            frame.named(&format!("{}   ·   {destination}", t!("tools.destination")));
        };
        check(cx, FIRST, other);
        screen::click(cx, &t!("tools.reverse"));
        check(cx, other, FIRST);
        cx.simulate_keystrokes("escape");
        cx.dispatch_action(PaneRows);
        settle(cx);
    }
}

#[gpui::test]
fn both_dividers_resize_and_the_session_keeps_hidden_folders(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    open_grid(&ws, cx);
    let mut x = cx.debug_bounds("pane-gutter").unwrap().center();
    x.y -= px(95.);
    drag(cx, x, x + point(px(98.), px(0.)));
    let mut y = cx.debug_bounds("pane-row-gutter").unwrap().center();
    y.x -= px(121.);
    drag(cx, y, y - point(px(0.), px(93.)));
    let before = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    let tab = &before.tabs[0];
    assert!(tab.ratio > 0.54, "{tab:?}");
    let grid = tab.grid.unwrap();
    assert!(grid.row_ratio < 0.46, "{grid:?}");
    cx.dispatch_action(PaneRows);
    cx.simulate_keystrokes("alt-3");
    settle(cx);
    let saved = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    let saved: Session = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    assert_eq!(saved.tabs[0].grid.unwrap().layout, PaneLayout::Rows);
    assert_eq!(
        saved.tabs[0].panes,
        [FIRST, SECOND, THIRD, FOURTH].map(PathBuf::from)
    );
    assert_eq!(saved.tabs[0].active_pane, 2);
    ws.update_in(cx, |ws, window, cx| {
        ws.open_tab("extra".into(), 1, true, window, cx);
        ws.close_tab(0, window, cx);
        ws.restore_session_before(&saved, window, cx);
        ws.activate(0, window, cx);
    });
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.active_pane()), 1);
    cx.dispatch_action(PaneGrid);
    settle(cx);
    let after = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(after.tabs[0].panes, tab.panes);
    assert_eq!(after.tabs[0].ratio, tab.ratio);
    assert_eq!(after.tabs[0].grid, tab.grid);
}

#[gpui::test]
fn copies_pair_by_row_but_clone_cycles_through_the_grid(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    cx.simulate_keystrokes("alt-3");
    views[2].update(cx, |v, cx| v.select_index(0, cx));
    cx.simulate_keystrokes("alt-c");
    wait_shell_in(cx, "bottom row copy", || !shell.ops().is_empty());
    match &shell.ops()[0] {
        FileOp::Copy { sources, dest } => {
            assert_eq!(dest, Path::new(FOURTH));
            assert_eq!(sources[0].parent(), Some(Path::new(THIRD)));
        }
        op => panic!("expected copy, got {op:?}"),
    }
    cx.simulate_keystrokes("alt-2");
    cx.dispatch_action(SameFolderInOtherPane);
    wait_until(cx, &views[2], "clone to third", loaded(SECOND));
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), views[1]);
    cx.simulate_keystrokes("alt-4");
    cx.dispatch_action(SameFolderInOtherPane);
    wait_until(cx, &views[0], "wrap to first", loaded(FOURTH));
    cx.dispatch_action(SwapPanes);
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), views[3]);
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views()[0].clone()), views[1]);
}

#[gpui::test]
fn grid_stays_together_with_top_tabs_and_survives_close_and_reopen(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|s| s.tab_layout = TabLayout::Horizontal, cx);
        });
    });
    settle(cx);
    cx.dispatch_action(ToggleSplit);
    settle(cx);
    assert!(ws.update(cx, |ws, cx| ws.session_snapshot(cx).split.is_some()));
    cx.dispatch_action(PaneGrid);
    settle(cx);
    cx.simulate_keystrokes("alt-4");
    let before = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(before.tabs.len(), 1);
    assert_eq!(before.tabs[0].active_pane, 3);
    assert!(before.split.is_none());
    ws.update_in(cx, |ws, window, cx| {
        ws.open_tab(FIRST.into(), 1, true, window, cx);
        ws.close_tab(0, window, cx);
    });
    cx.simulate_keystrokes("ctrl-shift-t");
    settle(cx);
    let after = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(before.tabs[0].panes, after.tabs[0].panes);
    assert_eq!(after.tabs[0].active_pane, 3);
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views().len()), 4);
    cx.dispatch_action(CloseTab);
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views().len()), 3);
    cx.dispatch_action(PaneSingle);
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views().len()), 1);
}

#[gpui::test]
fn zoom_follows_the_slot_and_keeps_the_other_rows_at_their_size(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    let row = views[2].update(cx, |e, _| e.row_height());
    cx.simulate_keystrokes("alt-3 ctrl-= ctrl-=");
    settle(cx);
    assert!(views[2].update(cx, |e, _| e.row_height()) > row);
    assert_eq!(views[0].update(cx, |e, _| e.row_height()), row);
    cx.dispatch_action(PaneRows);
    settle(cx);
    assert_eq!(views[2].update(cx, |e, _| e.pane.zoom), 120);
    cx.simulate_keystrokes("ctrl--");
    assert_eq!(views[2].update(cx, |e, _| e.pane.zoom), 110);
    cx.simulate_keystrokes("ctrl-0");
    assert_eq!(views[2].update(cx, |e, _| e.pane.zoom), 100);
    cx.simulate_keystrokes("ctrl-= ctrl-shift-=");
    settle(cx);
    let settings = cx.update(|_, cx| SettingsStore::global(cx));
    assert_eq!(settings.update(cx, |s, _| s.settings.ui_scale), 105);
    assert_eq!(views[2].update(cx, |e, _| e.pane.zoom), 100);
    let mode = views[2].update(cx, |e, _| e.view_mode);
    let center = views[2].update(cx, |e, _| e.list_bounds_for_test().center());
    // A Windows Shift+wheel message arrives as a horizontal scroll.
    for (delta, scale) in [(point(0., 1.), 110), (point(-3., 0.), 105)] {
        cx.simulate_event(gpui::ScrollEvent {
            position: center,
            delta: gpui::ScrollDelta::Lines(delta),
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::control()
            },
            ..gpui::ScrollEvent::default()
        });
        settle(cx);
        assert_eq!(settings.update(cx, |s, _| s.settings.ui_scale), scale);
    }
    assert_eq!(views[2].update(cx, |e, _| e.view_mode), mode);
    cx.simulate_keystrokes("ctrl-shift-numpadadd");
    settle(cx);
    assert_eq!(settings.update(cx, |s, _| s.settings.ui_scale), 110);
    cx.simulate_keystrokes("ctrl-shift-numpadsubtract");
    settle(cx);
    assert_eq!(settings.update(cx, |s, _| s.settings.ui_scale), 105);
    cx.simulate_keystrokes("ctrl-= ctrl-shift-0");
    settle(cx);
    assert_eq!(settings.update(cx, |s, _| s.settings.ui_scale), 100);
    assert_eq!(views[2].update(cx, |e, _| e.pane.zoom), 100);
}

#[gpui::test]
fn quick_tools_dock_outside_the_lists_and_drive_row_can_be_hidden(cx: &mut TestAppContext) {
    use crate::workspace::{
        QuickBarBottom, QuickBarRight, QuickBarTop, ToggleDrives, ToggleQuickBar,
    };
    let (ws, cx, _) = window(cx);
    assert!(cx.debug_bounds("quick-tools").is_none());
    open_grid(&ws, cx);
    let bounds = |cx: &mut VisualTestContext, name: &'static str| cx.debug_bounds(name).unwrap();
    assert!(bounds(cx, "quick-tools").right() <= bounds(cx, "pane-cell-0").left());
    assert!(cx.debug_bounds("pane-drives").is_some());
    let start = bounds(cx, "quick-resize").center();
    assert!(bounds(cx, "quick-resize").right() <= bounds(cx, "pane-row-gutter").left());
    let wider = bounds(cx, "quick-tools").size.width + px(92.);
    drag(cx, start, gpui::point(start.x + px(92.), start.y));
    assert_eq!(bounds(cx, "quick-tools").size.width, wider);
    assert!(bounds(cx, "quick-tools").right() <= bounds(cx, "pane-cell-0").left());
    cx.dispatch_action(QuickBarTop);
    settle(cx);
    assert!(bounds(cx, "quick-tools").bottom() <= bounds(cx, "pane-cell-0").top());
    assert!(cx.debug_bounds("quick-resize").is_none());
    cx.dispatch_action(QuickBarRight);
    settle(cx);
    assert!(bounds(cx, "quick-tools").left() >= bounds(cx, "pane-cell-1").right());
    assert_eq!(bounds(cx, "quick-tools").size.width, wider);
    let start = bounds(cx, "quick-resize").center();
    assert!(bounds(cx, "quick-resize").left() >= bounds(cx, "pane-row-gutter").right());
    drag(cx, start, gpui::point(start.x + px(90.), start.y));
    assert_eq!(bounds(cx, "quick-tools").size.width, wider - px(90.));
    cx.dispatch_action(QuickBarBottom);
    settle(cx);
    assert!(bounds(cx, "quick-tools").top() >= bounds(cx, "pane-cell-3").bottom());
    cx.dispatch_action(ToggleDrives);
    cx.dispatch_action(ToggleQuickBar);
    settle(cx);
    assert!(cx.debug_bounds("quick-tools").is_none());
    assert!(cx.debug_bounds("pane-drives").is_none());
    assert!(cx.debug_bounds("pane-cell-3").is_some());
}

#[gpui::test]
fn new_window_inherits_layout_and_dividers_while_keeping_its_start_folder(cx: &mut TestAppContext) {
    use crate::settings::{PaneGrid as Grid, StartSplit};
    let (ws, cx, _) = window(cx);
    let grid = Grid {
        layout: PaneLayout::Rows,
        row_ratio: 0.36,
        column_splits: None,
    };
    let split = StartSplit::Layout { grid, ratio: 0.62 };
    ws.update_in(cx, |ws, window, cx| ws.start_split(split, window, cx));
    settle(cx);
    assert_eq!(
        ws.update(cx, |ws, _| ws.split_for_new_window()),
        Some(split)
    );
    let saved = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(saved.start_split(), Some(split));
    assert_eq!(saved.tabs[0].panes[0], Path::new(FIRST));
    assert_eq!(ws.update(cx, |ws, _| ws.pane_views().len()), 2);
    assert!(cx.debug_bounds("pane-row-gutter").is_some());
    cx.dispatch_action(PaneSingle);
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.split_for_new_window()), None);
    let saved = ws.update(cx, |ws, cx| ws.session_snapshot(cx));
    assert_eq!(saved.start_split(), None);
    assert_eq!(saved.tabs[0].panes.len(), 3);
}

#[gpui::test]
fn each_grid_filter_acts_on_its_own_folder(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    let filters = [
        "pane-filter-0",
        "pane-filter-1",
        "pane-filter-2",
        "pane-filter-3",
    ];
    for (cell, filter) in CELLS.into_iter().zip(filters) {
        let pane = cx.debug_bounds(cell).unwrap();
        let field = cx.debug_bounds(filter).unwrap();
        assert!(pane.contains(&field.center()));
    }
    click(cx, "pane-filter-3");
    cx.simulate_input("alpha");
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.active_pane()), 3);
    assert_eq!(views[3].update(cx, |e, _| e.query.clone()), "alpha");
    click(cx, "pane-filter-1");
    cx.simulate_input("beta");
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.active_pane()), 1);
    assert_eq!(views[1].update(cx, |e, _| e.query.clone()), "beta");
    assert_eq!(views[3].update(cx, |e, _| e.query.clone()), "alpha");
    assert!(views[0].update(cx, |e, _| e.query.is_empty()));
    assert!(views[2].update(cx, |e, _| e.query.is_empty()));
    cx.simulate_keystrokes("escape");
    cx.dispatch_action(PaneSingle);
    settle(cx);
    assert!(cx.debug_bounds("pane-filter-0").is_none());
    cx.dispatch_action(PaneGrid);
    settle(cx);
    assert_eq!(views[3].update(cx, |e, _| e.query.clone()), "alpha");
}

#[gpui::test]
fn refresh_all_only_reloads_visible_slots_and_keeps_focus(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, _) = window_on(cx, Arc::clone(&fs));
    let views = open_grid(&ws, cx);
    cx.dispatch_action(PaneRows);
    settle(cx);
    for path in [FIRST, SECOND, THIRD, FOURTH] {
        fs.insert_dir(path, vec![file("added.txt", 1)]);
    }
    cx.simulate_keystrokes("alt-3 ctrl-shift-r");
    let added = |e: &Explorer| names(e).iter().any(|n| n == "added.txt");
    for i in [0, 2] {
        wait_until(cx, &views[i], "stacked pane refresh", added);
    }
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), views[2]);
    for i in [1, 3] {
        assert!(!views[i].update(cx, |e, _| added(e)));
    }
    cx.dispatch_action(PaneGrid);
    settle(cx);
    cx.simulate_keystrokes("ctrl-shift-r");
    for view in &views {
        wait_until(cx, view, "four-pane refresh", added);
    }
}

#[gpui::test]
fn narrow_panes_offer_all_places_beside_the_filter(cx: &mut TestAppContext) {
    let (ws, cx, _) = window(cx);
    let views = open_grid(&ws, cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.favorites = Some(
                        [
                            SECOND,
                            THIRD,
                            "additional-folder-with-a-long-name",
                            FIRST,
                            FOURTH,
                        ]
                        .map(PathBuf::from)
                        .to_vec(),
                    );
                },
                cx,
            );
        });
    });
    cx.simulate_resize(size(px(1080.), px(730.)));
    settle(cx);
    let more = cx.debug_bounds("pane-places-2").unwrap();
    let search = cx.debug_bounds("pane-filter-2").unwrap();
    assert!(more.right() <= search.left());
    click(cx, "pane-places-2");
    assert_eq!(ws.update(cx, |ws, _| ws.active_pane()), 2);
    let rows = views[2]
        .update(cx, |e, _| e.path_popup_rows_for_test())
        .unwrap();
    assert!(rows.iter().any(|(name, _, bold)| name == THIRD && *bold));
    assert!(rows.iter().any(|(name, _, _)| name == FOURTH));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(views[2].update(cx, |e, _| e.path_popup_rows_for_test().is_none()));
}

/// The lists all expose "row-0". Use the offset within the cell GPUI found to press the
/// same row in another cell, going through the actual mouse and modifier listeners.
fn pick_first(cx: &mut VisualTestContext, slot: usize, modifiers: Modifiers) {
    let bounds = CELLS.map(|name| cx.debug_bounds(name).unwrap());
    let row = cx.debug_bounds("row-0").unwrap().center();
    let origin = bounds.iter().find(|b| b.contains(&row)).unwrap().origin;
    let at = bounds[slot].origin + (row - origin);
    cx.simulate_mouse_down(at, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(at, MouseButton::Left, modifiers);
    settle(cx);
}

fn file_in(folder: &str) -> PathBuf {
    Path::new(folder).join(format!("{folder}.txt"))
}

fn expect_copy_paths(cx: &mut VisualTestContext, shell: &FakeShell, folders: &[&str]) {
    *shell.clipboard_text.lock() = None;
    cx.simulate_keystrokes("ctrl-shift-c");
    expect_paths_on_clipboard(cx, shell, folders);
}

fn expect_paths_on_clipboard(cx: &mut VisualTestContext, shell: &FakeShell, folders: &[&str]) {
    let paths = folders
        .iter()
        .map(|folder| file_in(folder))
        .collect::<Vec<_>>();
    expect_file_paths(cx, shell, &paths);
}

fn expect_file_paths(cx: &mut VisualTestContext, shell: &FakeShell, paths: &[PathBuf]) {
    wait_shell_in(cx, "copy selected paths", || {
        shell.clipboard_text.lock().is_some()
    });
    let expected = paths
        .iter()
        .map(|path| format!("\"{}\"", arke_core::path::shown_text(path)))
        .collect::<Vec<_>>()
        .join("\r\n");
    assert_eq!(
        shell.clipboard_text.lock().as_deref(),
        Some(expected.as_str())
    );
}

#[gpui::test]
fn ctrl_keeps_the_whole_range_from_the_pane_active_on_key_down(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, shell) = window_on(cx, Arc::clone(&fs));
    fs.insert_dir(SECOND, vec![file("z.txt", 1)]);
    let views = open_grid(&ws, cx);
    pick_first(cx, 1, Modifiers::none());
    cx.simulate_keystrokes("shift-down");
    settle(cx);
    assert_eq!(
        views[1].update(cx, |e, _| selected_names(e)),
        ["documents.txt", "z.txt"]
    );

    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    // A focus change and another modifier while Ctrl is held must not recapture the origin.
    cx.dispatch_action(crate::workspace::FocusPane3);
    settle(cx);
    cx.simulate_modifiers_change(Modifiers {
        shift: true,
        ..held
    });
    cx.simulate_modifiers_change(held);
    pick_first(cx, 3, held);
    cx.simulate_modifiers_change(Modifiers::none());
    let expected = [
        file_in(SECOND),
        Path::new(SECOND).join("z.txt"),
        file_in(FOURTH),
    ];
    cx.simulate_keystrokes("ctrl-shift-c");
    expect_file_paths(cx, &shell, &expected);
    cx.simulate_keystrokes("ctrl-c");
    wait_shell_in(cx, "copy starting range plus Ctrl pick", || {
        shell.clipboard().is_some()
    });
    assert_eq!(shell.clipboard().unwrap().paths, expected);
}

#[gpui::test]
fn ctrl_from_an_empty_pane_excludes_an_inactive_plain_pick(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    pick_first(cx, 0, Modifiers::none());
    let held = Modifiers::control();
    // Tapping Ctrl without picking anything must not alter the original selection.
    cx.simulate_modifiers_change(held);
    cx.simulate_modifiers_change(Modifiers::none());
    cx.simulate_keystrokes("alt-2");
    settle(cx);
    assert_eq!(views[0].update(cx, |e, _| selected_names(e)), ["first.txt"]);
    cx.simulate_modifiers_change(held);
    pick_first(cx, 2, held);
    assert!(views[0].update(cx, |e, _| selected_names(e)).is_empty());
    pick_first(cx, 3, held);
    cx.simulate_modifiers_change(Modifiers::none());
    expect_copy_paths(cx, &shell, &[THIRD, FOURTH]);

    // The stale pick can also be in the first Ctrl+click's destination.
    pick_first(cx, 0, Modifiers::none());
    cx.simulate_keystrokes("alt-2");
    settle(cx);
    pick_first(cx, 0, held);
    expect_copy_paths(cx, &shell, &[FIRST]);
}

#[gpui::test]
fn a_plain_pick_is_available_when_returning_to_the_original_tab(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    pick_first(cx, 0, Modifiers::none());
    ws.update_in(cx, |ws, window, cx| {
        ws.open_tab(THIRD.into(), 1, true, window, cx);
    });
    settle(cx);
    assert_ne!(ws.update(cx, |ws, _| ws.active_view().clone()), views[0]);
    cx.simulate_keystrokes("ctrl-tab");
    settle(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.active_view().clone()), views[0]);
    pick_first(cx, 1, Modifiers::control());
    expect_copy_paths(cx, &shell, &[FIRST, SECOND]);
}

#[gpui::test]
fn ctrl_keeps_the_last_plain_pick_and_resumes_the_group_after_release(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    pick_first(cx, 0, Modifiers::none());
    pick_first(cx, 1, Modifiers::none());
    assert!(views[0].update(cx, |e, _| selected_names(e)).is_empty());
    assert!(cx.debug_bounds("pane-selection").is_none());
    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    // No need to go back to the first file and Ctrl+click it.
    pick_first(cx, 3, held);
    pick_first(cx, 2, held);
    cx.simulate_modifiers_change(Modifiers::none());
    assert!(cx.debug_bounds("pane-selection").is_some());
    expect_copy_paths(cx, &shell, &[SECOND, THIRD, FOURTH]);
    cx.simulate_keystrokes("ctrl-c");
    wait_shell_in(cx, "copy picked files", || shell.clipboard().is_some());
    let copied = shell.clipboard().unwrap();
    assert!(!copied.cut);
    assert_eq!(copied.paths, [SECOND, THIRD, FOURTH].map(file_in));

    // After copying, take one away and add another. The other two stay selected.
    cx.simulate_modifiers_change(held);
    pick_first(cx, 2, held);
    pick_first(cx, 0, held);
    cx.simulate_modifiers_change(Modifiers::none());
    expect_copy_paths(cx, &shell, &[FIRST, SECOND, FOURTH]);
    pick_first(cx, 3, Modifiers::none());
    assert!(cx.debug_bounds("pane-selection").is_none());
    expect_copy_paths(cx, &shell, &[FOURTH]);
}

#[gpui::test]
fn ctrl_clicks_keep_row_order_and_the_initial_pick_in_another_pane(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, shell) = window_on(cx, Arc::clone(&fs));
    // window_on has already populated this folder with documents.txt.
    fs.insert_dir(SECOND, vec![file("z.txt", 1)]);
    let views = open_grid(&ws, cx);
    pick_first(cx, 3, Modifiers::none());
    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    let second_row = cx.debug_bounds("row-1").unwrap().center();
    assert!(cx.debug_bounds(CELLS[1]).unwrap().contains(&second_row));
    cx.simulate_mouse_down(second_row, MouseButton::Left, held);
    cx.simulate_mouse_up(second_row, MouseButton::Left, held);
    settle(cx);
    pick_first(cx, 2, held);
    pick_first(cx, 1, held);
    // Toggling one pane off keeps the two picks, in list order, and the initial pick.
    pick_first(cx, 2, held);
    assert_eq!(
        views[1].update(cx, |e, _| selected_names(e)),
        ["documents.txt", "z.txt"]
    );
    assert!(views[2].update(cx, |e, _| selected_names(e)).is_empty());
    cx.simulate_keystrokes("ctrl-shift-c");
    let expected = [
        file_in(SECOND),
        Path::new(SECOND).join("z.txt"),
        file_in(FOURTH),
    ];
    expect_file_paths(cx, &shell, &expected);
}

#[gpui::test]
fn same_pane_ctrl_extends_the_first_pick_and_can_toggle_it_off(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, shell) = window_on(cx, Arc::clone(&fs));
    fs.insert_dir(SECOND, vec![file("z.txt", 1)]);
    let views = open_grid(&ws, cx);
    pick_first(cx, 1, Modifiers::none());
    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    let at = cx.debug_bounds("row-1").unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Left, held);
    cx.simulate_mouse_up(at, MouseButton::Left, held);
    settle(cx);
    assert_eq!(
        views[1].update(cx, |e, _| selected_names(e)),
        ["documents.txt", "z.txt"]
    );
    assert!(cx.debug_bounds("pane-selection").is_none());
    pick_first(cx, 0, held);
    pick_first(cx, 1, held);
    cx.simulate_modifiers_change(Modifiers::none());
    assert_eq!(views[1].update(cx, |e, _| selected_names(e)), ["z.txt"]);
    cx.simulate_keystrokes("ctrl-c");
    wait_shell_in(cx, "copy remaining picks", || shell.clipboard().is_some());
    assert_eq!(
        shell.clipboard().unwrap().paths,
        [file_in(FIRST), Path::new(SECOND).join("z.txt")]
    );
}

#[gpui::test]
fn checking_plain_clicks_across_four_columns_shares_both_copy_actions(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    click(cx, "pane-four-columns");
    pick_first(cx, 1, Modifiers::none());
    click(cx, "pane-select-across");
    assert!(cx.debug_bounds("pane-check-bar").is_some());
    assert!(views.iter().all(|v| v.update(cx, |e, _| e.pane.selecting)));
    assert_eq!(views[1].update(cx, |e, _| e.pane_pick_count()), 1);
    for slot in [3, 0, 2] {
        pick_first(cx, slot, Modifiers::none());
    }
    expect_copy_paths(cx, &shell, &[FIRST, SECOND, THIRD, FOURTH]);
    pick_first(cx, 1, Modifiers::none());
    click(cx, "pane-copy-files");
    wait_shell_in(cx, "copy checked files", || shell.clipboard().is_some());
    assert_eq!(
        shell.clipboard().unwrap().paths,
        [FIRST, THIRD, FOURTH].map(file_in)
    );
    click(cx, "pane-clear-selection");
    assert!(cx.debug_bounds("pane-check-bar").is_some());
    assert!(
        views
            .iter()
            .all(|v| v.update(cx, |e, _| e.pane_pick_count()) == 0)
    );
    pick_first(cx, 3, Modifiers::none());
    pick_first(cx, 0, Modifiers::none());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("pane-check-bar").is_none());
    assert!(
        views
            .iter()
            .all(|v| v.update(cx, |e, _| !e.pane.selecting && selected_names(e).is_empty()))
    );
}

#[gpui::test]
fn checked_files_survive_previews_and_unchecked_cursor_movement(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, shell) = window_on(cx, Arc::clone(&fs));
    fs.insert_many(SECOND, 5);
    let views = open_grid(&ws, cx);
    cx.simulate_keystrokes("ctrl-shift-m");
    settle(cx);
    for slot in [0, 2, 3] {
        pick_first(cx, slot, Modifiers::none());
    }
    cx.simulate_keystrokes("space");
    settle(cx);
    assert!(cx.debug_bounds("pane-large-preview").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("pane-check-bar").is_some());
    cx.simulate_keystrokes("alt-2 down");
    settle(cx);
    expect_copy_paths(cx, &shell, &[FIRST, THIRD, FOURTH]);
    cx.simulate_keystrokes("ctrl-a");
    settle(cx);
    assert_eq!(views[1].update(cx, |e, _| e.pane_pick_count()), 5);
    assert_eq!(views[0].update(cx, |e, _| e.pane_pick_count()), 1);
    click(cx, "pane-four-columns");
    assert!(cx.debug_bounds("pane-check-bar").is_some());
    click(cx, "pane-single");
    assert!(cx.debug_bounds("pane-check-bar").is_none());
    click(cx, "pane-grid");
    assert!(
        views
            .iter()
            .all(|v| v.update(cx, |e, _| !e.pane.selecting && !e.in_pane_pick()))
    );
}

#[gpui::test]
fn selection_buttons_copy_both_panes_and_clear_together(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    pick_first(cx, 0, Modifiers::none());
    pick_first(cx, 2, Modifiers::control());
    click(cx, "pane-copy-paths");
    expect_paths_on_clipboard(cx, &shell, &[FIRST, THIRD]);
    click(cx, "pane-copy-files");
    wait_shell_in(cx, "copy from title bar", || shell.clipboard().is_some());
    assert_eq!(
        shell.clipboard().unwrap().paths,
        [FIRST, THIRD].map(file_in)
    );
    click(cx, "pane-clear-selection");
    assert!(cx.debug_bounds("pane-selection").is_none());
    assert!(
        views
            .iter()
            .all(|v| v.update(cx, |e, _| selected_names(e)).is_empty())
    );
    assert!(shell.ops().is_empty());
}

#[gpui::test]
fn changing_the_count_keeps_the_selection_buttons_in_place(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    let (ws, cx, _) = window_on(cx, Arc::clone(&fs));
    fs.insert_many(SECOND, 12);
    let views = open_grid(&ws, cx);
    pick_first(cx, 0, Modifiers::none());
    pick_first(cx, 1, Modifiers::control());
    let buttons = ["pane-copy-files", "pane-copy-paths", "pane-clear-selection"];
    let before = buttons.map(|id| cx.debug_bounds(id).unwrap());

    // Expand the selection from two to fourteen items without changing the layout.
    cx.simulate_keystrokes("ctrl-a");
    settle(cx);
    assert_eq!(views[1].update(cx, |e, _| selected_names(e)).len(), 13);
    pick_first(cx, 0, Modifiers::control());
    assert_eq!(before, buttons.map(|id| cx.debug_bounds(id).unwrap()));
}

#[gpui::test]
fn keyboard_toggle_adds_a_pane_but_select_all_and_cut_stay_local(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    cx.simulate_keystrokes("alt-2 ctrl-home ctrl-space alt-3 ctrl-home ctrl-space");
    settle(cx);
    expect_copy_paths(cx, &shell, &[SECOND, THIRD]);
    cx.simulate_keystrokes("ctrl-x");
    wait_shell_in(cx, "cut active pane", || shell.clipboard().is_some());
    let cut = shell.clipboard().unwrap();
    assert!(cut.cut);
    assert_eq!(cut.paths, [file_in(THIRD)]);
    cx.simulate_keystrokes("ctrl-a");
    settle(cx);
    assert!(views[1].update(cx, |e, _| selected_names(e)).is_empty());
    expect_copy_paths(cx, &shell, &[THIRD]);
    pick_first(cx, 0, Modifiers::control());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(
        views
            .iter()
            .all(|v| v.update(cx, |e, _| selected_names(e)).is_empty())
    );
}

#[gpui::test]
fn a_navigation_highlight_does_not_join_an_explicit_selection(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    views[0].update(cx, |e, cx| e.select_arrived(vec!["first.txt".into()], cx));
    assert_eq!(views[0].update(cx, |e, _| selected_names(e)), ["first.txt"]);
    pick_first(cx, 1, Modifiers::control());
    pick_first(cx, 3, Modifiers::control());
    expect_copy_paths(cx, &shell, &[SECOND, FOURTH]);
    assert!(views[0].update(cx, |e, _| selected_names(e)).is_empty());
}

#[gpui::test]
fn repeated_views_copy_once_and_hidden_panes_stop_participating(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    views[1].update(cx, |e, cx| e.navigate(FIRST.into(), NavKind::New, cx));
    wait_until(cx, &views[1], "repeated folder", loaded(FIRST));
    settle(cx);
    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    for slot in [3, 1, 0] {
        pick_first(cx, slot, held);
    }
    cx.simulate_modifiers_change(Modifiers::none());
    expect_copy_paths(cx, &shell, &[FIRST, FOURTH]);
    cx.dispatch_action(PaneSingle);
    settle(cx);
    expect_copy_paths(cx, &shell, &[FIRST]);
    cx.dispatch_action(PaneGrid);
    settle(cx);
    expect_copy_paths(cx, &shell, &[FIRST]);
}

#[gpui::test]
fn grid_menu_shows_real_destinations_and_can_copy_across_rows(cx: &mut TestAppContext) {
    let (ws, cx, shell) = window(cx);
    let views = open_grid(&ws, cx);
    let held = Modifiers::control();
    cx.simulate_modifiers_change(held);
    // The selected file that already lives in the destination must stay there.
    for slot in [1, 3, 0] {
        pick_first(cx, slot, held);
    }
    cx.simulate_modifiers_change(Modifiers::none());
    right_click(&views[0], cx, Some(0));
    let labels = [
        format!("{} · {SECOND}", t!("pane.top_right")),
        format!("{} · {THIRD}", t!("pane.bottom_left")),
        format!("{} · {FOURTH}", t!("pane.bottom_right")),
    ];
    for (heading, shortcut) in [
        (t!("menu.move_to_other_pane"), "Alt+M"),
        (t!("menu.copy_to_other_pane"), "Alt+C"),
    ] {
        super::popup_menus::highlight_row(cx, &heading);
        cx.simulate_keystrokes("right");
        views[0].update(cx, |e, _| {
            let menu = e.context_menu.open.as_ref().unwrap();
            assert_eq!(menu.labels_at(1), labels);
            assert_eq!(menu.shortcut_at(1, 0), Some(shortcut));
            assert_eq!(menu.shortcut_at(1, 1), None);
            assert_eq!(menu.shortcut_at(1, 2), None);
        });
        if shortcut == "Alt+M" {
            cx.simulate_keystrokes("left");
        }
    }
    super::popup_menus::highlight_row(cx, &labels[2]);
    cx.simulate_keystrokes("enter");
    wait_shell_in(cx, "copy across rows", || !shell.ops.lock().is_empty());
    assert!(matches!(
        shell.ops.lock().as_slice(), [FileOp::Copy { dest, sources }]
            if dest == Path::new(FOURTH) && sources.as_slice() == [FIRST, SECOND].map(file_in)
    ));
}
