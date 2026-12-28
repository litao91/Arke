// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! A split behaves like one selection for copying. Each list keeps its own rows and range
//! anchor. Only a selection made by the user can join the group in another pane.

use std::path::PathBuf;

use gpui::Context;

use super::{Explorer, ExplorerEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanePick {
    /// A highlight from navigation or a search's first hit is not a user pick.
    #[default]
    Idle,
    /// An ordinary selection, eligible to start a group in the active pane.
    Local,
    /// Remember which list had focus before the first Ctrl+click can move it.
    /// A modifier change alone must never change the selection or clipboard.
    BeforeCtrl { active: bool },
    /// Part of a shared selection, independent of whether Ctrl is still held.
    Shared,
}

impl PanePick {
    const fn joins_group(self, active_now: bool) -> bool {
        match self {
            Self::Idle => false,
            // A mouse event can arrive with Ctrl already held, without a key event.
            Self::Local => active_now,
            Self::BeforeCtrl { active } => active,
            Self::Shared => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PaneCopy {
    Files,
    Paths,
    Into(PathBuf),
}

impl Explorer {
    pub(crate) const fn has_local_pane_pick(&self) -> bool {
        matches!(
            self.pane_pick,
            PanePick::Local | PanePick::BeforeCtrl { .. }
        )
    }

    pub(crate) fn pane_control_changed(&mut self, held: bool, active: bool) {
        self.pane_pick = match (self.pane_pick, held) {
            (PanePick::Local, true) => PanePick::BeforeCtrl { active },
            (PanePick::BeforeCtrl { .. }, false) => PanePick::Local,
            // Shift and Alt can change while Ctrl is still down.
            (pick, _) => pick,
        };
    }

    /// Enter with the user's existing picks. Every visible list participates, even
    /// an empty one, so moving focus never changes what the copy buttons operate on.
    pub(super) fn sync_pane_selection(&mut self, selecting: bool) {
        if selecting {
            if self.pane_pick == PanePick::Idle {
                self.clear_pane_pick();
            }
            self.pane_pick = PanePick::Shared;
            self.press.hover_pick.clear();
            self.press.rename_wait = None;
        } else if self.pane.selecting {
            self.clear_pane_pick();
        }
    }

    pub(super) fn begin_pane_pick(&mut self, additive: bool, cx: &mut Context<Self>) {
        if !self.pane.split {
            self.pane_pick = PanePick::Local;
            return;
        }
        let additive = additive || self.pane.selecting;
        let next = if additive {
            PanePick::Shared
        } else {
            PanePick::Local
        };
        // Within a pane the usual click, range and marquee handlers do all the work.
        if self.pane_pick == next {
            return;
        }
        if additive && !self.pane_pick.joins_group(self.pane.active) {
            self.clear_pane_pick();
        }
        self.pane_pick = next;
        cx.emit(ExplorerEvent::PanePick { additive });
    }

    /// A new folder or query drops the old picks here. In explicit selection mode
    /// the other lists keep their checks, including while this one is loading.
    pub(super) fn end_pane_pick(&mut self, cx: &mut Context<Self>) {
        if self.pane.split && !self.pane.selecting && self.in_pane_pick() {
            cx.emit(ExplorerEvent::PanePick { additive: false });
        }
        self.pane_pick = PanePick::Idle;
    }

    pub(crate) fn clear_pane_pick(&mut self) {
        self.pane_pick = PanePick::Idle;
        self.press.on_release = None;
        self.press.hover_pick.clear();
        if self.search.mode {
            // Search usually treats the current hit as selected until the first interaction.
            self.search_pick.picked = true;
            self.search_pick.selection.clear();
        } else {
            self.drop_level_pick();
            self.selection.clear();
        }
    }

    pub(crate) fn other_pane_picked(&mut self, additive: bool, cx: &mut Context<Self>) {
        if additive && self.pane_pick.joins_group(self.pane.active) {
            self.pane_pick = PanePick::Shared;
            return;
        }
        let highlighted = if self.search.mode {
            self.search_selected_count() != 0
        } else {
            !self.selection.is_empty() || self.has_level_pick()
        };
        if self.pane_pick != PanePick::Idle || highlighted {
            self.clear_pane_pick();
            cx.notify();
        }
    }

    pub(crate) const fn in_pane_pick(&self) -> bool {
        matches!(self.pane_pick, PanePick::Shared)
    }

    /// Count selected rows without walking a listing or resolving paths.
    pub(crate) fn pane_pick_count(&self) -> usize {
        if !self.in_pane_pick() {
            0
        } else if self.search.mode {
            self.search_pick.selection.len()
        } else {
            self.selection.len()
        }
    }

    pub(super) fn copy_selection(&mut self, action: PaneCopy, cx: &mut Context<Self>) {
        if self.pane.split {
            cx.emit(ExplorerEvent::PaneCopy(action));
        } else {
            self.copy_pane_items(&action, None, cx);
        }
    }

    /// Keep the normal clipboard, path-formatting, conflict and undo handling. A move or
    /// cut deliberately never goes through this route.
    pub(crate) fn copy_pane_items(
        &mut self,
        action: &PaneCopy,
        items: Option<Vec<(PathBuf, bool)>>,
        cx: &mut Context<Self>,
    ) {
        // Toggling off the last picked row must not copy the current directory instead.
        if items.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        match (action, items) {
            (PaneCopy::Files, None) => self.put_on_clipboard(false, cx),
            (PaneCopy::Files, Some(items)) => {
                let paths = items.into_iter().map(|(p, _)| p).collect();
                self.put_paths_on_clipboard(paths, cx);
            }
            (PaneCopy::Paths, items) => {
                self.copy_paths(&items.unwrap_or_else(|| self.menu_targets()), cx);
            }
            (PaneCopy::Into(folder), items) => {
                let mut paths: Vec<_> = items
                    .unwrap_or_else(|| self.menu_targets())
                    .into_iter()
                    .map(|(p, _)| p)
                    .collect();
                // A destination may itself contribute to the Ctrl selection. Avoid creating
                // extra copies of items that already live there.
                let elsewhere = |p: &PathBuf| p.parent() != Some(folder.as_path());
                if paths.iter().any(elsewhere) {
                    paths.retain(elsewhere);
                }
                self.transfer_to_pane(paths, folder.clone(), false, cx);
            }
        }
    }
}
