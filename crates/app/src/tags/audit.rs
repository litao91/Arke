// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Audit labels are ordinary persistent tags with an optional role. The first use of a
//! status creates it, so an empty library stays empty until a status is actually applied.

use std::path::PathBuf;

use arke_core::tags::{AuditStatus, NAME_MAX, Tag, TagColor, TagId, named};
use gpui::{App, Context};
use rust_i18n::t;

use super::{TagStore, TagUndo, can_tag, tags};
use crate::explorer::ops::UndoHistory;

pub(crate) const STATUSES: [AuditStatus; 6] = [
    AuditStatus::Review,
    AuditStatus::Missing,
    AuditStatus::Important,
    AuditStatus::Final,
    AuditStatus::Reference,
    AuditStatus::Archived,
];

pub(crate) fn preset(status: AuditStatus) -> (String, TagColor) {
    let (label, color) = match status {
        AuditStatus::Review => (t!("audit.review"), TagColor::Red),
        AuditStatus::Missing => (t!("audit.missing"), TagColor::Orange),
        AuditStatus::Important => (t!("audit.important"), TagColor::Yellow),
        AuditStatus::Final => (t!("audit.final"), TagColor::Green),
        AuditStatus::Reference => (t!("audit.reference"), TagColor::Blue),
        AuditStatus::Archived => (t!("audit.archived"), TagColor::Purple),
    };
    (label.into_owned(), color)
}

// Personal tags, including ones with the preset's name, must never be silently reassigned.
fn available_name(label: &str, known: &[Tag]) -> String {
    let mut name = label.chars().take(NAME_MAX).collect::<String>();
    let mut n = 1;
    while named(known, &name).is_some() {
        n += 1;
        let suffix = format!(" ({n})");
        name = label
            .chars()
            .take(NAME_MAX.saturating_sub(suffix.len()))
            .collect();
        name.push_str(&suffix);
    }
    name
}

pub(crate) fn apply(status: Option<AuditStatus>, mut paths: Vec<PathBuf>, cx: &mut App) {
    paths.retain(|path| can_tag(path));
    if paths.is_empty() {
        return;
    }
    TagStore::global(cx).update(cx, |store, cx| {
        store.when_loaded(cx, move |store, cx| {
            if let Some(change) = store.set_audit_status(status, &paths, cx) {
                UndoHistory::push_tags(cx, change, true);
            }
        });
    });
}

impl TagStore {
    fn set_audit_status(
        &mut self,
        status: Option<AuditStatus>,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Option<TagUndo> {
        let known = tags(cx);
        let group: Vec<TagId> = known
            .iter()
            .filter(|tag| tag.audit.is_some())
            .map(|tag| tag.id)
            .collect();
        let chosen = match status {
            Some(status) => Some(
                if let Some(tag) = known.iter().find(|t| t.audit == Some(status)) {
                    tag.id
                } else {
                    let (label, color) = preset(status);
                    self.create_tag(
                        available_name(&label, &known),
                        color,
                        Some(status),
                        &known,
                        cx,
                    )?
                },
            ),
            None if group.is_empty() => return None,
            None => None,
        };
        let before = self
            .items
            .set_status(paths.iter().map(PathBuf::as_path), &group, chosen);
        if before.is_empty() {
            return None;
        }
        self.keep(before.paths().map(PathBuf::from), cx);
        self.changed(cx);
        Some(TagUndo::Items(before))
    }
}
