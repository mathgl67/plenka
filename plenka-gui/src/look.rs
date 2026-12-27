// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How the interface looks: its colors, its sizes, in both themes. Grays
//! for what is chosen (tabs, modes, tools), so that nothing colored sits by
//! the pictures without a reason; the amber of the logo for a screen's main
//! action, the active frame, and what is one frame's alone. The tests hold
//! the contrasts: 4.5:1 for text, 3:1 for what must be seen to be used.

use eframe::egui;
use egui::Color32;

/// The space between things: within a group, between groups, between parts
/// (with [`GAP`] and [`WIDE`], all of one scale).
pub const TIGHT: f32 = 4.0;
pub const GAP: f32 = 8.0;
pub const WIDE: f32 = 16.0;

/// The corners: what is pressed or read; what holds it (windows, pills).
pub const CORNER: u8 = 4;
pub const ROUND: u8 = 8;

/// The text's sizes: what is read, what goes with it, the titles.
pub const TEXT: f32 = 13.0;
pub const SMALL: f32 = 11.0;
/// How much of an error's or a warning's color is under its text.
pub const TINT: f32 = 0.14;
const TITLE: f32 = 18.0;

/// Over the pictures, whatever the theme.
pub mod over {
    use super::Color32;

    /// The patch under a text.
    pub const PATCH: Color32 = Color32::from_black_alpha(180);
    /// A text on it: plain, a warning, an error.
    pub const TEXT: Color32 = Color32::from_gray(230);
    pub const WARN: Color32 = Color32::from_rgb(255, 200, 90);
    pub const ERROR: Color32 = Color32::from_rgb(255, 170, 160);
    /// Where the picture is clipped: to black, to white (the colors of the
    /// histogram's corners, stronger).
    pub const CLIPPED: [Color32; 2] = [Color32::from_rgb(40, 110, 255), Color32::from_rgb(255, 40, 30)];
    /// What the infrared cleaning repairs: a color film seldom has.
    pub const DEFECT: Color32 = Color32::from_rgb(255, 0, 220);
    /// Over a rejected frame: its picture still told, no longer looked at.
    pub const REJECTED: Color32 = Color32::from_black_alpha(150);
    /// The selected frames' ring, and the dark edge on both its sides.
    pub const RING: Color32 = Color32::from_rgb(240, 160, 30);
    pub const EDGE: Color32 = Color32::from_rgb(30, 18, 0);
    /// A guide's line, faint and while something moves, and the darker one
    /// under it, wider by [`HALO`].
    pub const GUIDE: Color32 = Color32::from_rgba_premultiplied(110, 110, 110, 110);
    pub const GUIDE_STRONG: Color32 = Color32::from_rgba_premultiplied(170, 170, 170, 170);
    pub const SHADOW: Color32 = Color32::from_black_alpha(130);
    pub const HALO: f32 = 2.0;
}

/// The accent's fill, and the color of a text on it.
pub fn accent(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(138, 84, 22), Color32::from_rgb(255, 224, 184))
    } else {
        (Color32::from_rgb(244, 184, 92), Color32::from_rgb(72, 38, 0))
    }
}

/// The channels' colors, red, green, blue: as letters, as marks.
pub fn channels(dark: bool) -> [Color32; 3] {
    if dark {
        [Color32::from_rgb(236, 112, 102), Color32::from_rgb(104, 196, 104), Color32::from_rgb(112, 158, 246)]
    } else {
        [Color32::from_rgb(188, 38, 30), Color32::from_rgb(20, 112, 34), Color32::from_rgb(30, 84, 200)]
    }
}

/// The panel's color while what it edits is one frame's alone: seen from
/// the corner of the eye.
pub fn tinted(v: &egui::Visuals) -> Color32 {
    crate::widgets::mix(v.panel_fill, accent(v.dark_mode).0, 0.10)
}

/// The ring of the widget that has the keyboard.
pub fn focus(v: &egui::Visuals) -> Color32 {
    v.strong_text_color()
}

/// Draw what follows in the accent: a value that is this frame's own, next
/// to those that follow the roll.
pub fn own(ui: &mut egui::Ui) {
    let c = ui.visuals().hyperlink_color;
    ui.visuals_mut().override_text_color = Some(c);
    ui.visuals_mut().widgets.inactive.fg_stroke.color = c;
}

/// Both themes set on `ctx`.
pub fn set(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Dark, true), (egui::Theme::Light, false)] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = egui::vec2(GAP, TIGHT);
            s.spacing.button_padding = egui::vec2(GAP, 3.0);
            s.spacing.interact_size.y = 20.0;
            s.spacing.window_margin = egui::Margin::same(12);
            // Thin, as it is now seen.
            s.spacing.slider_rail_height = 4.0;
            for (style, size) in [(egui::TextStyle::Small, SMALL), (egui::TextStyle::Body, TEXT), (egui::TextStyle::Button, TEXT), (egui::TextStyle::Heading, TITLE)] {
                s.text_styles.insert(style, egui::FontId::proportional(size));
            }
            colors(&mut s.visuals, dark);
        });
    }
}

fn colors(v: &mut egui::Visuals, dark: bool) {
    // `d` in the dark theme, `l` in the light one.
    let gray = |d: u8, l: u8| Color32::from_gray(if dark { d } else { l });
    let w = &mut v.widgets;
    for w in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open, &mut w.noninteractive] {
        w.corner_radius = egui::CornerRadius::same(CORNER);
    }
    // Texts, and weak ones that are still read.
    w.noninteractive.fg_stroke.color = gray(200, 60);
    w.inactive.fg_stroke.color = gray(224, 36);
    // The sliders' rails and the edges of the boxes to tick, under the pointer too.
    w.inactive.bg_fill = gray(112, 134);
    w.hovered.bg_fill = gray(124, 120);
    w.active.bg_fill = gray(100, 146);
    v.weak_text_color = Some(gray(160, 88));
    v.selection.bg_fill = gray(108, 134);
    v.selection.stroke.color = gray(255, 0);
    v.window_corner_radius = egui::CornerRadius::same(ROUND);
    v.menu_corner_radius = egui::CornerRadius::same(ROUND);
    (v.hyperlink_color, v.error_fg_color, v.warn_fg_color) = if dark {
        (Color32::from_rgb(240, 162, 58), Color32::from_rgb(255, 125, 115), Color32::from_rgb(255, 160, 50))
    } else {
        (Color32::from_rgb(156, 84, 0), Color32::from_rgb(176, 0, 0), Color32::from_rgb(145, 75, 0))
    };
}

/// The contrast of two opaque colors, 1 to 21 (WCAG 2).
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// `top` laid over `under`, as the screen shows it.
#[cfg(test)]
pub fn laid(top: Color32, under: Color32) -> Color32 {
    under.blend(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text is read (4.5:1) and what is used is seen (3:1), in both themes,
    /// on every ground they are drawn on.
    #[test]
    fn the_contrasts_hold_in_both_themes() {
        let ctx = egui::Context::default();
        set(&ctx);
        let mut low = Vec::new();
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let v = ctx.style_of(theme).visuals.clone();
            let dark = v.dark_mode;
            let mut check = |what: String, a: Color32, b: Color32, least: f32| {
                let c = contrast(a, b);
                if c < least {
                    low.push(format!("{theme:?}: {what}: {c:.2} < {least}"));
                }
            };
            let w = &v.widgets;
            let weak = v.weak_text_color();
            let grounds = [("panel", v.panel_fill), ("window", v.window_fill), ("tinted panel", tinted(&v)), ("field", v.extreme_bg_color)];
            for (name, ground) in grounds {
                let texts = [("text", v.text_color()), ("weak text", weak), ("link", v.hyperlink_color), ("error", v.error_fg_color), ("warning", v.warn_fg_color)];
                for (text, color) in texts {
                    check(format!("{text} on the {name}"), color, ground, 4.5);
                }
                for (letter, color) in ["R", "G", "B"].into_iter().zip(channels(dark)) {
                    check(format!("{letter} on the {name}"), color, ground, 4.5);
                }
                for color in [v.error_fg_color, v.warn_fg_color] {
                    check(format!("a notice on the {name}"), color, laid(color.gamma_multiply(TINT), ground), 4.5);
                }
                check(format!("a rail, a box on the {name}"), w.inactive.bg_fill, ground, 3.0);
                check(format!("a slider's handle on the {name}"), w.inactive.fg_stroke.color, ground, 3.0);
                check(format!("the keyboard's ring on the {name}"), focus(&v), ground, 3.0);
                check(format!("what is chosen on the {name}"), v.selection.bg_fill, ground, 3.0);
            }
            check("a tick in its box".into(), w.inactive.fg_stroke.color, w.inactive.weak_bg_fill, 3.0);
            check("an own setting's tick".into(), v.hyperlink_color, w.inactive.weak_bg_fill, 4.5);
            check("a button's text".into(), w.inactive.fg_stroke.color, w.inactive.weak_bg_fill, 4.5);
            check("the active setting's key".into(), weak, w.inactive.weak_bg_fill, 4.5);
            check("a chosen tab's text".into(), v.selection.stroke.color, v.selection.bg_fill, 4.5);
            let (fill, text) = accent(dark);
            check("a text on the accent".into(), text, fill, 4.5);
        }
        assert!(low.is_empty(), "{}", low.join("\n"));
    }

    /// A guide is seen on black, on gray and on a white sky: by its light
    /// line or by its dark sides.
    #[test]
    fn a_guide_is_seen_on_any_picture() {
        for picture in [0, 60, 119, 180, 220, 255].map(Color32::from_gray) {
            for line in [over::GUIDE, over::GUIDE_STRONG] {
                let side = laid(over::SHADOW, picture);
                let middle = laid(line, side);
                let best = contrast(side, picture).max(contrast(middle, picture)).max(contrast(middle, side));
                assert!(best >= 3.0, "{picture:?}: {best:.2}");
            }
        }
    }
}
