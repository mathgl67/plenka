// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The histogram of a frame's preview: its red, green and blue channels
//! and its luminance (the curve's editor draws that one), and how much is
//! clipped at either end; drawn at the top of the side panel.

use crate::i18n::tr;
use eframe::egui;

/// The histogram's bins.
pub(super) const BINS: usize = 128;

/// A share of pixels clipped above which its end is lit.
const CLIPPED: f32 = 0.001;

/// The histograms of an image, each the square root of the counts, scaled
/// to 1 at the highest of the channels (luminance at its own): the shape of
/// the tones, the clipped ends not dwarfing the rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Histogram {
    pub(super) luma: Vec<f32>,
    pub(super) rgb: [Vec<f32>; 3],
    /// The share of pixels with a channel at 0, at 255.
    pub(super) clipped: [f32; 2],
    /// All channels alike (B&W): drawn gray.
    pub(super) gray: bool,
}

impl Histogram {
    /// The histogram of a preview (sRGB-encoded).
    pub(super) fn of(image: &egui::ColorImage) -> Histogram {
        let bin = |v: f32| ((v / 256.0 * BINS as f32) as usize).min(BINS - 1);
        let (mut luma, mut rgb) = (vec![0u32; BINS], [vec![0u32; BINS], vec![0u32; BINS], vec![0u32; BINS]]);
        let (mut dark, mut bright, mut gray) = (0usize, 0usize, true);
        for p in image.pixels() {
            let c = [p.r(), p.g(), p.b()];
            let y = 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
            luma[bin(y)] += 1;
            for k in 0..3 {
                rgb[k][bin(c[k] as f32)] += 1;
            }
            dark += c.contains(&0) as usize;
            bright += c.contains(&255) as usize;
            // Within a level or two: a B&W scan's render is gray.
            gray &= c[0].abs_diff(c[1]) <= 2 && c[1].abs_diff(c[2]) <= 2;
        }
        let n = image.pixels().len().max(1) as f32;
        let scale = |v: &[u32], max: u32| v.iter().map(|&c| (c as f32 / max.max(1) as f32).sqrt()).collect::<Vec<f32>>();
        let max = rgb.iter().flatten().copied().max().unwrap_or(0);
        Histogram {
            luma: scale(&luma, luma.iter().copied().max().unwrap_or(0)),
            rgb: [scale(&rgb[0], max), scale(&rgb[1], max), scale(&rgb[2], max)],
            clipped: [dark as f32 / n, bright as f32 / n],
            gray,
        }
    }

    /// The mean of the frames' histograms (`None`: none yet), each scaled
    /// to 1 again.
    pub(super) fn mean(hists: &[&Histogram]) -> Option<Histogram> {
        let first = hists.first()?;
        let sum = |get: &dyn Fn(&Histogram) -> &Vec<f32>| {
            let mut s = vec![0.0; get(first).len()];
            for h in hists {
                s.iter_mut().zip(get(h)).for_each(|(s, v)| *s += v);
            }
            s
        };
        let norm = |v: Vec<f32>, max: f32| v.into_iter().map(|x| x / max.max(1e-6)).collect::<Vec<f32>>();
        let luma = sum(&|h| &h.luma);
        let rgb = [sum(&|h| &h.rgb[0]), sum(&|h| &h.rgb[1]), sum(&|h| &h.rgb[2])];
        let max = rgb.iter().flatten().copied().fold(0.0, f32::max);
        let lmax = luma.iter().copied().fold(0.0, f32::max);
        let n = hists.len() as f32;
        Some(Histogram {
            luma: norm(luma, lmax),
            rgb: rgb.map(|c| norm(c, max)),
            clipped: [hists.iter().map(|h| h.clipped[0]).sum::<f32>() / n, hists.iter().map(|h| h.clipped[1]).sum::<f32>() / n],
            gray: hists.iter().all(|h| h.gray),
        })
    }
}

/// `hist` drawn across the panel, `height` points high: the channels over
/// one another (gray for B&W), the clipped ends lit; `what` says whose it
/// is. `clipping`: whether the picture beside it shows where it is clipped,
/// if there is one; true when a corner is clicked, to show it or not.
pub(super) fn show(ui: &mut egui::Ui, hist: Option<&Histogram>, what: &str, height: f32, clipping: Option<bool>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), if clipping.is_some() { egui::Sense::CLICK | egui::Sense::HOVER } else { egui::Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tr!("Histogram")));
    let v = ui.visuals();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, v.extreme_bg_color);
    let weak = v.weak_text_color();
    for q in 1..4 {
        let x = rect.left() + rect.width() * q as f32 / 4.0;
        painter.vline(x, rect.y_range(), egui::Stroke::new(1.0, weak.gamma_multiply(0.15)));
    }
    let inner = rect.shrink2(egui::vec2(1.0, 4.0));
    let area = |h: &[f32], fill: egui::Color32| {
        let w = inner.width() / h.len() as f32;
        // A bar a bin: a column of rectangles (convex, filled alike).
        for (k, &y) in h.iter().enumerate() {
            if y <= 0.0 {
                continue;
            }
            let x = inner.left() + k as f32 * w;
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, inner.bottom() - y * inner.height()), egui::pos2(x + w + 0.5, inner.bottom())), 0.0, fill);
        }
    };
    let dark = ui.visuals().dark_mode;
    match hist {
        Some(h) if h.gray => area(&h.luma, weak.gamma_multiply(0.8)),
        Some(h) => {
            // Dark: added (a premultiplied color without alpha), where
            // all three meet nearly white; light: laid over one another.
            let colors = if dark {
                [egui::Color32::from_rgba_premultiplied(112, 46, 42, 0), egui::Color32::from_rgba_premultiplied(42, 104, 48, 0), egui::Color32::from_rgba_premultiplied(42, 58, 122, 0)]
            } else {
                [egui::Color32::from_rgba_unmultiplied(196, 84, 76, 80), egui::Color32::from_rgba_unmultiplied(78, 150, 88, 80), egui::Color32::from_rgba_unmultiplied(84, 114, 196, 80)]
            };
            for (c, fill) in h.rgb.iter().zip(colors) {
                area(c, fill);
            }
            // The luminance's outline, over them.
            let w = inner.width() / h.luma.len() as f32;
            let line: Vec<egui::Pos2> = h.luma.iter().enumerate().map(|(k, &y)| egui::pos2(inner.left() + (k as f32 + 0.5) * w, inner.bottom() - y * inner.height())).collect();
            painter.add(egui::Shape::line(line, egui::Stroke::new(1.0, v.text_color().gamma_multiply(0.7))));
        }
        None => {}
    }
    // On a ground of its own: the curves go under it.
    let name = painter.layout_no_wrap(what.to_string(), egui::FontId::proportional(crate::look::SMALL), v.text_color());
    let at = egui::Align2::LEFT_TOP.anchor_size(rect.left_top() + egui::vec2(6.0, 3.0), name.size());
    painter.rect_filled(at.expand2(egui::vec2(4.0, 1.0)), crate::look::CORNER, v.extreme_bg_color.gamma_multiply(0.85));
    painter.galley(at.min, name, v.text_color());
    // The clipped ends: a corner each, lit when clipped.
    let (mut hover, mut clicked) = (None, false);
    if let Some(h) = hist {
        for (end, at, dir) in [(0, rect.left_bottom(), 1.0), (1, rect.right_bottom(), -1.0)] {
            let lit = h.clipped[end] > CLIPPED;
            let color = if !lit {
                weak.gamma_multiply(0.4)
            } else if end == 0 {
                crate::look::channels(dark)[2]
            } else {
                crate::look::channels(dark)[0]
            };
            let tri = vec![at + egui::vec2(dir * 2.0, -2.0), at + egui::vec2(dir * 11.0, -2.0), at + egui::vec2(dir * 2.0, -11.0)];
            let zone = egui::Rect::from_two_pos(at, at + egui::vec2(dir * 16.0, -16.0));
            painter.add(egui::Shape::convex_polygon(tri, color, egui::Stroke::NONE));
            if clipping == Some(true) {
                painter.rect_stroke(zone, 2.0, egui::Stroke::new(1.0, weak), egui::StrokeKind::Inside);
            }
            if resp.hover_pos().is_some_and(|p| zone.contains(p)) {
                let pct = format!("{:.2}", h.clipped[end] * 100.0);
                let share = if end == 0 { tr!("{} % of the pixels black in a channel", pct) } else { tr!("{} % of the pixels white in a channel", pct) };
                hover = Some(match clipping {
                    Some(_) => format!("{share}\n{}", crate::keymap::hint(tr!("Click: show where on the picture, or hide it"), crate::keymap::Act::Clipping)),
                    None => share,
                });
                clicked = clipping.is_some() && resp.clicked();
            }
        }
    }
    match hover {
        Some(t) => {
            resp.on_hover_text(t);
        }
        None => {
            resp.on_hover_text(crate::keymap::hint(tr!("The histogram of the frame's preview, red, green and blue, the luminance outlined; the corners light up where shadows or highlights are clipped. Hide it"), crate::keymap::Act::Histogram));
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_peaks_and_clipping() {
        let px = vec![egui::Color32::from_rgb(0, 10, 10), egui::Color32::from_rgb(250, 255, 10), egui::Color32::from_gray(128), egui::Color32::from_gray(128)];
        let h = Histogram::of(&egui::ColorImage::new([4, 1], px));
        assert_eq!(h.rgb[0].len(), BINS);
        assert!(!h.gray);
        // Green and blue have two pixels at 128: the highest.
        assert_eq!(h.rgb[1][64], 1.0);
        assert!((h.rgb[0][0] - (0.5f32).sqrt()).abs() < 1e-6);
        assert_eq!(h.clipped, [0.25, 0.25]);
        let g = Histogram::of(&egui::ColorImage::new([2, 1], vec![egui::Color32::from_gray(10), egui::Color32::from_gray(250)]));
        assert!(g.gray);
        assert_eq!(g.luma.iter().filter(|&&v| v == 1.0).count(), 2);
        let m = Histogram::mean(&[&h, &g]).unwrap();
        assert_eq!(m.clipped, [0.125, 0.125]);
        assert!(!m.gray);
        assert_eq!(m.rgb.iter().flatten().copied().fold(0.0, f32::max), 1.0);
    }
}
