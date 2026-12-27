// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The layout switcher keeps a tab's slots in reading order. Switching from four panes to
//! one or two only hides the other explorers. Each keeps its own history, cursor and search.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{AnyElement, App, Context, Entity, Window, div, prelude::*};
use rust_i18n::t;

use super::{Tab, Workspace};
use crate::assets::Icon;
use crate::explorer::{Explorer, PaneCopy};
use crate::settings::{PaneGrid, PaneLayout};
use crate::shell::{KnownFolder, PlaceKind};
use crate::theme;

impl Tab {
    pub(super) fn layout(&self) -> PaneLayout {
        match self.panes.len() {
            0 | 1 => PaneLayout::Single,
            2 => match self.pair.grid {
                Some(grid) if grid.layout == PaneLayout::Single => PaneLayout::Single,
                _ => PaneLayout::Columns,
            },
            _ => self.pair.grid.map_or(PaneLayout::Grid, |grid| grid.layout),
        }
    }

    pub(super) fn visible_slots(&self) -> impl Iterator<Item = usize> + use<> {
        let count = self.panes.len();
        self.layout()
            .slots()
            .iter()
            .copied()
            .filter(move |&slot| slot < count)
    }

    /// A stale session or a pane that could not be saved must not leave the keyboard on a
    /// hidden pane. Three folders can also result from closing one in the four-pane view.
    pub(super) fn restore_grid(&mut self, grid: Option<PaneGrid>, active: usize) {
        self.pair.grid = grid
            .map(|g| PaneGrid {
                layout: g.layout,
                row_ratio: g.row_ratio.clamp(0.15, 0.85),
            })
            .or_else(|| {
                (self.panes.len() > 2).then_some(PaneGrid {
                    layout: PaneLayout::Grid,
                    row_ratio: 0.5,
                })
            });
        self.active_pane = if self.visible_slots().any(|p| p == active) {
            active
        } else {
            0
        };
    }
}

impl Workspace {
    pub(super) fn on_pane_pick(
        &self,
        source: &Entity<Explorer>,
        control: bool,
        cx: &mut Context<Self>,
    ) {
        let shown = self.drawn();
        if !shown.spots().any(|spot| self.view_at(spot) == source) {
            return;
        }
        for spot in shown.spots() {
            let view = self.view_at(spot);
            if view != source && self.page_icon(view.entity_id()).is_none() {
                view.update(cx, |e, cx| e.other_pane_picked(control, cx));
            }
        }
    }

    pub(super) fn release_pane_picks(&self, cx: &mut Context<Self>) {
        for spot in self.drawn().spots() {
            let view = self.view_at(spot);
            if view.read(cx).in_pane_pick() {
                view.update(cx, |e, _| e.release_pane_pick());
            }
        }
    }

    /// Materialize paths only when copying. Preserve pane and row order, including in a
    /// search. A file picked through multiple views of a directory is copied just once.
    pub(super) fn copy_panes(
        &self,
        source: &Entity<Explorer>,
        action: &PaneCopy,
        cx: &mut Context<Self>,
    ) {
        let mut items: Option<Vec<(PathBuf, bool)>> = None;
        let mut multiple = false;
        for spot in self.drawn().spots() {
            let view = self.view_at(spot);
            let pane = view.read(cx);
            if pane.in_pane_pick() && self.page_icon(view.entity_id()).is_none() {
                let selected = pane.menu_targets();
                if let Some(items) = &mut items {
                    multiple |= !items.is_empty() && !selected.is_empty();
                    items.extend(selected);
                } else {
                    items = Some(selected);
                }
            }
        }
        if multiple && let Some(items) = &mut items {
            let mut seen = std::collections::HashSet::with_capacity(items.len());
            items.retain(|(path, _)| seen.insert(arke_core::path::key(path)));
        }
        source.update(cx, |e, cx| e.copy_pane_items(action, items, cx));
    }

    /// The window split with a strip for each side is for ordinary two-pane tabs. A grid
    /// belongs to its tab, even when that tab is on top. Keep one strip in that case.
    pub(super) fn window_sides(&self, cx: &App) -> bool {
        Self::horizontal_tabs(cx) && !self.tabs.iter().any(|t| t.pair.grid.is_some())
    }

    /// Creates only slots that have not been opened yet. Also used on restore, undo-close
    /// and when moving an entire grid to another window.
    pub(super) fn add_panes(
        &mut self,
        ix: usize,
        paths: impl IntoIterator<Item = PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths
            .into_iter()
            .take(4_usize.saturating_sub(self.tabs[ix].panes.len()))
        {
            let mut pane = self.make_pane(path, None, Instant::now(), window, cx);
            pane.free = self.tabs[ix].pinned;
            self.tabs[ix].panes.push(pane);
        }
    }

    /// Reuse the current folder for slot one. The shell's known folders honor redirection
    /// (including localized Downloads and Documents). Never probe the disk on the UI thread.
    fn slot_path(&self, slot: usize, cx: &App) -> PathBuf {
        let view = self.active_view().read(cx);
        let known = match slot {
            1 => KnownFolder::Documents,
            2 => KnownFolder::Downloads,
            _ => {
                let profile = super::home();
                return profile
                    .ancestors()
                    .last()
                    .filter(|p| p.has_root())
                    .map_or_else(|| self.current_dir(cx), Path::to_path_buf);
            }
        };
        view.places
            .iter()
            .find(|p| p.kind == PlaceKind::Folder(known))
            .map_or_else(|| self.current_dir(cx), |p| p.path.clone())
    }

    pub(super) fn set_pane_layout(
        &mut self,
        layout: PaneLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page_shown() && !self.home_open() {
            return;
        }
        let before = self.shown();
        if before.layout == layout && before.spots().count() == layout.slots().len() {
            return;
        }
        if self.sides.is_some() {
            self.join_sides(cx);
        }
        let ix = self.active;
        let count = self.tabs[ix].panes.len();
        let wanted = layout.slots().last().copied().unwrap_or(0) + 1;
        let paths: Vec<_> = (count..wanted).map(|i| self.slot_path(i, cx)).collect();
        self.add_panes(ix, paths, window, cx);
        let tab = &mut self.tabs[ix];
        let row_ratio = tab.pair.grid.map_or(0.5, |g| g.row_ratio);
        tab.restore_grid(Some(PaneGrid { layout, row_ratio }), tab.active_pane);
        // Recompute comparison marks for the new main pair. Never sync a hidden folder.
        if let Some(compare) = tab.pair.compare.take() {
            compare.end(cx);
            if layout != PaneLayout::Single {
                tab.pair.compare = Some(super::saved::CompareState::default());
            }
        }
        if layout == PaneLayout::Single
            || before.layout == PaneLayout::Rows
            || layout == PaneLayout::Rows
        {
            tab.pair.synced = false;
        }
        self.dividers.panes = false;
        self.dividers.rows = false;
        self.sync_locks(cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn focus_slot(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown();
        if let Some(at) = shown.layout.slots().iter().position(|&n| n == slot)
            && let Some(spot) = shown.get(at)
        {
            self.activate_spot(spot, window, cx);
        }
    }

    pub(super) fn refresh_panes(&self, window: &mut Window, cx: &mut Context<Self>) {
        for spot in self.shown().spots() {
            self.view_at(spot)
                .update(cx, |e, cx| e.refresh(&crate::explorer::Refresh, window, cx));
        }
    }

    /// Compact, one-click layout selector in both title-bar arrangements.
    pub(super) fn pane_switcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if (self.page_shown() && !self.home_open())
            || self.panes_width_hint() < theme::scaled_px(450.)
        {
            return None;
        }
        let current = self.shown().layout;
        let mut group = crate::components::Segmented::new().into_div();
        for (layout, id, icon, label) in [
            (
                PaneLayout::Single,
                "pane-single",
                Icon::PaneSingle,
                t!("cmd.pane_single"),
            ),
            (
                PaneLayout::Columns,
                "pane-columns",
                Icon::Split,
                t!("cmd.pane_columns"),
            ),
            (
                PaneLayout::Rows,
                "pane-rows",
                Icon::PaneRows,
                t!("cmd.pane_rows"),
            ),
            (
                PaneLayout::Grid,
                "pane-grid",
                Icon::PaneGrid,
                t!("cmd.pane_grid"),
            ),
        ] {
            let segment = crate::explorer::view_segment(
                id,
                icon,
                current == layout,
                label,
                cx.listener(move |this, _, window, cx| this.set_pane_layout(layout, window, cx)),
            );
            group = group.child(div().debug_selector(move || id.into()).child(segment));
        }
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .pr(theme::s_6())
                .child(group)
                .children(self.title_tools(cx))
                .into_any_element(),
        )
    }
}
