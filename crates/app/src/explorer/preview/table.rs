// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Quick Look can show the start of a CSV or TSV in the same virtualized grid as Excel.
//! Only the toggle reads the decoded preview. No file access or parsing during layout.

use std::path::Path;

use arke_core::office::{Cell, SHEET_COLS, SHEET_ROWS, Sheet, Workbook};
use gpui::{AnyElement, ClickEvent, Context, point, prelude::*, px};
use rust_i18n::t;

use super::office::WorkbookView;
use super::pane::PreviewPane;
use super::{Preview, PreviewBody};
use crate::assets::Icon;
use crate::components::IconButton;
use crate::workspace::TooltipBelowExt as _;

impl PreviewPane {
    pub(super) fn table_button(preview: &Preview, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !Self::is_table_text(preview) {
            return None;
        }
        let (icon, tip) = if matches!(preview.body, PreviewBody::Text { table: Some(_), .. }) {
            (Icon::ViewList, t!("preview.show_raw_text"))
        } else {
            (Icon::PaneGrid, t!("preview.show_table"))
        };
        let tip = tip.into_owned();
        Some(
            IconButton::new("ql-table", icon, tip.clone())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.toggle_table(cx);
                    cx.stop_propagation();
                }))
                .into_div()
                .tooltip_below(tip)
                .into_any_element(),
        )
    }

    fn toggle_table(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.preview.as_mut().filter(|p| Self::is_table_text(p)) else {
            return;
        };
        let PreviewBody::Text { doc, table, .. } = &mut preview.body else {
            return;
        };
        if table.take().is_none() {
            let tab = Path::new(preview.entry.name.as_ref())
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tsv"));
            let (lines, cut) = doc.table_lines();
            let sheet = parse(lines, if tab { '\t' } else { ',' }, cut);
            *table = Some(Box::new(WorkbookView::new(Workbook {
                names: vec![preview.entry.name.to_string()],
                index: 0,
                sheet,
            })));
        }
        self.previewer.look_select.clear();
        self.previewer.look_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }
}

/// Keep strings literal, including leading zeroes and formulas. The spreadsheet renderer
/// expects one line per cell, so a line break inside quotes is shown as a space.
fn parse<'a>(lines: impl Iterator<Item = &'a str>, separator: char, cut: bool) -> Sheet {
    let mut sheet = Sheet {
        truncated: cut,
        ..Sheet::default()
    };
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut width = 0;
    for line in lines {
        if quoted {
            field.push(' ');
        } else if line.is_empty() {
            continue;
        }
        if sheet.rows.len() == SHEET_ROWS as usize {
            sheet.more_rows = true;
            break;
        }
        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '"' && quoted {
                if chars.next_if_eq(&'"').is_some() {
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else if ch == '"' && field.is_empty() {
                quoted = true;
            } else if ch == separator && !quoted {
                push_cell(&mut row, std::mem::take(&mut field), &mut sheet);
            } else {
                field.push(ch);
            }
        }
        if !quoted {
            push_cell(&mut row, std::mem::take(&mut field), &mut sheet);
            width = width.max(row.len());
            sheet.rows.push(std::mem::take(&mut row));
        }
    }
    // Avoid displaying a partial quoted record as if it were complete.
    sheet.truncated |= quoted;
    for row in &mut sheet.rows {
        row.resize_with(width, Cell::default);
    }
    sheet
}

fn push_cell(row: &mut Vec<Cell>, mut text: String, sheet: &mut Sheet) {
    if row.len() < SHEET_COLS as usize {
        // Cap the amount of text that a single cell can ask the renderer to shape.
        if text.len() > 500
            && let Some((end, _)) = text.char_indices().nth(500)
        {
            text.truncate(end);
            sheet.truncated = true;
        }
        row.push(Cell {
            text,
            ..Cell::default()
        });
    } else {
        sheet.more_cols = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_empty_cells_and_leading_zeroes_survive() {
        let csv = "ID,Item,Notes,\n001,\"A, B\",\"two\nlines and \"\"quotes\"\"\",\n002,,=A1";
        let sheet = parse(csv.lines(), ',', false);
        assert_eq!(sheet.rows.len(), 3);
        assert_eq!(sheet.rows[1][0].text, "001");
        assert_eq!(sheet.rows[1][1].text, "A, B");
        assert_eq!(sheet.rows[1][2].text, "two lines and \"quotes\"");
        assert_eq!(sheet.rows[2][1].text, "");
        assert_eq!(sheet.rows[2][2].text, "=A1");
        assert_eq!(sheet.rows[2][3].text, "");
        assert!(!sheet.truncated);
    }

    #[test]
    fn a_table_stays_bounded_and_marks_incomplete_input() {
        let line = "x\t".repeat(SHEET_COLS as usize);
        let sheet = parse(std::iter::repeat(line.as_str()), '\t', false);
        assert_eq!(sheet.rows.len(), SHEET_ROWS as usize);
        assert_eq!(sheet.rows[0].len(), SHEET_COLS as usize);
        assert!(sheet.more_cols && sheet.more_rows);
        let sheet = parse(["a,b", "1,\"cut"].into_iter(), ',', true);
        assert_eq!(sheet.rows.len(), 1);
        assert!(sheet.truncated);
        let long = "表".repeat(501);
        let sheet = parse(std::iter::once(long.as_str()), ',', false);
        assert_eq!(sheet.rows[0][0].text, "表".repeat(500));
        assert!(sheet.truncated);
    }
}
