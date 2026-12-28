// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The pane bar as the user arranged it (`layout.rs`): the navigation group at its start when it
//! was moved here (#707), the menu each arrangeable button opens with a right click (Shift+F10 or
//! the Menu key from the keyboard), and Shift+Alt with Left or Right moving the button the
//! keyboard is on (R-2), with what screen readers are told ("Cut, 3 of 7").
//!
//! Both panes of a split tab draw the same arrangement. The menus themselves are the window's
//! (`workspace/arrange.rs`): the pane asks for one with [`ExplorerEvent::LayoutMenu`].

use gpui::{
    AnyElement, App, ClickEvent, Context, MouseButton, MouseDownEvent, Pixels, Point, Window, div,
    prelude::*,
};
use rust_i18n::t;

use super::view::buttons::{ghost_button, ghost_button_signal};
use super::{Explorer, ExplorerEvent, GoBack, GoForward, Refresh};
use crate::assets::Icon;
use crate::key_reorder::KeyMove;
use crate::layout::marks::{self, Mark};
use crate::layout::{EditLayout, Item, Region};
use crate::settings::SettingsStore;
use crate::theme;

/// The pen that opens the layout editor ([`EditLayout`]), last in the navigation group wherever
/// it is.
pub(crate) fn edit_layout_button() -> impl IntoElement {
    ghost_button(
        "edit-layout",
        Icon::Rename,
        true,
        t!("layout.edit"),
        |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            window.dispatch_action(Box::new(EditLayout), cx);
        },
    )
}

impl Explorer {
    /// Whether this pane notes where it draws what the layout editor arranges: the active side
    /// of a split tab only, which the editor's handles go over.
    pub(super) const fn marks_here(&self) -> bool {
        !self.pane.split || self.pane.active
    }

    /// `el`, noting where it is drawn as `mark` for the layout editor, from this pane only when
    /// it is the one the editor arranges ([`Self::marks_here`]).
    fn mark_here<E: ParentElement + Styled>(&self, el: E, mark: Mark) -> E {
        if self.marks_here() {
            marks::mark(el, mark)
        } else {
            el
        }
    }

    /// The pane's first row (`top_bar.rs`), after the navigation group while it was moved here
    /// (#707). The group's buttons are the row's first stops for the keyboard (`toolbar.rs`).
    pub(super) fn render_pane_bar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bar = if self.display.bar.nav_in_pane(marks::on()) {
            let held = self.toolbar.focus.is_focused(window);
            self.toolbar
                .begin_lead(held, held && window.last_input_was_keyboard());
            let nav = self.render_pane_nav(cx);
            let row = self.render_pane_row(window, cx);
            div()
                .flex()
                .flex_none()
                .items_center()
                .pl(theme::s_8())
                .children(nav)
                // The row as it is drawn alone, stretched over the rest.
                .child(div().flex_1().min_w_0().flex().flex_col().child(row))
                .into_any_element()
        } else {
            self.render_pane_row(window, cx)
        };
        let bar = if self.pane.drives && !marks::on() {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .child(bar)
                .child(self.shortcuts_and_filter(window, cx))
                .into_any_element()
        } else {
            bar
        };
        let bar = if let Some(color) = theme::toolbar_fill() {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .bg(color)
                .rounded(theme::r_paper())
                .child(bar)
                .into_any_element()
        } else {
            bar
        };
        // Where the pages put their search box (`top_bar.rs`), from the bar's own edge.
        let measured = self.measure_pane_bar(cx);
        let wrap = || div().relative().flex().flex_col().flex_none();
        // The layout editor's place for the navigation group, and where it draws its own bar
        // (the other side of a split tab too, `layout/marks.rs`).
        if marks::on() {
            let mark = if self.marks_here() {
                Mark::PaneBar
            } else {
                Mark::OtherPaneBar
            };
            // As tall as the editor's bar over it, which wraps in a narrow pane, with the margin
            // it keeps above and below (`edit_layout.rs`, `bar_area`).
            let room = marks::bar_room() + theme::s_8();
            marks::mark(wrap().min_h(room).children(measured).child(bar), mark).into_any_element()
        } else if let Some(measured) = measured {
            wrap().child(measured).child(bar).into_any_element()
        } else {
            bar
        }
    }

    /// In a split with local navigation the folder and its query stay visible together.
    pub(super) const fn pane_filter(&self) -> bool {
        self.pane.drives && self.pane.split
    }

    fn shortcuts_and_filter(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut strip = div().flex().flex_none().min_w_0().items_center();
        if !self.pane_filter() {
            return strip
                .child(self.drive_row(Pixels::ZERO, window, cx))
                .into_any_element();
        }
        let state = self.search_box_state(window, cx);
        let fraction = if self.search_held() || state == super::layout::SearchBox::Typing {
            0.47
        } else {
            0.32
        };
        // Even a narrow fourth column needs a clickable places menu beside the filter.
        let menu =
            super::layout::paper_margin() + theme::h_ctl() + theme::s_8() * 3. + theme::s_4();
        let width = (self.measured.paper_width * fraction)
            .clamp(theme::scaled_px(132.), theme::scaled_px(330.))
            .min((self.measured.paper_width - menu).max(theme::scaled_px(70.)));
        self.sync_search_placeholder(width, window, cx);
        let slot = self.pane.slot;
        strip = strip.child(self.drive_row(width + theme::s_8(), window, cx));
        strip
            .child(
                div()
                    .debug_selector(move || format!("pane-filter-{slot}"))
                    .flex_none()
                    .pr(theme::s_8())
                    .child(self.render_filter_box(state, width, false, window, cx)),
            )
            .into_any_element()
    }

    /// Use the same places and favorites as Home, including redirected folders. No drive
    /// probing during layout or when the overflow menu opens.
    pub(super) fn pane_places(&self, cx: &mut App) -> Vec<(String, std::path::PathBuf)> {
        use crate::shell::PlaceKind;
        let store = SettingsStore::global(cx);
        let settings = &store.read(cx).settings;
        let drives = self
            .places
            .iter()
            .filter(|p| matches!(p.kind, PlaceKind::Drive { .. }))
            .map(|place| (place.path.clone(), true));
        let favorites = settings
            .home_favorites(&self.places)
            .into_iter()
            .map(|path| (path, false));
        drives
            .chain(favorites)
            .filter(|(path, _)| !settings.hidden_places.contains(path))
            .map(|(path, drive)| {
                let label = if drive && path.as_os_str().as_encoded_bytes().get(1) == Some(&b':') {
                    path.to_string_lossy().chars().take(2).collect()
                } else {
                    crate::place_names::shown_name(&self.display.place_names, &path)
                        .or_else(|| {
                            self.places
                                .iter()
                                .find(|p| p.path == path)
                                .map(|p| p.label.clone())
                        })
                        .unwrap_or_else(|| crate::place_names::folder_name(&path))
                };
                (label, path)
            })
            .collect()
    }

    /// Navigation acts on this explorer, even when a different pane was active at mouse down.
    fn with_drive_navigation(
        &self,
        row: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let (back, next, refresh) = self.nav_state();
        row.child(ghost_button(
            "drive-back",
            Icon::ArrowLeft,
            back,
            t!("nav.back"),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.go_back(&GoBack, window, cx);
            }),
        ))
        .child(ghost_button(
            "drive-forward",
            Icon::ArrowRight,
            next,
            t!("nav.forward"),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.go_forward(&GoForward, window, cx);
            }),
        ))
        .child(ghost_button(
            "drive-refresh",
            Icon::Refresh,
            refresh,
            t!("cmd.refresh"),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.refresh(&Refresh, window, cx);
            }),
        ))
    }

    /// Only draw whole buttons. The last button opens every place, even at minimum pane width.
    fn drive_row(&self, filter: Pixels, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::components::{Button, ButtonVariant};
        use crate::workspace::TooltipBelowExt as _;

        let gap = theme::s_4();
        let padding = theme::s_8();
        let more = theme::h_ctl();
        let mut room =
            self.measured.paper_width - super::layout::paper_margin() - filter - padding * 2. - gap;
        let mut row = div()
            .id("pane-drives")
            .debug_selector(|| "pane-drives".into())
            .h(more + gap)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .px(padding)
            .gap(gap)
            .overflow_hidden();
        let navigation = (more + gap) * 3.;
        if !self.display.bar.nav_in_pane(false) && room >= navigation + more {
            room -= navigation;
            row = self.with_drive_navigation(row, cx);
        }
        let button_width = |label: &str| {
            let text =
                super::top_bar::text_width(label, theme::fs_12(), gpui::FontWeight::NORMAL, window);
            (text.ceil() + padding * 2. + theme::scaled_px(2.)).min(theme::scaled_px(148.))
        };
        let percent = format!("{}%", self.pane.zoom);
        let zoom = button_width(&percent);
        if room >= zoom + gap + more {
            room -= zoom + gap;
            row = row.child(
                Button::new("pane-zoom", percent)
                    .variant(ButtonVariant::Soft)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        window.focus(&this.list_focus, cx);
                        this.change_pane_zoom(None, cx);
                    }))
                    .into_div()
                    .debug_selector(|| "pane-zoom".into())
                    .w(zoom)
                    .px(padding)
                    .tooltip_below(crate::commands::with_key(
                        t!("cmd.zoom_pane_reset").into_owned(),
                        "zoom_pane_reset",
                        cx,
                    )),
            );
        }
        let mut places = self.pane_places(cx).into_iter().enumerate().peekable();
        while let Some((ix, (label, path))) = places.next() {
            let width = button_width(&label);
            let reserve = if places.peek().is_some() {
                gap + more
            } else {
                Pixels::ZERO
            };
            if width + reserve > room {
                let slot = self.pane.slot;
                row = row.child(
                    div()
                        .debug_selector(move || format!("pane-places-{slot}"))
                        .flex_none()
                        .child(ghost_button(
                            "pane-places",
                            Icon::More,
                            true,
                            t!("a11y.roots"),
                            cx.listener(Self::show_pane_places),
                        )),
                );
                break;
            }
            room -= width + gap;
            let tip = path.display().to_string();
            let variant = if self.current_path() == Some(path.as_path()) {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Soft
            };
            row = row.child(
                Button::new(("pane-place", ix), label)
                    .variant(variant)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        window.focus(&this.list_focus, cx);
                        this.navigate(path.clone(), arke_core::NavKind::New, cx);
                    }))
                    .into_div()
                    .w(width)
                    .px(padding)
                    .tooltip_below(tip),
            );
        }
        row.into_any_element()
    }

    /// The navigation group's buttons put at the start of the pane bar, before Up (#707), in
    /// their order: Back and Forward for this pane's own history, Refresh and the pen, each
    /// unless hidden (while the layout editor is open the hidden ones too, faded). Their right
    /// click is the history (Back, Forward) or the group's menu, as in the sidebar.
    pub(super) fn render_pane_nav(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editing = marks::on();
        let drawn = self.display.bar.nav_drawn(editing);
        if drawn.is_empty() {
            return None;
        }
        let (can_back, can_forward, can_refresh) = self.nav_state();
        let history = |back: bool| {
            cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(ExplorerEvent::HistoryMenu {
                    back,
                    position: e.position,
                });
            })
        };
        let buttons: Vec<AnyElement> = drawn
            .into_iter()
            .map(|item| {
                let el = match item {
                    Item::Back => self
                        .mark_here(div(), Mark::Item(Item::Back))
                        .on_mouse_down(MouseButton::Right, history(true))
                        .child(ghost_button(
                            "back",
                            Icon::ArrowLeft,
                            can_back,
                            crate::commands::with_key(t!("nav.back"), "go_back", cx),
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.go_back(&GoBack, window, cx);
                            }),
                        ))
                        .into_any_element(),
                    Item::Forward => self
                        .mark_here(div(), Mark::Item(Item::Forward))
                        .on_mouse_down(MouseButton::Right, history(false))
                        .child(ghost_button(
                            "forward",
                            Icon::ArrowRight,
                            can_forward,
                            crate::commands::with_key(t!("nav.forward"), "go_forward", cx),
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.go_forward(&GoForward, window, cx);
                            }),
                        ))
                        .into_any_element(),
                    Item::Refresh => self.bar_item(
                        Item::Refresh,
                        ghost_button_signal(
                            "refresh",
                            Icon::Refresh,
                            self.refresh_tinted(),
                            can_refresh,
                            crate::commands::with_key(t!("nav.refresh"), "refresh", cx),
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.refresh(&Refresh, window, cx);
                            }),
                        ),
                        cx,
                    ),
                    _ => self.bar_item(Item::EditLayout, edit_layout_button(), cx),
                };
                if self.display.bar.shows(item) {
                    el
                } else {
                    div().opacity(0.35).child(el).into_any_element()
                }
            })
            .collect();
        Some(
            div()
                .debug_selector(|| "pane-nav".to_owned())
                .flex()
                .flex_none()
                .items_center()
                .gap(theme::s_2())
                .children(buttons)
                .into_any_element(),
        )
    }

    /// `el`, the pane bar's button for `item`, with the right click that opens its menu.
    pub(super) fn bar_item(
        &self,
        item: Item,
        el: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Where the layout editor finds it (`layout/marks.rs`).
        self.mark_here(div(), Mark::Item(item))
            .flex()
            .flex_none()
            .items_center()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_bar_menu(Some(item), e.position, false, cx);
                }),
            )
            .child(el)
            .into_any_element()
    }

    /// A right click on the pane bar where no button of its own takes it (the room between its
    /// buttons, View options, "⋯"): the bar's menu, without the rows for one button.
    pub(super) fn bar_space(el: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        el.on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.open_bar_menu(None, e.position, false, cx);
            }),
        )
    }

    /// The buttons of `region` drawn in this pane now, in their order, whether or not they fit
    /// (what folds into "⋯" keeps its place): where Shift+Alt and "Move left" or "Move right"
    /// move a button among them.
    pub(super) fn bar_shown(&self, region: Region) -> Vec<Item> {
        let bar = &self.display.bar;
        match region {
            Region::PaneActions => {
                let present = self.actions_present();
                bar.actions
                    .iter()
                    .copied()
                    .filter(|item| present.contains(item) && bar.shows(*item))
                    .collect()
            }
            Region::PaneTools => bar
                .tools
                .iter()
                .copied()
                .filter(|item| {
                    let present = match item {
                        Item::Sort => !self.search.mode,
                        Item::Sync => self.pane.pair_toggles && self.pane.syncable,
                        Item::Compare => self.pane.pair_toggles,
                        _ => true,
                    };
                    // Hidden, the view switcher still has View options in its place.
                    present && (bar.shows(*item) || *item == Item::View)
                })
                .collect(),
            // The navigation group's buttons put here, which move among themselves.
            Region::Nav => bar.nav.iter().copied().filter(|i| bar.shows(*i)).collect(),
            Region::Sidebar => Vec::new(),
        }
    }

    /// Asks the window for the pane bar's menu at `position`, for `item` (or the bar itself).
    pub(super) fn open_bar_menu(
        &mut self,
        item: Option<Item>,
        position: Point<Pixels>,
        by_key: bool,
        cx: &mut Context<Self>,
    ) {
        let shown = item.map_or_else(Vec::new, |item| self.bar_shown(item.region()));
        cx.emit(ExplorerEvent::LayoutMenu {
            item,
            shown,
            position,
            by_key,
        });
    }

    /// Shift+Alt with Left, Right, Home or End on the pane bar's button `id`: it moves among the
    /// buttons of its segment drawn now, the keyboard stays on it, and screen readers are told
    /// where it went. `false` for a button that doesn't move (Up, the navigation group, "⋯").
    pub(super) fn move_bar_button(
        &mut self,
        id: &'static str,
        to: KeyMove,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = Item::of_button(id).filter(|item| item.orderable()) else {
            return false;
        };
        let shown = self.bar_shown(item.region());
        let mut moved = None;
        SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(
                |st| moved = crate::layout::move_among(st, item, &shown, to),
                cx,
            );
        });
        if let Some((place, count)) = moved {
            self.tell_bar(crate::layout::moved_text(item, place, count), cx);
        }
        true
    }

    /// Tells screen readers `text` from the pane bar (a button moved, hidden or shown, the bar
    /// reset).
    pub(crate) fn tell_bar(&mut self, text: String, cx: &mut Context<Self>) {
        self.toolbar.said = Some(text);
        cx.notify();
    }
}
