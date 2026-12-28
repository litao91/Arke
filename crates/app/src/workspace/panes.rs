// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Dual pane: splitting a tab and merging two, the panes' layout, and drawing the area under the
//! title row with the divider between the panes and their shared preview.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, MouseDownEvent, MouseMoveEvent, Window, div, prelude::*, px,
};

mod columns;

use super::sides::{Shown, Spot};
use super::{DraggedTab, Tab, Workspace};
use crate::explorer::{Explorer, PaneInfo, SharedPreview};
use crate::settings::PaneLayout;
use crate::splitter::{DragEnd, Splitter};
use crate::theme;
use columns::Columns;

/// Minimum width of each side in dual pane.
fn pane_min() -> gpui::Pixels {
    crate::theme::scaled_px(420.)
}

/// A split tab put together by dragging a tab onto another (`merge_tabs`): what the dragged tab
/// had of its own, so closing the split gives both tabs back (#1300).
pub(super) struct Merged {
    /// The dragged tab's id and its side.
    id: u64,
    side: gpui::EntityId,
    pinned: bool,
    name: Option<String>,
    /// The split tab took its pin from the dragged tab.
    carried: bool,
}

impl Merged {
    /// What `tab`, about to become the right side of a split tab, has of its own.
    pub(super) fn of(tab: &Tab, carried: bool) -> Self {
        Self {
            id: tab.id,
            side: tab.view().entity_id(),
            pinned: tab.pinned,
            name: tab.name.clone(),
            carried,
        }
    }

    /// The side (its view) that was a tab of its own.
    pub(super) const fn side(&self) -> gpui::EntityId {
        self.side
    }

    /// Makes `tab`, that side alone, the tab it was. Returns whether the other side had its pin
    /// from it, and loses it now.
    pub(super) fn give_back(self, tab: &mut Tab) -> bool {
        tab.id = self.id;
        tab.pinned = self.pinned;
        tab.name = self.name;
        self.carried
    }

    /// The split tab was pinned or unpinned since: that is the choice for the tab left after
    /// closing the split, and the dragged tab comes back without a pin.
    pub(super) fn repinned(&mut self) {
        self.pinned = false;
        self.name = None;
        self.carried = false;
    }
}

impl Workspace {
    /// Opens `path` beside tab `tab_ix`, on the right, as the side in use: a second pane of the
    /// tab with the tabs in the sidebar, a side of the window with a tab of its own with the
    /// tabs on top (`sides.rs`).
    pub(crate) fn split(
        &mut self,
        tab_ix: usize,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .tabs
            .get(tab_ix)
            .is_some_and(|tab| tab.pair.grid.is_some())
        {
            self.active = tab_ix;
            let spot = self.spot_in_use();
            let layout = self.tabs[tab_ix].layout();
            self.set_pane_layout(
                if layout == PaneLayout::Single {
                    PaneLayout::Columns
                } else {
                    layout
                },
                window,
                cx,
            );
            // Opening beside the last, full-width cell of a three-pane grid adds the
            // fourth cell. A page taking the whole window cannot be split.
            if self.beside(spot).is_some() {
                self.open_in_split(tab_ix, spot.pane, path, window, cx);
            }
        } else if self.window_sides(cx) {
            self.open_sides(tab_ix, path, window, cx);
        } else {
            self.split_tab(tab_ix, path, window, cx);
        }
    }

    /// Splits a tab into two panes, opening `path` on the right as the active side. In a pinned
    /// tab that side isn't pinned: it opens on the tab's own folder, so kept there it could never
    /// show another one (#1366).
    pub(super) fn split_tab(
        &mut self,
        tab_ix: usize,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.get(tab_ix).is_none_or(Tab::is_split) {
            return;
        }
        let mut pane = self.make_pane(path, None, Instant::now(), window, cx);
        self.slide_in(pane.view.entity_id());
        let tab = &mut self.tabs[tab_ix];
        tab.hold_all();
        pane.free = tab.pinned;
        tab.panes.push(pane);
        tab.active_pane = 1;
        tab.pair = super::sides::Pair::default();
        self.active = tab_ix;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Unsplits, keeping `keep` and closing the other side, as closing a tab does: Ctrl+Shift+T
    /// brings it back as a tab of its own. Splitting and unsplitting over and over doesn't pile
    /// up tabs (#796). A split put together from two tabs comes apart into them instead (#1300).
    /// The window's two sides become one with the tabs of both, tab `tab_ix` staying in front.
    pub(super) fn unsplit(
        &mut self,
        tab_ix: usize,
        keep: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(tab_ix) else {
            return;
        };
        if !tab.is_split() {
            self.close_sides(usize::from(tab.right), window, cx);
            return;
        }
        if tab.pair.grid.is_some() {
            self.active = tab_ix;
            if keep < tab.panes.len() {
                self.tabs[tab_ix].panes.swap(0, keep);
            }
            self.set_pane_layout(PaneLayout::Single, window, cx);
            return;
        }
        if tab.merged.is_some() {
            self.take_apart(tab_ix, keep, window, cx);
            return;
        }
        self.close_pane(tab_ix, 1 - keep.min(1), window, cx);
    }

    /// The split button and its command, at the pane `spot`: a second folder beside it (the same
    /// one, Home in a tab without a folder), or back to one with that pane staying.
    pub(super) fn toggle_split(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs[spot.tab].pair.grid.is_some() {
            self.active = spot.tab;
            if self.tabs[spot.tab].layout() == PaneLayout::Single {
                self.set_pane_layout(PaneLayout::Columns, window, cx);
            } else {
                self.unsplit(spot.tab, spot.pane, window, cx);
            }
            return;
        }
        if self.beside(spot).is_some() {
            self.unsplit(spot.tab, spot.pane, window, cx);
            return;
        }
        let path = self
            .view_at(spot)
            .read(cx)
            .display_path()
            .map_or_else(super::home, Path::to_path_buf);
        self.split(spot.tab, path, window, cx);
    }

    /// The split button's command, for the pane in use. A page over the whole width has no button
    /// and nothing to split.
    pub(super) fn toggle_split_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.page_shown() || self.home_open() {
            self.toggle_split(self.spot_in_use(), window, cx);
        }
    }

    /// The other pane goes to the folder of the one in use, which stays in use; with one pane,
    /// it opens beside it.
    pub(super) fn same_folder_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_shown() {
            return;
        }
        let here = self.active_view().clone();
        let folder = here.read(cx).display_path().map(Path::to_path_buf);
        let Some(folder) = folder else {
            return;
        };
        let spot = self.spot_in_use();
        if let Some(next) = self.shown().next(spot) {
            self.activate_spot(next, window, cx);
            self.navigate_active(folder, window, cx);
        } else {
            self.open_in_split(spot.tab, spot.pane, folder, window, cx);
        }
        if let Some((tab, pane)) = self.locate(&here) {
            self.activate_pane(tab, pane, window, cx);
        }
    }

    /// Splits tab `tab_ix`, put together from two tabs (`merge_tabs`), into them again: the side
    /// that came from the dragged tab is that tab once more, right after this one, with its id,
    /// pin and name. Side `keep` is the one shown after.
    fn take_apart(
        &mut self,
        tab_ix: usize,
        keep: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.tabs.remove(tab_ix);
        let shown = tab.panes[keep.min(1)].view.entity_id();
        let (left, right, pair) = tab.part();
        if let Some(compare) = pair.compare {
            compare.end(cx);
        }
        // A new tab takes its share again.
        self.release_tab_widths();
        self.tabs.splice(tab_ix..tab_ix, [left, right]);
        self.sort_tabs();
        self.active = self
            .tabs
            .iter()
            .position(|t| t.panes.iter().any(|p| p.view.entity_id() == shown))
            .unwrap_or(0);
        self.sync_locks(cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Drops tab `from` on the right half of the content area: merges it with tab `into` as a split, `from` on the right.
    /// A pinned `from` keeps its pin: the merged tab is pinned too, in the place `from` had, so
    /// closing a side later doesn't leave the pinned folder behind as an ordinary tab (#1300).
    pub(crate) fn merge_tabs(
        &mut self,
        from: usize,
        into: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from == into
            || from >= self.tabs.len()
            || into >= self.tabs.len()
            || self.tabs[from].is_split()
            || self.tabs[into].is_split()
        {
            return;
        }
        let moved = self.tabs.remove(from);
        let mut into = if from < into { into - 1 } else { into };
        let carries_pin = moved.pinned && !self.tabs[into].pinned;
        let mut tab = self
            .tabs
            .remove(into)
            .join(moved, super::sides::Pair::default());
        tab.hold_all();
        tab.active_pane = 1;
        if carries_pin {
            // Back among the pinned tabs, where `from` was (they are always a prefix).
            into = from.min(self.tabs.iter().filter(|t| t.pinned).count());
        }
        self.tabs.insert(into, tab);
        self.sync_locks(cx);
        self.active = into;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn pair_columns(&self) -> Columns {
        Columns::new(2, Some([self.drawn_ratio(), 1., 1.]), 0.)
    }

    fn pane_columns(&self, drawn: Shown) -> Columns {
        match drawn.layout {
            PaneLayout::Single | PaneLayout::Rows => Columns::new(1, None, 0.),
            PaneLayout::Columns | PaneLayout::Grid => self.pair_columns(),
            PaneLayout::FourColumns => {
                let saved = self.pair().and_then(|p| p.grid?.column_splits);
                let min = theme::scaled_px(190.) / self.panes_width_hint().max(px(1.));
                Columns::new(drawn.spots().count(), saved, min)
            }
        }
    }

    /// Before paint, give every visible explorer its own geometry, peer and focus state.
    pub(super) fn sync_panes(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        // Selecting belongs to one split. Changing tabs or returning to one pane
        // must not turn plain clicks in an unrelated folder into toggles.
        if let Some(owner) = self.pane_tools.selecting {
            let available = self.pane_height;
            self.pane_height = (available - self.pane_tools.selection_height()).max(px(1.));
            let now = self.drawn();
            if !now.is_split()
                || now
                    .get(0)
                    .is_none_or(|s| self.view_at(s).entity_id() != owner)
            {
                self.pane_tools.selecting = None;
                self.pane_height = available;
            }
        }
        let drawn = self.drawn();
        let split = drawn.is_split();
        let in_use = shown.active();
        let views: Vec<Entity<Explorer>> = shown
            .spots()
            .map(|spot| self.view_at(spot).clone())
            .collect();
        let covered = |i: usize| self.page_icon(views[i].entity_id()).is_some();
        let columns = self.pane_columns(drawn);
        let syncable = self.pair_syncable();
        let pair = self.pair();
        let (synced, comparing) = (
            syncable && pair.is_some_and(|p| p.synced),
            pair.is_some_and(|p| p.compare.is_some()),
        );
        let shared = if split {
            self.preview_beside(&views, in_use, drawn.layout, columns, cx)
        } else {
            None
        };
        let docked = shared.and_then(SharedPreview::dock_size).is_some();
        let reserve = shared.map_or(px(0.), SharedPreview::reserve);
        let rows = drawn.layout.rows()
            && (!docked || drawn.get(in_use % columns.count + columns.count).is_some());
        let row_ratio = self.drawn_row_ratio();
        let zooms = crate::settings::SettingsStore::global(cx)
            .read(cx)
            .settings
            .quick_tools
            .zooms;
        let targets =
            self.active_view()
                .read(cx)
                .pane
                .targets
                .for_layout(shown.layout, views.len(), |i| {
                    if covered(i) {
                        return None;
                    }
                    views[i].read(cx).current_path()
                });
        let (mut selected, mut contributors) = (0, 0);
        for (i, view) in views.iter().enumerate() {
            let (share, trailing) = columns.cell(i, views.len());
            let height = rows.then(|| {
                let first = i < columns.count;
                self.pane_height * if first { row_ratio } else { 1. - row_ratio }
            });
            let slot = shown.layout.slots()[i];
            let info = PaneInfo {
                slot,
                zoom: zooms[slot].clamp(70, 180),
                split,
                selecting: self.pane_tools.selecting.is_some() && !covered(i),
                beside: shown.is_split(),
                drives: self.pane_tools.drives,
                tools_width: self.pane_tools.width(),
                active: i == in_use,
                targets: targets.at(i),
                synced: synced && i < 2,
                syncable,
                comparing: comparing && i < 2,
                pair_toggles: shown.is_split() && i == if split { 1 } else { in_use },
                share: if docked { 1. } else { share },
                height,
                reserve,
                trailing: shared.is_some() && !docked && trailing,
                preview_host: shared.filter(|_| i == in_use),
            };
            // Read the list's counters while already visiting each pane. Keep path
            // construction and deduplication out of the render loop.
            let count = view.update(cx, |e, cx| {
                e.set_pane_info(info, cx);
                e.pane_pick_count()
            });
            if split && count > 0 && !covered(i) {
                selected += count;
                contributors += 1;
            }
        }
        self.pane_tools.selection = (contributors > 1 || self.pane_tools.selecting.is_some())
            .then_some((selected, contributors));
        self.shared_preview = shared;
        self.note_panes_drawn(cx);
    }

    /// Keep the path bar, status line and several entries accessible in either row.
    fn row_min_fraction(&self) -> f32 {
        (theme::scaled_px(164.) / self.pane_height.max(px(1.))).clamp(0.15, 0.5)
    }

    fn drawn_row_ratio(&self) -> f32 {
        let least = self.row_min_fraction();
        self.pair()
            .and_then(|pair| pair.grid)
            .map_or(0.5, |grid| grid.row_ratio.clamp(least, 1. - least))
    }

    /// The pane follows the active list. A column view already previews in its last column.
    /// The split drop zone uses this same calculation to leave room for the preview.
    fn preview_beside(
        &self,
        views: &[Entity<Explorer>],
        in_use: usize,
        layout: PaneLayout,
        columns: Columns,
        cx: &gpui::App,
    ) -> Option<SharedPreview> {
        let host = &views[in_use];
        if self.page_icon(host.entity_id()).is_some() {
            return None;
        }
        let active = host.read(cx);
        let side = active.display.preview_pane && !active.columns_active();
        if matches!(layout, PaneLayout::Grid | PaneLayout::FourColumns) {
            // Keep the other lists available for cross-pane picks. Space can
            // still open Quick Look on a checked file.
            let show = active.quick_look.open
                || (side
                    && self.pane_tools.selecting.is_none()
                    && !active.in_pane_pick()
                    && active.has_preview_selection());
            return show.then(|| {
                SharedPreview::docked(self.panes_width_hint(), self.pane_height, columns.count)
            });
        }
        if !side {
            return None;
        }
        let lists = views.iter().enumerate().map(|(i, view)| {
            let pane = view.read(cx);
            (
                columns.cell(i, views.len()).0,
                pane.bare_list_width(),
                pane.comfy_list_width(),
            )
        });
        crate::explorer::shared_preview(
            self.last_viewport_width,
            self.panes_width_hint(),
            lists,
            crate::prefs::preview_width(),
            crate::prefs::preview_room(),
        )
    }

    /// The left pane's share of the width: the divider's place, but with room for both panes in
    /// a window that got narrower since.
    pub(super) fn drawn_ratio(&self) -> f32 {
        let ratio = self.pair().map_or(0.5, |pair| pair.ratio);
        let least = (super::sides::side_min() / self.panes_width_hint()).clamp(0., 0.5);
        ratio.clamp(least, 1. - least)
    }

    /// How far from the content's left edge the two panes meet: the ratio applies to what the
    /// shared preview leaves.
    pub(super) fn divider_at(&self) -> gpui::Pixels {
        (self.panes_width_hint() - self.preview_reserve()) * self.drawn_ratio()
    }

    /// The room the shared preview takes at the right end of the panes, its gap included.
    fn preview_reserve(&self) -> gpui::Pixels {
        self.shared_preview
            .map_or(px(0.), crate::explorer::SharedPreview::reserve)
    }

    /// Tells the panes that came to the front since the last frame, and the ones now behind
    /// another tab, so what those keep up to date waits until they are back. One that went to
    /// another window hears from that one.
    fn note_panes_drawn(&mut self, cx: &mut Context<Self>) {
        let drawn = self.drawn();
        let same = drawn.spots().count() == self.panes_drawn.len()
            && drawn
                .spots()
                .zip(&self.panes_drawn)
                .all(|(spot, drawn)| self.view_at(spot).entity_id() == drawn.entity_id());
        if same {
            return;
        }
        let now: Vec<Entity<Explorer>> = drawn
            .spots()
            .map(|spot| self.view_at(spot).clone())
            .collect();
        let before = std::mem::replace(
            &mut self.panes_drawn,
            now.iter().map(Entity::downgrade).collect(),
        );
        for view in before.iter().filter_map(gpui::WeakEntity::upgrade) {
            if !now.contains(&view) && self.locate(&view).is_some() {
                view.update(cx, |e, cx| e.set_tab_behind(true, cx));
            }
        }
        for view in now {
            view.update(cx, |e, cx| e.set_tab_behind(false, cx));
        }
    }

    /// The divider between the panes moved: they share what the tab's preview leaves at that
    /// ratio, each keeping at least `pane_min()` so the top bar and columns don't get crushed.
    fn drag_pane_gutter(&mut self, x: gpui::Pixels, window: &Window, cx: &mut Context<Self>) {
        let reserve = self.preview_reserve();
        self.sidebar_is_rail();
        let width = window.viewport_size().width
            - theme::sidebar_width()
            - reserve
            - self.pane_tools.width();
        let ratio = (x - theme::sidebar_width() - self.pane_tools.left()) / width.max(px(1.));
        let drawn = self.drawn();
        if drawn.layout == PaneLayout::FourColumns {
            if let Some(index) = self.dividers.panes {
                let cuts = self.pane_columns(drawn).moved(index, ratio);
                self.set_column_splits(Some(cuts), cx);
            }
            return;
        }
        let minimum = if self.pair().is_some_and(|pair| pair.grid.is_some()) {
            super::sides::side_min()
        } else {
            pane_min()
        };
        let min = (minimum / width.max(px(1.))).clamp(0.15, 0.5);
        self.set_ratio(ratio.clamp(min, 1. - min), cx);
    }

    fn set_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        if let Some(pair) = self.pair_mut() {
            pair.ratio = ratio;
            cx.notify();
        }
    }

    fn set_column_splits(&mut self, cuts: Option<[f32; 3]>, cx: &mut Context<Self>) {
        if let Some(grid) = self.pair_mut().and_then(|pair| pair.grid.as_mut())
            && grid.column_splits != cuts
        {
            grid.column_splits = cuts;
            cx.notify();
        }
    }

    /// The title row (search box, window buttons) over the tab's panes. The active pane draws it,
    /// with its own search box; it spans both panes of a split, so splitting doesn't move it.
    /// With the tabs in the title bar the window draws the title row (`title_bar.rs`), and the
    /// search is in each pane's path box.
    /// A side showing Home has Home's title row while it is the active one (#1031).
    pub(super) fn render_panes(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let home_row = self.home_title_row(window, cx);
        let title_row = home_row.or_else(|| {
            if Self::tabs_in_title(cx) {
                return None;
            }
            let view = self.active_view().clone();
            let title = self.title_layout.clone();
            let switcher = self.pane_switcher(cx);
            let row = view.update(cx, |e, cx| e.render_title_row(&title, switcher, window, cx));
            // Without the sidebar's column (`theme::sidebar_gone`), the row starts with what its
            // top row had: the mark and Settings.
            if !theme::sidebar_gone() {
                return Some(row);
            }
            Some(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(Self::window_lead(cx))
                    .child(div().flex_1().min_w_0().child(row))
                    .into_any_element(),
            )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(title_row)
            .children(self.tab_strip_under_bar(window, cx))
            .children(self.pane_selection_bar(cx))
            .child(self.with_quick_tools(self.render_pane_area(window, cx), cx))
            .into_any_element()
    }

    fn render_pane_area(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let drawn = self.drawn();
        if !drawn.is_split() {
            return div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .child(self.active_view().clone())
                .into_any_element();
        }
        let gap = theme::paper_gap();
        let docked = self
            .shared_preview
            .and_then(SharedPreview::dock_size)
            .is_some();
        let shared = self.shared_preview.and_then(|shared| {
            let host = self.active_view().clone();
            let preview = host.update(cx, |e, cx| e.render_shared_preview(window, cx))?;
            Some(
                div()
                    .absolute()
                    .when(docked, |d| d.debug_selector(|| "pane-large-preview".into()))
                    .top_0()
                    .bottom(gap)
                    .right(gap)
                    .w(shared.width)
                    .child(preview),
            )
        });
        let columns = self.pane_columns(drawn);
        let total = drawn.spots().count();
        let reserve = self.shared_preview.map_or(px(0.), SharedPreview::reserve);
        let lists_width = self.panes_width_hint() - reserve;
        let mut area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full();
        // Keep the active column on the left, including its other row in the grid.
        // The underlying slots, paths, selection and saved split positions stay put.
        let across = if docked { 1 } else { columns.count };
        let mut spots = drawn
            .spots()
            .enumerate()
            .filter(|(i, _)| !docked || i % columns.count == drawn.active() % columns.count)
            .peekable();
        let mut rows = false;
        while spots.peek().is_some() {
            let mut row = div().flex().w_full().min_h_0();
            for (i, spot) in spots.by_ref().take(across) {
                let pane = self
                    .render_home_side(i, spot, window, cx)
                    .unwrap_or_else(|| self.view_at(spot).clone().into_any_element());
                let (share, trailing) = columns.cell(i, total);
                let cell = if docked {
                    div().h_full().w(lists_width).flex_none().child(pane)
                } else if trailing {
                    self.render_split_right(self.view_at(spot).entity_id(), pane, window)
                } else {
                    div()
                        .h_full()
                        .w(lists_width * share)
                        .flex_none()
                        .child(pane)
                };
                row = row.child(cell.debug_selector(move || format!("pane-cell-{i}")));
            }
            if spots.peek().is_some() {
                rows = true;
                area = area.child(row.flex_none().h(gpui::relative(self.drawn_row_ratio())));
            } else {
                area = area.child(row.flex_1());
            }
        }
        // Each divider is a single target across the grid. Put the grips away from the
        // intersection so neither covers the other one's hit area.
        for index in 0..across - 1 {
            let gutter = div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(lists_width * columns.divider(index))
                .w(px(0.))
                .when(rows && drawn.get(3).is_none(), |d| {
                    d.h(gpui::relative(self.drawn_row_ratio()))
                })
                .child(self.column_handle(index, rows && drawn.get(3).is_some(), cx));
            area = area.child(gutter);
        }
        if rows {
            let gutter = div()
                .absolute()
                .left_0()
                .right(reserve + gap)
                .top(gpui::relative(self.drawn_row_ratio()))
                .h(px(0.))
                .child(self.row_handle(across > 1, cx));
            area = area.child(gutter);
        }
        area.children(shared).into_any_element()
    }

    fn column_handle(
        &self,
        index: usize,
        grid: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = ["pane-gutter", "pane-gutter-2", "pane-gutter-3"][index];
        let gap = theme::paper_gap();
        let hit = div()
            .absolute()
            .top_0()
            .bottom(gap)
            .left(-gap / 2. - theme::s_6())
            .w(theme::s_12())
            .flex()
            .items_center()
            .justify_center()
            .when(grid, |d| {
                d.pb(self.pane_height * (1. - self.drawn_row_ratio()))
            });
        let pill = div()
            .w(theme::scaled_px(3.))
            .h(theme::s_32() + theme::s_8())
            .rounded(theme::R_FULL)
            .bg(theme::line_strong());
        Splitter::new(id, gpui::CursorStyle::ResizeColumn)
            .round(true)
            .dragging(self.dividers.panes == Some(index))
            .on_start(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.dividers.panes = Some(index);
                cx.notify();
            }))
            .on_double_click(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                if this.drawn().layout == PaneLayout::FourColumns {
                    this.set_column_splits(None, cx);
                } else {
                    this.set_ratio(0.5, cx);
                }
            }))
            .on_drag(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                this.drag_pane_gutter(e.position.x, window, cx);
            }))
            .on_end(cx.listener(move |this, _: &DragEnd, _, cx| {
                if this.dividers.panes == Some(index) {
                    this.dividers.panes = None;
                    cx.notify();
                }
            }))
            .render(hit, pill)
            .debug_selector(move || id.into())
    }

    fn row_handle(&self, grid: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hit = div()
            .absolute()
            .left_0()
            .right_0()
            .top(-theme::paper_gap() / 2. - theme::s_6())
            .h(theme::s_12())
            .flex()
            .items_center()
            .justify_center()
            .when(grid, |d| d.pl(self.divider_at()));
        let pill = div()
            .h(theme::scaled_px(3.))
            .w(theme::s_32() + theme::s_8())
            .rounded(theme::R_FULL)
            .bg(theme::line_strong());
        Splitter::new("pane-row-gutter", gpui::CursorStyle::ResizeRow)
            .round(true)
            .dragging(self.dividers.rows)
            .on_start(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.dividers.rows = true;
                cx.notify();
            }))
            .on_double_click(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.set_row_ratio(0.5, cx);
            }))
            .on_drag(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let height = this.pane_height.max(px(1.));
                let ratio = (e.position.y
                    - Self::top_rows_height(cx)
                    - this.pane_tools.top()
                    - this.pane_tools.selection_height())
                    / height;
                this.set_row_ratio(ratio, cx);
            }))
            .on_end(cx.listener(|this, _: &DragEnd, _, cx| {
                if std::mem::take(&mut this.dividers.rows) {
                    cx.notify();
                }
            }))
            .render(hit, pill)
            .debug_selector(|| "pane-row-gutter".into())
    }

    fn set_row_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        let least = self.row_min_fraction();
        if let Some(grid) = self.pair_mut().and_then(|pair| pair.grid.as_mut()) {
            grid.row_ratio = ratio.clamp(least, 1. - least);
            cx.notify();
        }
    }

    /// The right pane, the view `id`, drawn as `right`. Just split, it slides in from the right
    /// as it fades in, already laid out (the left pane has its new width at once) and taking
    /// clicks.
    fn render_split_right(
        &self,
        id: gpui::EntityId,
        right: AnyElement,
        window: &Window,
    ) -> gpui::Div {
        let pane = div().h_full().flex_1().min_w_0().child(right);
        if self.split_cue.0 == Some(id) {
            let ease = crate::motion::ease_out;
            self.split_cue
                .1
                .slide(pane, window, ease, crate::motion::SLIDE_LG, 0.)
        } else {
            pane
        }
    }

    /// While dragging a tab over the content area, the right half is a drop zone for split view
    /// (Arc's split gesture). With the tabs on top and the window split, the side the tab isn't
    /// on is. None where the split would show nothing of it: in a window too narrow for two
    /// folders, or with a page that takes the whole width.
    pub(super) fn render_split_drop_zone(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let from = self.tab_drag.tab?;
        let into = self.active;
        let on_top = self.window_sides(cx);
        if self.too_narrow()
            || self.tabs.get(from).is_none_or(Tab::is_split)
            || !self.can_be_beside(from)
        {
            return None;
        }
        if on_top {
            // The last tab of the window has nothing to go beside.
            if self.tabs.len() < 2 {
                return None;
            }
        } else if from == into || self.tabs[into].is_split() {
            return None;
        }
        // Exactly the paper the tab goes to (#3097): beside the preview, not over it. With one
        // side, the one it would open, whose preview follows the tab dropped there.
        let to_right = self.sides.is_none() || !self.is_right(from);
        let reserve = if self.sides.is_none() {
            let dropped = self.tabs[from].view();
            self.preview_beside(
                &[self.active_view().clone(), dropped.clone()],
                1,
                PaneLayout::Columns,
                self.pair_columns(),
                cx,
            )
            .map_or(px(0.), crate::explorer::SharedPreview::reserve)
        } else {
            self.preview_reserve()
        };
        let share = if to_right {
            1. - self.drawn_ratio()
        } else {
            self.drawn_ratio()
        };
        let width = (self.panes_width_hint() - reserve) * share - theme::paper_gap();
        let title = self.tabs[from].view().read(cx).tab_title();
        Some(
            div()
                .id("split-drop-zone")
                .debug_selector(|| "split-drop-zone".into())
                .absolute()
                .top(Self::top_rows_height(cx))
                .bottom(theme::paper_gap())
                .map(|zone| {
                    if to_right {
                        zone.right(theme::paper_gap() + reserve)
                    } else {
                        zone.left(theme::sidebar_width())
                    }
                })
                .w(width)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::r_paper())
                .border_2()
                .border_color(theme::signal_line())
                .bg(theme::signal_wash())
                .text_color(theme::text())
                .font_weight(theme::FW_STRONG)
                .child(t!("split.drop_here", name = title).to_string())
                .drag_over::<DraggedTab>(|s, _, _, _| s.border_color(theme::signal()))
                .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                    // The tab may already have moved during the drag; use its current index.
                    let from = this.tab_drag.tab.take().unwrap_or(dragged.ix);
                    if on_top {
                        this.move_to_side(from, to_right, None, cx);
                        this.focus_active(window, cx);
                    } else {
                        this.merge_tabs(from, into, window, cx);
                    }
                }))
                .into_any_element(),
        )
    }

    /// Content area width (right of the sidebar), from the last painted viewport width.
    pub(super) fn panes_width_hint(&self) -> gpui::Pixels {
        self.sidebar_is_rail();
        self.last_viewport_width - theme::sidebar_width() - self.pane_tools.width()
    }
}
