// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! A compact set of the window's own commands. It can live on any edge of the pane area.
//! Reserve exactly one strip so the splitters, shared preview and drop targets agree.

use gpui::{
    AnyElement, App, Context, MouseDownEvent, MouseMoveEvent, Pixels, Window, div, prelude::*, px,
};

use super::{TooltipBelowExt as _, Workspace};
use crate::assets::Icon;
use crate::commands;
use crate::components::{Button, ButtonVariant, IconButton, IconButtonSize};
use crate::settings::{QuickDock, QuickTools, SettingsStore};
use crate::splitter::{DragEnd, Splitter};
use crate::theme;

#[derive(Default)]
pub(super) struct PaneTools {
    dock: Option<QuickDock>,
    width: u16,
    drag: Option<(Pixels, u16)>,
    pub(super) drives: bool,
    /// The first pane of the split in explicit selection mode. Never saved to disk.
    pub(super) selecting: Option<gpui::EntityId>,
    /// Selected rows and contributing panes, including zero in explicit selection mode.
    pub(super) selection: Option<(usize, usize)>,
    topmost: bool,
    zoom_carry: f32,
}

fn thickness() -> Pixels {
    theme::scaled_px(38.)
}

impl PaneTools {
    pub(super) fn selection_height(&self) -> Pixels {
        if self.selecting.is_some() {
            theme::h_ctl_sm() + theme::s_6() * 2.
        } else {
            px(0.)
        }
    }

    pub(super) fn width(&self) -> Pixels {
        match self.dock {
            Some(QuickDock::Left | QuickDock::Right) => theme::scaled_px(f32::from(self.width)),
            _ => px(0.),
        }
    }

    pub(super) fn height(&self) -> Pixels {
        match self.dock {
            Some(QuickDock::Top | QuickDock::Bottom) => thickness(),
            _ => px(0.),
        }
    }

    pub(super) fn left(&self) -> Pixels {
        if self.dock == Some(QuickDock::Left) {
            self.width()
        } else {
            px(0.)
        }
    }

    pub(super) fn top(&self) -> Pixels {
        if self.dock == Some(QuickDock::Top) {
            self.height()
        } else {
            px(0.)
        }
    }
}

fn tool_button(
    id: &'static str,
    icon: Icon,
    selected: bool,
    label: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let command = commands::find(id)?;
    let hint = commands::with_key(label.unwrap_or_else(|| command.label(cx)), id, cx);
    Some(
        IconButton::new(id, icon, hint.clone())
            .size(IconButtonSize::Medium)
            .selected(selected)
            .danger(id == "delete")
            .on_click(move |_, window, cx| window.dispatch_action(command.action(), cx))
            .into_div()
            .flex_none()
            .tooltip_below(hint)
            .into_any_element(),
    )
}

/// Use the same labels and key bindings as the palette. Long translated
/// labels truncate inside the bar, with the full command in its tooltip.
fn wide_button(
    id: &'static str,
    icon: Icon,
    selected: bool,
    label: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let command = commands::find(id)?;
    let label = label.unwrap_or_else(|| command.label(cx));
    let hint = commands::with_key(label.clone(), id, cx);
    let style = if id == "delete" {
        ButtonVariant::QuietDanger
    } else if selected {
        ButtonVariant::Soft
    } else {
        ButtonVariant::Quiet
    };
    Some(
        Button::new(id, label)
            .variant(style)
            .icon(icon)
            .on_click(move |_, window, cx| window.dispatch_action(command.action(), cx))
            .into_div()
            .flex_none()
            .w_full()
            .justify_start()
            .tooltip_below(hint)
            .into_any_element(),
    )
}

impl Workspace {
    fn save_quick_width(width: u16, cx: &mut Context<Self>) {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|s| s.quick_tools.width = width, cx);
        });
        cx.notify();
    }

    /// Only the pane-facing edge resizes the toolbar. Its width is in unscaled
    /// pixels and is written once on release, even after a long drag.
    fn quick_resize(&self, left: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // A horizontal pane divider can meet this edge at any height. Keep the
        // entire hit area inside the toolbar so a press only reaches one divider.
        let offset = self.pane_tools.width() - theme::s_8();
        let hit = div()
            .absolute()
            .when(left, |d| d.left(offset))
            .when(!left, |d| d.right(offset))
            .top_0()
            .bottom(theme::paper_gap())
            .w(theme::s_8())
            .flex()
            .items_center()
            .justify_center();
        let handle = div()
            .rounded(theme::R_FULL)
            .w(theme::scaled_px(2.))
            .h(theme::s_32())
            .bg(theme::line());
        Splitter::new("quick-resize", gpui::CursorStyle::ResizeColumn)
            .round(true)
            .dragging(self.pane_tools.drag.is_some())
            .on_start(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                let tools = &mut this.pane_tools;
                tools.drag = Some((event.position.x, tools.width));
                cx.notify();
            }))
            .on_double_click(cx.listener(|_, _: &MouseDownEvent, _, cx| {
                Self::save_quick_width(QuickTools::default().width, cx);
            }))
            .on_drag(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let tools = &mut this.pane_tools;
                if let Some((x, original)) = tools.drag {
                    let delta = (event.position.x - x) / theme::scaled_px(1.);
                    let next = f32::from(original) + if left { delta } else { -delta };
                    tools.width = next.round().clamp(46., 220.) as u16;
                    cx.notify();
                }
            }))
            .on_end(cx.listener(|this, _: &DragEnd, _, cx| {
                if this.pane_tools.drag.take().is_some() {
                    Self::save_quick_width(this.pane_tools.width, cx);
                }
            }))
            .render(hit, handle)
            .debug_selector(|| "quick-resize".into())
    }

    pub(super) fn place_quick_tools(&mut self, window: &Window, cx: &mut Context<Self>) {
        let settings = SettingsStore::global(cx).read(cx).settings.quick_tools;
        let layout = self.tabs[self.active].pair.grid.is_some();
        let enabled = (!self.page_shown() || self.home_open()) && !crate::layout::marks::on();
        let dock = (enabled && settings.show.unwrap_or(layout)).then_some(settings.dock);
        if self.pane_tools.dock != dock {
            self.pane_tools.drag = None;
        }
        self.pane_tools.dock = dock;
        if self.pane_tools.drag.is_none() {
            self.pane_tools.width = settings.width.clamp(46, 220);
        }
        let min = if self.shown().layout.rows() {
            460.
        } else {
            270.
        };
        self.pane_tools.drives = enabled
            && settings.drives.unwrap_or(layout)
            && window.viewport_size().height > theme::scaled_px(min);
    }

    pub(super) fn dock_quick_tools(dock: QuickDock, cx: &mut Context<Self>) {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.quick_tools.dock = dock;
                    s.quick_tools.show = Some(true);
                },
                cx,
            );
        });
        cx.notify();
    }

    pub(super) fn toggle_quick_tools(&self, cx: &mut Context<Self>) {
        let show = self.pane_tools.dock.is_none();
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|s| s.quick_tools.show = Some(show), cx);
        });
        cx.notify();
    }

    /// Catch the modified wheel before the file list interprets Ctrl as an
    /// icon-size change. Use Arke's ordinary wheel and touchpad increments.
    pub(super) fn watch_interface_zoom(cx: &Context<Self>) -> AnyElement {
        let workspace = cx.entity();
        gpui::canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |e: &gpui::ScrollEvent, phase, window, cx| {
                    let mods = e.modifiers;
                    if phase != gpui::DispatchPhase::Capture
                        || !(mods.control && mods.shift)
                        || mods.alt
                        || mods.platform
                        || window.is_touch_scroll()
                    {
                        return;
                    }
                    // On Windows the Shift modifier puts an ordinary wheel
                    // event on the horizontal axis, in characters, not lines.
                    let amount = match e.delta {
                        gpui::ScrollDelta::Lines(d) if d.y == 0. && d.x != 0. => d.x.signum(),
                        delta => crate::explorer::wheel_notches(
                            delta,
                            crate::explorer::lines_per_notch(),
                        ),
                    };
                    if amount != 0. {
                        workspace.update(cx, |this, cx| {
                            let count = crate::explorer::take_steps(
                                &mut this.pane_tools.zoom_carry,
                                amount,
                            );
                            if count != 0 {
                                Self::zoom_interface(count * 5, cx);
                            }
                        });
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// Change the same setting as Appearance. Global zoom first restores all slots to a common scale.
    pub(super) fn zoom_interface(delta: i32, cx: &mut Context<Self>) {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.quick_tools.zooms = [100; 4];
                    if delta == 0 {
                        s.ui_scale = 100;
                    } else {
                        s.ui_scale = s.ui_scale.saturating_add_signed(delta).clamp(80, 150);
                    }
                },
                cx,
            );
        });
        cx.notify();
    }

    pub(super) fn toggle_drives(&self, cx: &mut Context<Self>) {
        let show = !self.pane_tools.drives;
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|s| s.quick_tools.drives = Some(show), cx);
        });
        cx.notify();
    }

    #[cfg_attr(
        not(windows),
        expect(
            clippy::unused_self,
            reason = "Only Windows supports pinning the window"
        )
    )]
    pub(super) fn toggle_topmost(&mut self, window: &Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if let Some(owner) = crate::shell::window_ref(window) {
            let keep = !self.pane_tools.topmost;
            if crate::platform::sys::set_topmost(owner, keep) {
                self.pane_tools.topmost = keep;
                cx.notify();
            }
        }
        #[cfg(not(windows))]
        let _ = (window, cx);
    }

    /// Preserve room for the search box and native window buttons when space is tight.
    pub(super) fn title_tools(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let width = self.panes_width_hint();
        let mut buttons = Vec::new();
        if width >= theme::scaled_px(620.) {
            buttons.extend(tool_button("file_tools", Icon::Bolt, false, None, cx));
            buttons.extend(tool_button(
                "toggle_quick_bar",
                Icon::Menu,
                self.pane_tools.dock.is_some(),
                None,
                cx,
            ));
        }
        if width >= theme::scaled_px(810.) {
            buttons.extend(tool_button("refresh_panes", Icon::Refresh, false, None, cx));
            buttons.extend(tool_button(
                "open_workspaces",
                Icon::Workspaces,
                false,
                None,
                cx,
            ));
            let hint = rust_i18n::t!("settings.appearance").into_owned();
            buttons.push(
                IconButton::new("pane-appearance", Icon::Theme, hint.clone())
                    .size(IconButtonSize::Medium)
                    .on_click(cx.listener(|this, _, window, cx| this.open_appearance(window, cx)))
                    .into_div()
                    .flex_none()
                    .tooltip_below(hint)
                    .into_any_element(),
            );
            if cfg!(windows) {
                buttons.extend(tool_button(
                    "topmost",
                    Icon::Pin,
                    self.pane_tools.topmost,
                    None,
                    cx,
                ));
            }
        }
        buttons
    }

    pub(super) fn with_quick_tools(&self, area: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(dock) = self.pane_tools.dock else {
            return area;
        };
        let side = matches!(dock, QuickDock::Left | QuickDock::Right);
        let first = matches!(dock, QuickDock::Left | QuickDock::Top);
        let next = match dock {
            QuickDock::Left => "quick_bar_top",
            QuickDock::Top => "quick_bar_right",
            QuickDock::Right => "quick_bar_bottom",
            QuickDock::Bottom => "quick_bar_left",
        };
        let mut bar = div()
            .id("quick-tools")
            .debug_selector(|| "quick-tools".into())
            .flex()
            .flex_none()
            .items_center()
            .when_some(theme::toolbar_fill(), |d, color| {
                d.bg(color).rounded(theme::r_paper())
            })
            .gap(theme::s_4())
            .p(theme::s_4())
            .when(side, |b| {
                b.flex_col()
                    .w(self.pane_tools.width())
                    .h_full()
                    .overflow_y_scroll()
            })
            .when(!side, |b| b.h(thickness()).w_full().overflow_x_scroll());
        let split = self.shown().is_split();
        let targets = &self.active_view().read(cx).pane.targets;
        for (key, icon) in [
            ("quick_look", Icon::Preview),
            ("rename", Icon::Rename),
            ("rename_rules", Icon::FileExt),
            ("new_folder", Icon::FolderPlus),
            ("copy_as_path", Icon::CopyPath),
            ("compare_folders", Icon::Compare),
            ("sync_files", Icon::Link),
            ("same_folder_in_other_pane", Icon::Copy),
            ("swap_panes", Icon::Restore),
            ("undo", Icon::Undo),
            ("open_terminal", Icon::Terminal),
            ("file_tools", Icon::Bolt),
            ("audit_inventory", Icon::ViewList),
            ("refresh_panes", Icon::Refresh),
            ("drive_bar", Icon::Drive),
            ("properties", Icon::Info),
            ("delete", Icon::Trash),
            (next, Icon::Grip),
        ] {
            if !split && matches!(key, "compare_folders" | "sync_files" | "swap_panes") {
                continue;
            }
            let selected = match key {
                "drive_bar" => self.pane_tools.drives,
                "compare_folders" => self.pair().is_some_and(|pair| pair.compare.is_some()),
                _ => false,
            };
            let label = targets.command_label(key);
            bar = bar.children(if side && self.pane_tools.width >= 104 {
                wide_button(key, icon, selected, label, cx)
            } else {
                tool_button(key, icon, selected, label, cx)
            });
        }
        let bar = bar.into_any_element();
        let children = if first { [bar, area] } else { [area, bar] };
        div()
            .flex()
            .when(!side, gpui::Styled::flex_col)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .relative()
            .children(children)
            .when(side, |d| d.child(self.quick_resize(first, cx)))
            .into_any_element()
    }
}
