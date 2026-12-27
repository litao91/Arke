// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! One direct command for a single destination, a choice of named folders in a grid.

use std::path::PathBuf;

use rust_i18n::t;

use super::archive::is_archive;
use super::build::menu_name;
use super::{KEYED, MenuCommand, MenuEntry, glyph_for, item};
use crate::explorer::{Explorer, PaneTargets};

impl Explorer {
    pub(super) fn add_pane_transfers(
        &self,
        entries: &mut Vec<MenuEntry>,
        targets: &[(PathBuf, bool)],
    ) {
        use MenuCommand as C;
        let panes = &self.pane.targets;
        if panes.others().next().is_none() {
            return;
        }
        entries.push(MenuEntry::Separator);
        entries.extend(pane_entry(
            panes,
            &t!("menu.copy_to_other_pane"),
            C::CopyToPane,
        ));
        entries.extend(pane_entry(
            panes,
            &t!("menu.move_to_other_pane"),
            C::MoveToPane,
        ));
        if targets.iter().all(|(path, dir)| !dir && is_archive(path)) {
            entries.extend(pane_entry(
                panes,
                &t!("menu.extract_to_other_pane"),
                C::ExtractToPane,
            ));
        }
        if !self.search.mode {
            entries.extend(pane_entry(
                panes,
                &t!("menu.compress_to_other_pane"),
                C::CompressToPane,
            ));
        }
    }
}

fn pane_entry(
    panes: &PaneTargets,
    heading: &str,
    command: fn(Option<usize>) -> MenuCommand,
) -> Option<MenuEntry> {
    use MenuCommand as C;
    let action = command(None);
    let archive = matches!(action, C::CompressToPane(_) | C::ExtractToPane(_));
    let mut destinations = panes
        .others()
        .filter(|(_, path)| !archive || !arke_core::site::off_disk(path))
        .map(|(index, path)| {
            let folder = menu_name(&arke_core::path::shown_name(path));
            let label = format!("{} · {folder}", panes.position(index));
            let opposite = index == panes.peer_index();
            let key = if opposite && !archive { KEYED } else { None };
            (label, key, command((!opposite).then_some(index)))
        })
        .peekable();
    let first = destinations.next()?;
    if destinations.peek().is_none() {
        let (name, key, cmd) = first;
        let label = match action {
            C::CopyToPane(_) => t!("sel.copy_to", name = name).into_owned(),
            C::MoveToPane(_) => t!("sel.move_to", name = name).into_owned(),
            _ => format!("{heading} · {name}"),
        };
        return Some(item(label, key, cmd));
    }
    let children = std::iter::once(first)
        .chain(destinations)
        .map(|(label, key, cmd)| item(label, key, cmd))
        .collect();
    Some(MenuEntry::Submenu {
        label: heading.to_owned().into(),
        access: None,
        enabled: true,
        icon: None,
        glyph: glyph_for(action),
        children,
        shell: false,
        lazy: None,
        key: Some("panes"),
        pin: None,
    })
}
