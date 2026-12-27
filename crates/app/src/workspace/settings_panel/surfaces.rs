// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Appearance presets change ordinary settings together. A manual edit is reflected
//! in the name immediately, with no extra preference to get out of sync.

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window, div, prelude::*};
use rust_i18n::t;

use super::rows::{card, choice, expander, row_control, row_text, set};
use super::{Page, SettingsPanel};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::keynav::KeyStop as _;
use crate::settings::{Accent, DarkShade, Material, Settings, ThemeMode, Tint};
use crate::theme::{self, SurfaceStyle};

#[derive(Clone, Copy, Eq, PartialEq)]
struct Preset {
    mode: ThemeMode,
    shade: DarkShade,
    material: Material,
    tint: Tint,
    accent: Accent,
    surfaces: SurfaceStyle,
}

impl Preset {
    fn read(s: &Settings) -> Self {
        Self {
            mode: s.theme,
            shade: s.dark_shade,
            material: s.material,
            tint: s.tint,
            accent: s.accent,
            surfaces: s.surfaces,
        }
    }

    fn apply(self, s: &mut Settings) {
        s.theme = self.mode;
        s.dark_shade = self.shade;
        s.material = self.material;
        s.tint = self.tint;
        s.accent = self.accent;
        s.surfaces = self.surfaces;
    }
}

fn preset(
    mode: ThemeMode,
    material: Material,
    accent: u32,
    tint: u32,
    [window, pane, toolbar, edge, radius]: [u8; 5],
) -> Preset {
    Preset {
        mode,
        shade: DarkShade::Black,
        material,
        accent: Accent::Color(accent),
        tint: Tint::Color(tint),
        surfaces: SurfaceStyle {
            window: Some(window),
            pane: Some(pane),
            toolbar: Some(toolbar),
            edge: Some(edge),
            radius: Some(radius),
        },
    }
}

fn presets() -> [(Preset, Cow<'static, str>); 11] {
    use Material::{Acrylic, MicaAlt, Solid};
    use ThemeMode::{Dark, Light};

    [
        (
            super::registry::with_defaults(Preset::read),
            Cow::Borrowed(arke_core::product::NAME),
        ),
        (
            preset(Light, Acrylic, 0x00_7aff, 0xdc_ebff, [18, 44, 36, 58, 16]),
            t!("palette.glacier"),
        ),
        (
            preset(Light, Acrylic, 0xff_2d55, 0xfc_e4ec, [20, 46, 38, 54, 17]),
            t!("palette.blossom"),
        ),
        (
            preset(Light, Acrylic, 0x10_b981, 0xdf_f7ee, [18, 44, 36, 52, 16]),
            t!("palette.mint"),
        ),
        (
            preset(Light, MicaAlt, 0xd9_7706, 0xf6_efe4, [38, 66, 56, 42, 14]),
            t!("palette.sand"),
        ),
        (
            preset(Light, Acrylic, 0x8b_5cf6, 0xed_e7fa, [20, 44, 38, 60, 17]),
            t!("palette.lavender"),
        ),
        (
            preset(Dark, Acrylic, 0x38_bdf8, 0x0f_172a, [24, 44, 38, 56, 16]),
            t!("palette.aurora"),
        ),
        (
            preset(Dark, Acrylic, 0xf5_9e0b, 0x14_1418, [28, 48, 42, 62, 15]),
            t!("palette.obsidian"),
        ),
        (
            preset(Dark, MicaAlt, 0x34_d399, 0x0f_1f1c, [34, 54, 46, 46, 15]),
            t!("palette.forest"),
        ),
        (
            preset(Dark, Acrylic, 0xec_4899, 0x17_1026, [22, 40, 34, 72, 18]),
            t!("palette.neon"),
        ),
        (
            preset(Light, Solid, 0x00_7aff, 0xf2_f2f7, [95, 98, 98, 28, 14]),
            t!("palette.white"),
        ),
    ]
}

pub(super) fn colors(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let current = Preset::read(p.s);
    let mut options = presets().to_vec();
    if !options.iter().any(|(preset, _)| *preset == current) {
        options.insert(0, (current, t!("settings.custom")));
    }
    card(
        Icon::Theme,
        t!("settings.color_preset"),
        Some(t!("settings.color_preset_desc")),
        choice("color-preset", &options, current, |st, v| v.apply(st), p.ui),
    )
}

/// All the sliders on this page support the same keyboard navigation.
pub(super) struct Range {
    pub id: &'static str,
    pub label: Cow<'static, str>,
    pub min: u8,
    pub max: u8,
    pub step: u8,
}

impl Range {
    pub(super) fn slider(
        &self,
        value: u8,
        dragging: Rc<Cell<bool>>,
        apply: impl Fn(u8, &mut App) + Copy + 'static,
    ) -> AnyElement {
        let (min, max, step) = (self.min, self.max, self.step);
        let value = value.clamp(min, max);
        let span = f32::from(max - min);
        let track = crate::slider::slider(
            f32::from(value - min) / span,
            dragging,
            Rc::new(move |fraction: f32, _: &mut Window, cx: &mut App| {
                apply(min + (fraction.clamp(0., 1.) * span).round() as u8, cx);
            }),
        )
        .w(super::appearance::slider_w());
        div()
            .id(self.id)
            .a11y(gpui::Role::Slider, self.label.to_string())
            .a11y_node(move |node| {
                node.set_numeric_value(f64::from(value));
                node.set_min_numeric_value(f64::from(min));
                node.set_max_numeric_value(f64::from(max));
                node.set_numeric_value_step(f64::from(step));
            })
            .key_stop()
            .rounded(theme::r_8())
            .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let to = match event.keystroke.key.as_str() {
                    "left" | "down" => value.saturating_sub(step),
                    "right" | "up" => value.saturating_add(step),
                    "pagedown" => value.saturating_sub(step * 4),
                    "pageup" => value.saturating_add(step * 4),
                    "home" => min,
                    "end" => max,
                    _ => return,
                };
                cx.stop_propagation();
                apply(to.clamp(min, max), cx);
            })
            .child(track)
            .into_any_element()
    }
}

pub(super) fn summary(s: &Settings) -> Cow<'static, str> {
    if s.surfaces == SurfaceStyle::default() {
        t!("palette.automatic")
    } else {
        t!("settings.custom")
    }
}

struct Control {
    id: &'static str,
    label: Cow<'static, str>,
    limits: [u8; 2],
    fallback: u8,
    field: fn(&mut SurfaceStyle) -> &mut Option<u8>,
}

pub(super) fn surfaces(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let controls = [
        Control {
            id: "window-opacity",
            label: t!("settings.window_opacity"),
            limits: [8, 95],
            fallback: 32,
            field: |s| &mut s.window,
        },
        Control {
            id: "pane-opacity",
            label: t!("settings.pane_opacity"),
            limits: [15, 98],
            fallback: 68,
            field: |s| &mut s.pane,
        },
        Control {
            id: "toolbar-opacity",
            label: t!("settings.toolbar_opacity"),
            limits: [12, 98],
            fallback: 48,
            field: |s| &mut s.toolbar,
        },
        Control {
            id: "pane-edge",
            label: t!("settings.pane_edge"),
            limits: [5, 100],
            fallback: 42,
            field: |s| &mut s.edge,
        },
        Control {
            id: "pane-radius",
            label: t!("settings.pane_radius"),
            limits: [4, 24],
            fallback: 12,
            field: |s| &mut s.radius,
        },
    ];
    let mut style = p.s.surfaces.bounded();
    let mut body = div().flex().flex_col().gap(theme::s_12()).p(theme::s_16());
    for (control, drag) in controls.into_iter().zip(&p.panel.surface_drags) {
        let Control {
            id,
            label,
            limits: [min, max],
            fallback,
            field,
        } = control;
        let value = *field(&mut style);
        let unit = if id == "pane-radius" { " px" } else { "%" };
        let display = value.map_or_else(
            || t!("palette.automatic").into_owned(),
            |v| format!("{v}{unit}"),
        );
        let slider = Range {
            id,
            label: label.clone(),
            min,
            max,
            step: 1,
        }
        .slider(value.unwrap_or(fallback), Rc::clone(drag), move |v, cx| {
            set(cx, |s| *field(&mut s.surfaces) = Some(v));
        });
        body = body.child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(theme::s_12())
                .child(row_text(label.into_owned().into(), None))
                .child(row_control(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::s_12())
                        .child(slider)
                        .child(
                            div()
                                .text_size(theme::fs_12())
                                .text_color(theme::text_muted())
                                .child(display),
                        ),
                )),
        );
    }
    expander(
        "surfaces",
        Icon::Window,
        t!("settings.surfaces"),
        t!("settings.surfaces_desc"),
        div()
            .text_color(theme::text_muted())
            .child(summary(p.s).into_owned())
            .into_any_element(),
        p.panel.expanded.contains("surfaces"),
        body.into_any_element(),
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applying_any_preset_retains_unrelated_preferences_and_can_be_reset() {
        let mut s = Settings {
            ui_scale: 110,
            ..Settings::default()
        };
        for (preset, _) in presets() {
            preset.apply(&mut s);
            assert!(Preset::read(&s) == preset);
            assert_eq!(s.surfaces, s.surfaces.bounded());
            assert_eq!(s.ui_scale, 110);
        }
        presets()[0].0.apply(&mut s);
        assert_eq!(s.surfaces, SurfaceStyle::default());
        assert_eq!(s.ui_scale, 110);
    }
}
