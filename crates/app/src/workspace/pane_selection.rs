// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Explicit checkbox selection across lists. A click on the title button
//! opts in for this split only. Normal Ctrl+click selection also works without it.

use gpui::{AnyElement, Context, Window, div, prelude::*};
use rust_i18n::t;

use super::{TooltipBelowExt as _, Workspace};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::components::{Button, ButtonVariant, IconButton, IconButtonSize};
use crate::explorer::PaneCopy;
use crate::settings::PaneLayout;
use crate::theme;

impl Workspace {
    pub(super) fn toggle_pane_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_tools.selecting.is_some() {
            self.exit_pane_selection(window, cx);
            return;
        }
        // Invoked from the palette in a single folder, open the second list too.
        if !self.shown().is_split() && !self.too_narrow() {
            self.set_pane_layout(PaneLayout::Columns, window, cx);
        }
        let drawn = self.drawn();
        if drawn.is_split()
            && let Some(first) = drawn.get(0)
        {
            self.active_view()
                .update(cx, |e, cx| e.close_quick_look(cx));
            self.pane_tools.selecting = Some(self.view_at(first).entity_id());
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    pub(super) fn exit_pane_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_tools.selecting.take().is_some() {
            self.clear_pane_picks(cx);
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    pub(super) fn pane_selection_toggle(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.drawn().is_split() {
            return None;
        }
        let active = self.pane_tools.selecting.is_some();
        let label = t!("cmd.select_across_panes").into_owned();
        let tip = crate::commands::with_key(label.clone(), "select_across_panes", cx);
        let crowded = Self::tabs_in_title(cx) || !self.pane_tools.drives;
        let show_text = (active || self.pane_tools.selection.is_none())
            && self.panes_width_hint() >= theme::scaled_px(if crowded { 1080. } else { 860. });
        let toggle = cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
            this.toggle_pane_selection(window, cx);
        });
        let id = "pane-select-across";
        let button = if show_text {
            Button::new(id, label)
                .icon(Icon::SelectAcrossPanes)
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Soft
                })
                .on_click(toggle)
                .into_div()
                .aria_toggled(crate::a11y::toggled(active))
        } else {
            IconButton::new(id, Icon::SelectAcrossPanes, label)
                .size(IconButtonSize::Medium)
                .selected(active)
                .on_click(toggle)
                .into_div()
        };
        Some(
            button
                .ml(theme::s_6())
                .mr(theme::s_4())
                .flex_none()
                .tooltip_below(tip)
                .into_any_element(),
        )
    }

    /// Keep the row and its buttons stationary even as rows are checked or cleared.
    /// This also keeps enough space for all the actions with tabs in the title bar.
    pub(super) fn pane_selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.pane_tools.selecting?;
        let (count, panes) = self.pane_tools.selection?;
        let summary = if panes > 1 {
            t!(
                "pane.selection",
                count = arke_core::format::format_count(count),
                panes = panes
            )
            .into_owned()
        } else {
            tn!("preview.selected", count).into_owned()
        };
        let compact = self.panes_width_hint() < theme::scaled_px(700.);
        let mut bar = div()
            .id("pane-check-bar")
            .debug_selector(|| "pane-check-bar".to_owned())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_8())
            .px(theme::s_8())
            .mr(theme::paper_gap())
            .h(self.pane_tools.selection_height())
            .rounded(theme::r_8())
            .bg(theme::signal_wash())
            .child(
                div()
                    .id("pane-selection-count")
                    .debug_selector(|| "pane-selection".to_owned())
                    .a11y_live(gpui::Role::Status, summary.clone())
                    .min_w_0()
                    .w(theme::scaled_px(170.))
                    .text_size(theme::fs_12())
                    .text_color(theme::text())
                    .font_weight(theme::FW_STRONG)
                    .truncate()
                    .tooltip_below(summary.clone())
                    .child(summary),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_subtle())
                    .when(!compact, |d| d.child(t!("pane.pick_hint").into_owned())),
            );
        for (id, icon, label, command, action) in [
            (
                "pane-copy-files",
                Icon::Copy,
                t!("pane.copy_files"),
                "copy",
                PaneCopy::Files,
            ),
            (
                "pane-copy-paths",
                Icon::CopyPath,
                t!("pane.copy_paths"),
                "copy_as_path",
                PaneCopy::Paths,
            ),
        ] {
            let hint = crate::commands::with_key(&label, command, cx);
            let copy = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.copy_panes(this.active_view(), &action, cx);
            });
            let button = if compact {
                IconButton::new(id, icon, hint.clone())
                    .disabled(count == 0)
                    .on_click(copy)
                    .into_div()
            } else {
                Button::new(id, label.into_owned())
                    .icon(icon)
                    .disabled(count == 0)
                    .on_click(copy)
                    .into_div()
            };
            bar = bar.child(button.flex_none().tooltip_below(hint));
        }
        let clear = t!("tools.clear_selection").into_owned();
        let exit = format!("{} (Esc)", t!("pane.exit_selection"));
        Some(
            bar.child(
                Button::new("pane-clear-selection", clear)
                    .variant(ButtonVariant::Quiet)
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.clear_pane_picks(cx);
                        this.focus_active(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                IconButton::new("pane-exit-selection", Icon::Close, exit.clone())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.exit_pane_selection(window, cx)),
                    )
                    .into_div()
                    .tooltip_below(exit),
            )
            .into_any_element(),
        )
    }
}
