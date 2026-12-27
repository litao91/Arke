// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! A Ctrl gesture starts a fresh group in a split. Each list still owns its selection.
//! Ordinary selections, including items highlighted by navigation, do not join a copy.

use std::path::PathBuf;

use gpui::Context;

use super::{Explorer, ExplorerEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanePick {
    #[default]
    Idle,
    /// A sibling is collecting a selection. An ordinary click here ends that gesture.
    Waiting,
    /// Selected while Ctrl is still down.
    Held,
    /// Available to copy after release. The next Ctrl gesture starts over.
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PaneCopy {
    Files,
    Paths,
    Into(PathBuf),
}

impl Explorer {
    pub(super) fn begin_pane_pick(&mut self, control: bool, cx: &mut Context<Self>) {
        if !self.pane.split {
            self.pane_pick = PanePick::Idle;
            return;
        }
        if control {
            if self.pane_pick == PanePick::Held {
                return;
            }
            // Clear first so Ctrl+clicking an already highlighted row selects it instead of
            // toggling it off. Also clear the previous anchor for a Ctrl+Shift range.
            self.clear_pane_pick();
            self.pane_pick = PanePick::Held;
        } else {
            if self.pane_pick == PanePick::Idle {
                return;
            }
            self.pane_pick = PanePick::Idle;
        }
        cx.emit(ExplorerEvent::PanePick { control });
    }

    fn clear_pane_pick(&mut self) {
        self.pane_pick = PanePick::Idle;
        self.press.on_release = None;
        self.press.hover_pick = None;
        if self.search.mode {
            // Search usually treats the current hit as selected until the first interaction.
            self.search_pick.picked = true;
            self.search_pick.selection.clear();
        } else {
            self.drop_level_pick();
            self.selection.clear();
        }
    }

    pub(crate) fn other_pane_picked(&mut self, control: bool, cx: &mut Context<Self>) {
        if control && matches!(self.pane_pick, PanePick::Idle | PanePick::Ready) {
            self.clear_pane_pick();
            self.pane_pick = PanePick::Waiting;
            cx.notify();
        } else if !control && self.pane_pick != PanePick::Idle {
            self.clear_pane_pick();
            cx.notify();
        }
    }

    pub(crate) const fn in_pane_pick(&self) -> bool {
        matches!(self.pane_pick, PanePick::Held | PanePick::Ready)
    }

    pub(crate) fn release_pane_pick(&mut self) {
        if self.pane_pick == PanePick::Held {
            self.pane_pick = PanePick::Ready;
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
