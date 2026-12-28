// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Destinations in visual reading order. The row partner keeps the keyboard shortcut.
//! A menu holds the same snapshot as its labels, even if a folder changes underneath it.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use rust_i18n::t;

use crate::settings::PaneLayout;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PaneTargets {
    folders: Option<Rc<[Option<PathBuf>]>>,
    from: usize,
    layout: Option<PaneLayout>,
}

impl PaneTargets {
    /// Keep a hole for a page like Home so the folders around it keep their positions.
    pub(crate) fn for_layout<'a>(
        &self,
        layout: PaneLayout,
        count: usize,
        path: impl Fn(usize) -> Option<&'a Path>,
    ) -> Self {
        if layout == PaneLayout::Single {
            return Self::default();
        }
        // Layout is refreshed every frame. Keep the shared paths until a folder actually
        // changes. No path copies or menu formatting while scrolling the lists.
        if self.layout == Some(layout)
            && self.folders().len() == count
            && self
                .folders()
                .iter()
                .enumerate()
                .all(|(i, old)| old.as_deref() == path(i))
        {
            return self.clone();
        }
        let folders = (0..count).map(|i| path(i).map(Path::to_path_buf)).collect();
        Self {
            folders: Some(folders),
            from: 0,
            layout: Some(layout),
        }
    }

    pub(crate) fn at(&self, from: usize) -> Self {
        Self {
            from,
            ..self.clone()
        }
    }

    fn folders(&self) -> &[Option<PathBuf>] {
        self.folders.as_deref().unwrap_or_default()
    }

    pub(super) fn large_preview(&self) -> bool {
        matches!(
            self.layout,
            Some(PaneLayout::Grid | PaneLayout::FourColumns)
        )
    }

    pub(super) fn others(&self) -> impl Iterator<Item = (usize, &Path)> {
        self.folders()
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.from)
            .filter_map(|(i, path)| Some((i, path.as_deref()?)))
    }

    pub(super) fn folder(&self, index: usize) -> Option<&Path> {
        if index == self.from {
            return None;
        }
        self.folders().get(index)?.as_deref()
    }

    pub(super) const fn peer_index(&self) -> usize {
        self.from ^ 1
    }

    pub(super) fn peer(&self) -> Option<&Path> {
        self.folder(self.peer_index())
    }

    pub(super) fn destination(&self, index: Option<usize>) -> Option<&Path> {
        self.folder(index.unwrap_or_else(|| self.peer_index()))
    }

    pub(super) fn position(&self, index: usize) -> String {
        if self.layout == Some(PaneLayout::FourColumns) {
            return t!("pane.column", index = index + 1).into_owned();
        }
        match (self.folders().len(), index) {
            (2, 0) if self.layout == Some(PaneLayout::Rows) => t!("pane.top"),
            (2, 1) if self.layout == Some(PaneLayout::Rows) => t!("pane.bottom"),
            (2, 0) => t!("pane.left"),
            (2, 1) => t!("pane.right"),
            (3, 2) => t!("pane.bottom"),
            (_, 0) => t!("pane.top_left"),
            (_, 1) => t!("pane.top_right"),
            (_, 2) => t!("pane.bottom_left"),
            _ => t!("pane.bottom_right"),
        }
        .into_owned()
    }

    pub(super) fn peer_name(&self, path: &Path) -> String {
        let name = arke_core::path::shown_name(path);
        format!("{} · {name}", self.position(self.peer_index()))
    }

    /// Open in split pane navigates the partner, whereas clone and focus visit each cell.
    pub(super) fn open_label(&self) -> String {
        let text = t!("menu.open_in_split");
        if self.folders().len() > self.peer_index() {
            format!("{text} · {}", self.position(self.peer_index()))
        } else {
            text.into_owned()
        }
    }

    pub(crate) fn command_label(&self, id: &str) -> Option<String> {
        match id {
            "copy_to_peer" => {
                Some(t!("sel.copy_to", name = self.peer_name(self.peer()?)).into_owned())
            }
            "move_to_peer" => {
                Some(t!("sel.move_to", name = self.peer_name(self.peer()?)).into_owned())
            }
            "same_folder_in_other_pane" | "focus_other_pane" if self.folders().len() > 2 => {
                let next = (self.from + 1) % self.folders().len();
                let label = if id == "focus_other_pane" {
                    t!("cmd.focus_other_pane")
                } else {
                    t!("cmd.same_folder_in_other_pane")
                };
                Some(format!("{label} · {}", self.position(next)))
            }
            _ => None,
        }
    }
}
