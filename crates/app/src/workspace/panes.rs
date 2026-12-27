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
use rust_i18n::t;

use super::sides::Spot;
use super::{DraggedTab, Tab, Workspace};
use crate::explorer::{Explorer, PaneInfo};
use crate::settings::PaneLayout;
use crate::splitter::{DragEnd, Splitter};
use crate::theme;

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

    /// Before paint, give every visible explorer its own geometry, peer and focus state.
    pub(super) fn sync_panes(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        let drawn = self.drawn();
        let split = drawn.is_split();
        let in_use = shown.active();
        let views: Vec<Entity<Explorer>> = shown
            .spots()
            .map(|spot| self.view_at(spot).clone())
            .collect();
        let covered = |i: usize| self.page_icon(views[i].entity_id()).is_some();
        let ratio = self.drawn_ratio();
        let syncable = self.pair_syncable();
        let pair = self.pair();
        let synced = syncable && pair.is_some_and(|p| p.synced);
        let comparing = pair.is_some_and(|p| p.compare.is_some());
        // One preview on the right follows the active folder in either row. The widest
        // requirement in each column determines how much room that column must keep.
        let active = self.active_view().read(cx);
        let columns = drawn.layout.columns();
        let shared =
            if split && !covered(in_use) && active.display.preview_pane && !active.columns_active()
            {
                let widths = |measure: fn(&Explorer) -> gpui::Pixels| {
                    let mut widths = [px(0.); 2];
                    for (i, view) in views.iter().enumerate() {
                        let w = measure(view.read(cx));
                        if !columns || (i == 2 && views.len() == 3) {
                            // A full-width row needs its minimum only once across the two shares.
                            widths[0] = widths[0].max(w * ratio);
                            widths[1] = widths[1].max(w * (1. - ratio));
                        } else {
                            widths[i % 2] = widths[i % 2].max(w);
                        }
                    }
                    widths
                };
                crate::explorer::shared_preview(
                    self.last_viewport_width,
                    self.panes_width_hint(),
                    ratio,
                    widths(Explorer::bare_list_width),
                    widths(Explorer::comfy_list_width),
                    crate::prefs::preview_width(),
                    crate::prefs::preview_room(),
                )
            } else {
                None
            };
        let reserve = shared.map_or(px(0.), crate::explorer::SharedPreview::reserve);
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
        for (i, view) in views.iter().enumerate() {
            let left = columns && i % 2 == 0 && i + 1 < views.len();
            let right = columns && i % 2 == 1;
            let height = drawn.layout.rows().then(|| {
                let first = if columns { i < 2 } else { i == 0 };
                self.pane_height * if first { row_ratio } else { 1. - row_ratio }
            });
            let slot = shown.layout.slots()[i];
            let info = PaneInfo {
                slot,
                zoom: zooms[slot].clamp(70, 180),
                split,
                beside: shown.is_split(),
                drives: self.pane_tools.drives,
                tools_width: self.pane_tools.width(),
                active: i == in_use,
                targets: targets.at(i),
                synced: synced && i < 2,
                syncable,
                comparing: comparing && i < 2,
                pair_toggles: shown.is_split() && i == if split { 1 } else { in_use },
                share: if left {
                    ratio
                } else if right {
                    1. - ratio
                } else {
                    1.
                },
                height,
                reserve,
                trailing: shared.is_some() && !left,
                preview_host: shared.filter(|_| i == in_use),
            };
            view.update(cx, |e, cx| e.set_pane_info(info, cx));
        }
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
        let reserve = self
            .shared_preview
            .map_or(px(0.), crate::explorer::SharedPreview::reserve);
        (self.panes_width_hint() - reserve) * self.drawn_ratio()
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
        let reserve = self
            .shared_preview
            .map_or(px(0.), crate::explorer::SharedPreview::reserve);
        self.sidebar_is_rail();
        let width = window.viewport_size().width
            - theme::sidebar_width()
            - reserve
            - self.pane_tools.width();
        let ratio = (x - theme::sidebar_width() - self.pane_tools.left()) / width.max(px(1.));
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
        let shared = self.shared_preview.and_then(|shared| {
            let host = self.active_view().clone();
            let preview = host.update(cx, |e, cx| e.render_shared_preview(window, cx))?;
            Some(
                div()
                    .absolute()
                    .top_0()
                    .bottom(gap)
                    .right(gap)
                    .w(shared.width)
                    .child(preview),
            )
        });
        let rows = drawn.layout.rows();
        let columns = drawn.layout.columns();
        let mut area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full();
        let cells = if columns { 2 } else { 1 };
        let mut spots = drawn.spots().enumerate().peekable();
        while spots.peek().is_some() {
            let mut row = div().flex().w_full().min_h_0();
            for (i, spot) in spots.by_ref().take(cells) {
                let pane = self
                    .render_home_side(i, spot, window, cx)
                    .unwrap_or_else(|| self.view_at(spot).clone().into_any_element());
                let left = columns && i % 2 == 0 && drawn.get(i + 1).is_some();
                let cell = if left {
                    div().h_full().w(self.divider_at()).flex_none().child(pane)
                } else {
                    self.render_split_right(self.view_at(spot).entity_id(), pane, window)
                };
                row = row.child(cell.debug_selector(move || format!("pane-cell-{i}")));
            }
            if spots.peek().is_some() {
                area = area.child(row.flex_none().h(gpui::relative(self.drawn_row_ratio())));
            } else {
                area = area.child(row.flex_1());
            }
        }
        // Each divider is a single target across the grid. Put the grips away from the
        // intersection so neither covers the other one's hit area.
        if columns {
            let gutter = div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(self.divider_at())
                .w(px(0.))
                .when(rows && drawn.get(3).is_none(), |d| {
                    d.h(gpui::relative(self.drawn_row_ratio()))
                })
                .child(self.column_handle(rows && drawn.get(3).is_some(), cx));
            area = area.child(gutter);
        }
        if rows {
            let reserve = self
                .shared_preview
                .map_or(px(0.), crate::explorer::SharedPreview::reserve);
            let gutter = div()
                .absolute()
                .left_0()
                .right(reserve + gap)
                .top(gpui::relative(self.drawn_row_ratio()))
                .h(px(0.))
                .child(self.row_handle(columns, cx));
            area = area.child(gutter);
        }
        area.children(shared).into_any_element()
    }

    fn column_handle(&self, grid: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        Splitter::new("pane-gutter", gpui::CursorStyle::ResizeColumn)
            .round(true)
            .dragging(self.dividers.panes)
            .on_start(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.dividers.panes = true;
                cx.notify();
            }))
            .on_double_click(cx.listener(|this, _: &MouseDownEvent, _, cx| this.set_ratio(0.5, cx)))
            .on_drag(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                this.drag_pane_gutter(e.position.x, window, cx);
            }))
            .on_end(cx.listener(|this, _: &DragEnd, _, cx| {
                if std::mem::take(&mut this.dividers.panes) {
                    cx.notify();
                }
            }))
            .render(hit, pill)
            .debug_selector(|| "pane-gutter".into())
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
                let ratio =
                    (e.position.y - Self::top_rows_height(cx) - this.pane_tools.top()) / height;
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
        let room = self.panes_width_hint() - theme::paper_gap();
        let to_right = self.sides.is_none() || !self.is_right(from);
        let width = if self.sides.is_none() {
            room / 2.
        } else if to_right {
            room * (1. - self.drawn_ratio())
        } else {
            room * self.drawn_ratio() - theme::paper_gap()
        };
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
                        zone.right(theme::paper_gap())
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
