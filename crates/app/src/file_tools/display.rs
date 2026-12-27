// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The toolbox and its forms. Large previews draw only the rows on screen.

use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, Pixels, Render, Window, div, prelude::*,
    uniform_list,
};
use rust_i18n::t;

use super::{
    CONTEXT, CloseFileTool, FileToolDialog, NextToolPage, Plan, PreviewFileTool, PreviousToolPage,
    Tool,
};
use crate::a11y::A11yExt as _;
use crate::components::{
    Button, ButtonVariant, Checkbox, Dialog, DialogButtons, DialogWidth, error_line,
};
use crate::net_dialog::{field, label};
use crate::theme;
use crate::workspace::TooltipBelowExt as _;

const TOOLS: &[Tool] = &[
    Tool::Sync,
    Tool::Rename,
    Tool::Duplicates,
    Tool::Collect,
    Tool::Organize,
    Tool::Directory,
    Tool::Locks,
    Tool::Word,
    Tool::Excel,
    Tool::Names,
];
const AUDIT: &[Tool] = &[
    Tool::Folders,
    Tool::Inventory,
    Tool::Index,
    Tool::Checksums,
    Tool::Tags,
];

fn path_line(id: &'static str, label: &str, path: &Path) -> impl IntoElement {
    let path = path.to_string_lossy();
    let prefix = if label.is_empty() {
        String::new()
    } else {
        format!("{label}   ·   ")
    };
    let text = format!("{prefix}{path}");
    let shown = crate::explorer::elide_path(&path, 52)
        .map_or_else(|| text.clone(), |short| format!("{prefix}{short}"));
    div()
        .id(id)
        .a11y_text(|| text.clone())
        .w_full()
        .text_size(theme::fs_12())
        .text_color(theme::text_muted())
        .truncate()
        .tooltip_below(text)
        .child(shown)
}

impl FileToolDialog {
    fn menu(window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut menu = div()
            .id("file-tools-menu")
            .flex()
            .flex_col()
            .gap(theme::s_6())
            .max_h(
                (window.viewport_size().height - theme::scaled_px(172.)).max(theme::scaled_px(72.)),
            )
            .overflow_y_scroll();
        for section in [TOOLS, AUDIT] {
            if section == AUDIT {
                menu = menu.child(
                    div()
                        .pt(theme::s_4())
                        .text_color(theme::text_muted())
                        .text_size(theme::fs_12())
                        .child(t!("tools.audit").into_owned()),
                );
            }
            for row in section.chunks(2) {
                let mut band = div().flex().flex_none().gap(theme::s_6());
                for &tool in row {
                    let text = tool.title();
                    let button = Button::new(("choose-file-tool", tool as usize), text.clone())
                        .variant(ButtonVariant::Soft)
                        .key_stop()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.choose(tool, window, cx);
                        }))
                        .into_div()
                        .w_full()
                        .min_w_0()
                        .justify_start()
                        .tooltip_below(text);
                    band = band.child(div().flex_1().min_w_0().child(button));
                }
                if row.len() == 1 {
                    band = band.child(div().flex_1());
                }
                menu = menu.child(band);
            }
        }
        menu.into_any_element()
    }

    fn preset_row<'a>(
        &self,
        field_index: usize,
        id: &'static str,
        choices: impl IntoIterator<Item = (Cow<'a, str>, &'static str)>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let tool = self.tool;
        let input = &self.fields[field_index].input;
        div()
            .flex()
            .flex_wrap()
            .gap(theme::s_4())
            .children(choices.into_iter().enumerate().map(|(i, (label, value))| {
                let active = input.read(cx).text() == value;
                Button::new((id, i), label.into_owned())
                    .key_stop()
                    .disabled(self.busy.is_some())
                    .variant(if active {
                        ButtonVariant::Soft
                    } else {
                        ButtonVariant::Quiet
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if this.tool == tool && this.busy.is_none() {
                            this.fields[field_index].input.update(cx, |field, cx| {
                                field.set_text(value, cx);
                            });
                            this.reset(cx);
                        }
                    }))
                    .into_div()
                    .debug_selector(move || format!("{id}-{i}"))
            }))
    }

    fn form(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut form = div()
            .id("file-tool-form")
            .flex()
            .flex_col()
            .gap(theme::s_8())
            .max_h(
                (window.viewport_size().height - theme::scaled_px(172.)).max(theme::scaled_px(72.)),
            )
            .overflow_y_scroll();
        if self.tool == Tool::Sync {
            if let Some(pair) = &self.pair {
                let from = usize::from(self.flags[0]);
                form = form
                    .child(path_line("tool-source", &t!("tools.source"), &pair[from]))
                    .child(path_line(
                        "tool-destination",
                        &t!("tools.destination"),
                        &pair[1 - from],
                    ));
            }
        } else if self.tool.needs_selection() && !self.selected.is_empty() {
            form = form.child(path_line(
                "tool-selection",
                &self.selected.len().to_string(),
                &self.selected[0].0,
            ));
        } else {
            form = form.child(path_line("tool-path", "", self.source_folder()));
        }
        for row in self
            .fields
            .chunks(if self.fields.len() == 4 { 2 } else { 1 })
        {
            let mut band = div().flex().gap(theme::s_12());
            for f in row {
                band = band.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(theme::s_4())
                        .child(label(f.label.clone()))
                        .child(field(&f.input, window, cx)),
                );
            }
            form = form.child(band);
        }
        if crate::a11y::active() && !self.fields.is_empty() {
            form = form.child(crate::a11y::end_label_scope());
        }
        if self.tool == Tool::Collect {
            let types = [
                (t!("net.key_pick_filter"), ""),
                (t!("tools.sheets"), "xlsx, xls, csv, xlsm"),
                (t!("tools.pdf"), "pdf"),
                (t!("tools.documents"), "docx, doc, pptx, ppt"),
                (t!("tools.images"), "png, jpg, jpeg, gif, bmp, webp"),
            ];
            form = form.child(self.preset_row(1, "collect-type", types, cx));
        } else if self.tool == Tool::Index {
            let prefixes = super::INDEX_PREFIXES.lines().map(|s| (Cow::Borrowed(s), s));
            form = form.child(self.preset_row(0, "index-prefix", prefixes, cx));
        }
        let mut checks = div().flex().flex_wrap().gap(theme::s_12());
        let options = self.tool.options();
        if !options.is_empty() {
            for (ix, text) in options.into_iter().enumerate() {
                let entity = cx.weak_entity();
                checks = checks.child(
                    Checkbox::new(("tool-option", ix), text, self.flags[ix])
                        .key_stop()
                        .on_toggle(move |value, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.flags[ix] = value;
                                this.reset(cx);
                            });
                        }),
                );
            }
            form = form.child(checks);
        }
        if let Some(plan) = &self.plan {
            if let Some(target) = plan.target() {
                form = form.child(path_line("tool-output", "→", target));
            }
            if plan.len() == 0 {
                let empty = if self.tool == Tool::Locks {
                    t!("tools.no_locks")
                } else {
                    t!("tools.empty")
                };
                form = form.child(
                    div()
                        .id("file-tool-empty")
                        .a11y_live(gpui::Role::Status, empty.clone().into_owned())
                        .text_color(theme::text_muted())
                        .child(empty.into_owned()),
                );
            } else {
                form = form.child(self.preview_list(plan, window, cx));
            }
        }
        form.into_any_element()
    }

    fn page_preview(&self, forward: bool, cx: &mut Context<Self>) {
        if self.plan.is_none() || self.busy.is_some() {
            return;
        }
        let scroll = &self.scroll.0.borrow().base_handle;
        let mut offset = scroll.offset();
        let row = theme::scaled_px(32.);
        let step = (scroll.bounds().size.height - row).max(row);
        offset.y = (offset.y + if forward { -step } else { step })
            .clamp(-scroll.max_offset().y.max(Pixels::ZERO), Pixels::ZERO);
        scroll.set_offset(offset);
        cx.notify();
    }

    fn preview_list(&self, plan: &Plan, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let count = plan.len();
        let row = theme::scaled_px(32.);
        let available = (window.viewport_size().height * 0.28).max(row);
        let list = uniform_list(
            ("file-tool-rows", self.tool as usize),
            count,
            cx.processor(|this, range: Range<usize>, _, cx| {
                range
                    .map(|i| this.preview_row(i, cx))
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let caption = if self.tool == Tool::Duplicates {
            format!(
                "{}   ·   {} / {count}",
                t!("tools.keep_one"),
                self.checked.len()
            )
        } else {
            format!("{}   ·   {count}", t!("tools.preview"))
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::s_4())
            .child(
                div()
                    .text_color(theme::text_muted())
                    .text_size(theme::fs_12())
                    .id("file-tool-count")
                    .a11y_live(gpui::Role::Status, caption.clone())
                    .child(caption),
            )
            .when(self.tool == Tool::Duplicates, |view| {
                let label = if self.checked.is_empty() {
                    t!("tools.keep_newest")
                } else {
                    t!("tools.clear_selection")
                };
                view.child(
                    Button::new("file-tool-redundant", label.into_owned())
                        .variant(ButtonVariant::Soft)
                        .key_stop()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            if this.checked.is_empty() {
                                if let Some(plan) = &this.plan {
                                    this.checked = plan.redundant_copies();
                                }
                            } else {
                                this.checked.clear();
                            }
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .id("file-tool-results")
                    .a11y(gpui::Role::List, self.tool.title())
                    .aria_size_of_set(count)
                    .relative()
                    .flex_none()
                    .debug_selector(|| "file-tool-results".into())
                    .h((row * count.min(8) as f32).min(available))
                    .overflow_hidden()
                    .rounded(theme::r_8())
                    .border_1()
                    .border_color(theme::line())
                    .child(list)
                    .child(crate::scrollbar::scrollbar(
                        self.scroll.0.borrow().base_handle.clone(),
                        std::rc::Rc::clone(&self.scrollbar),
                    )),
            )
            .into_any_element()
    }

    fn preview_row(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(plan) = &self.plan else {
            return div().into_any_element();
        };
        let text = plan.line(i, self.source_folder());
        let mut row = div()
            .id(("file-tool-row", i))
            .debug_selector(move || format!("file-tool-row-{i}"))
            .w_full()
            .flex()
            .items_center()
            .min_w_0()
            .h(theme::scaled_px(32.))
            .px(theme::s_8())
            .text_size(theme::fs_12())
            .tooltip_below(text.clone());
        if self.tool == Tool::Duplicates {
            let entity = cx.weak_entity();
            row = row.child(
                Checkbox::new(("tool-pick", i), text, self.checked.contains(&i))
                    .key_stop()
                    .disabled(!plan.can_check(&self.checked, i))
                    .on_toggle(move |wanted, _, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            if !wanted {
                                this.checked.remove(&i);
                            } else if this
                                .plan
                                .as_ref()
                                .is_some_and(|p| p.can_check(&this.checked, i))
                            {
                                this.checked.insert(i);
                            }
                            cx.notify();
                        });
                    }),
            );
        } else {
            if self.tool == Tool::Checksums
                && let Some((name, value)) = text.split_once("   ")
                && matches!(name, "SHA-256" | "MD5")
            {
                let value = value.to_owned();
                row = row.gap(theme::s_6()).child(
                    Button::new(("copy-checksum", i), t!("menu.copy").into_owned())
                        .key_stop()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                        }),
                );
            }
            row = row
                .a11y(gpui::Role::ListItem, text.clone())
                .aria_position_in_set(i)
                .child(div().flex_1().min_w_0().truncate().child(text));
        }
        row.into_any_element()
    }

    fn buttons(&self, cx: &mut Context<Self>) -> DialogButtons {
        let plan = self.plan.as_deref();
        let busy = self.busy.is_some();
        let recycle = self.tool == Tool::Duplicates && plan.is_some();
        let primary = match plan {
            None => t!("tools.preview"),
            Some(Plan::Duplicates { .. }) => t!("confirm.recycle_ok"),
            Some(Plan::Report { .. } | Plan::Sync { .. }) => t!("menu.copy"),
            Some(Plan::Export { .. }) => t!("owncmd.save"),
            Some(_) => t!("tools.apply"),
        };
        let disabled = busy
            || self.unavailable().is_some()
            || plan.is_some_and(|p| p.len() == 0)
            || (recycle && self.checked.is_empty());
        let mut buttons = DialogButtons::new(
            Button::new("file-tool-close", t!("confirm.cancel").into_owned())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
            Button::new("file-tool-primary", primary.into_owned())
                .selector("file-tool-primary")
                .disabled(disabled)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.apply(cx))),
        )
        .danger(recycle)
        .default_cancel(recycle);
        if !busy {
            buttons = buttons.child(
                Button::new("file-tool-back", Tool::All.title())
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.choose(Tool::All, window, cx);
                    })),
            );
            if let Some(plan) = self.plan.as_ref()
                && let Plan::Report { save: Some(_), .. } = plan.as_ref()
                && plan.len() > 0
            {
                let plan = Arc::clone(plan);
                buttons = buttons.between(
                    Button::new("file-tool-save", t!("owncmd.save").into_owned()).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.execute(Arc::clone(&plan), cx);
                        }),
                    ),
                );
            }
        }
        buttons
    }
}

impl Render for FileToolDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = Dialog::new("file-tools", self.tool.title())
            .width(DialogWidth::Form)
            .key_context(CONTEXT)
            .focus_scope(&self.focus)
            .on_action(cx.listener(|this, _: &CloseFileTool, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &PreviewFileTool, _, cx| this.preview(cx)))
            .on_action(cx.listener(|this, _: &NextToolPage, _, cx| this.page_preview(true, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousToolPage, _, cx| this.page_preview(false, cx)),
            )
            .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.close(cx)));
        if self.tool == Tool::All {
            return dialog.child(Self::menu(window, cx)).buttons(
                div().flex().justify_end().child(
                    Button::new("file-tools-close", t!("props.close").into_owned())
                        .key_stop()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
                ),
            );
        }
        let body = if self.busy.is_some() {
            let message = t!("tools.working").into_owned();
            div()
                .id("file-tool-progress")
                .a11y_live(gpui::Role::Status, message.clone())
                .text_color(theme::text_muted())
                .child(message)
                .into_any_element()
        } else {
            self.form(window, cx)
        };
        dialog
            .child(body)
            .children(self.problem.as_ref().map(|text| {
                error_line(text.clone())
                    .id("file-tool-error")
                    .debug_selector(|| "file-tool-error".into())
                    .a11y_live(gpui::Role::Alert, text.clone())
            }))
            .buttons(self.buttons(cx))
    }
}
