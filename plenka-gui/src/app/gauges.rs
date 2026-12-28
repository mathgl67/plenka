// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What tells of the frame shown large, over it: where it is clipped (J),
//! and the values under the pointer.

use super::App;
use crate::i18n::tr;
use crate::look::over;
use crate::work;
use eframe::egui;
use plenka_filmscan::negative::Analysis;
use plenka_roll::settings::ConvertArgs;
use egui::Color32;

/// The square of film read under the pointer, and by the pipette, mm: wider
/// than a grain.
const READ_MM: f64 = 0.3;

/// Over `image` (a render's pixels), where a channel is clipped: white
/// before black. `None`: nowhere.
pub(super) fn clips(image: &egui::ColorImage) -> Option<egui::ColorImage> {
    let mark = |p: &Color32| {
        let c = [p.r(), p.g(), p.b()];
        if c.contains(&255) {
            over::CLIPPED[1]
        } else if c.contains(&0) {
            over::CLIPPED[0]
        } else {
            Color32::TRANSPARENT
        }
    };
    let marks: Vec<Color32> = image.pixels().iter().map(mark).collect();
    marks.iter().any(|&m| m != Color32::TRANSPARENT).then(|| egui::ColorImage::new(image.resolution(), marks))
}

/// The mean of `image` on `w` x `h` pixels (one at least) around `at`
/// (fractions of its width and height).
fn mean_at(image: &egui::ColorImage, at: egui::Vec2, (w, h): (f32, f32)) -> [u8; 3] {
    let [iw, ih] = image.resolution();
    let span = |c: f32, size: f32, n: usize| {
        let (c, half) = (c * n as f32, (size / 2.0).max(0.5));
        let a = ((c - half).round().max(0.0) as usize).min(n - 1);
        a..((c + half).round() as usize).clamp(a + 1, n)
    };
    let (xs, ys) = (span(at.x, w, iw), span(at.y, h, ih));
    let n = (xs.len() * ys.len()) as f32;
    let mut sum = [0.0f32; 3];
    for y in ys {
        for p in &image.pixels()[y * iw + xs.start..y * iw + xs.end] {
            for (s, v) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) {
                *s += v as f32;
            }
        }
    }
    sum.map(|s| (s / n).round() as u8)
}

/// `values` of the positive and `densities` of the film, in words.
fn words(values: Option<[u8; 3]>, densities: &[f32]) -> String {
    let d = densities.iter().map(|d| format!("{d:.2}")).collect::<Vec<_>>().join(" ");
    let d = tr!("density {}", d);
    match values {
        Some([r, g, b]) if densities.len() == 3 => format!("{}   {d}", tr!("R {} G {} B {}", r, g, b)),
        Some([_, g, _]) => format!("{}   {d}", tr!("gray {}", g)),
        None => d,
    }
}

impl App {
    /// The film's transmissions in the frame `i` at `at` (fractions of the
    /// positive shown, turned by `orient`), with the settings and the
    /// analysis it is rendered with; `of_roll`: the roll's, though the frame
    /// keeps another (what is picked there for the roll).
    fn film_at(&self, i: usize, orient: work::Orient, at: (f32, f32), of_roll: bool) -> Option<(Vec<f32>, &ConvertArgs, &Analysis)> {
        let f = self.frames.get(i)?;
        let (proxy, measured, roll, res) = (f.proxy.as_ref()?, f.measured.as_ref()?, self.work.analysis.as_ref()?, self.resolved.as_ref().ok()?);
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        // Back from the positive's turns: shown = M picture, M orthogonal.
        let m = orient.matrix();
        let (sx, sy) = (2.0 * at.0 - 1.0, 2.0 * at.1 - 1.0);
        let px = m[0][0] as f32 * sx + m[1][0] as f32 * sy;
        let py = m[0][1] as f32 * sx + m[1][1] as f32 * sy;
        let t = proxy.sample(proxy.picture(fa, roll, measured), plenka_roll::convert::warp_of(fa, measured.upright), ((px + 1.0) / 2.0, (py + 1.0) / 2.0), READ_MM);
        let an = self.item_of(i).map_or(&roll.analysis, |k| if of_roll { roll.of_roll(k) } else { roll.of_frame(k) });
        Some((t, fa, an))
    }

    /// The film's densities in the frame `i` at `at`, in the space of the
    /// black and white points.
    pub(super) fn densities_at(&self, i: usize, orient: work::Orient, at: (f32, f32), of_roll: bool) -> Option<Vec<f32>> {
        let (t, fa, an) = self.film_at(i, orient, at, of_roll)?;
        let black = fa.black.unwrap_or([0.0; 3]);
        Some(t.iter().enumerate().map(|(c, &v)| an.density_of(c, v, if t.len() == 3 { black[c] } else { 0.0 })).collect())
    }

    /// The balance that makes frame `i` gray at `at`, as bright as it is.
    /// `None`: too dark or too colored there.
    pub(super) fn gray_at(&self, i: usize, orient: work::Orient, at: (f32, f32), of_roll: bool) -> Option<[f32; 3]> {
        let (t, fa, an) = self.film_at(i, orient, at, of_roll)?;
        let scene = self.frames[i].proxy.as_ref()?.scene_of(&t, &plenka_roll::convert::own_analysis(an, fa), fa)?;
        plenka_filmscan::negative::gray_balance(scene, fa.balance.unwrap_or([0.0; 3]))
    }

    /// The values of frame `i` at `at` (fractions of the positive shown,
    /// turned by `orient`): the preview's, 0 to 255 in sRGB, and the film's
    /// densities. The slides', which grow with the light for the analysis,
    /// are told as the film has them.
    pub(super) fn readout(&self, i: usize, orient: work::Orient, at: (f32, f32)) -> Option<String> {
        let mut d = self.densities_at(i, orient, at, false)?;
        if self.work.analysis.as_ref()?.analysis.positive {
            d.iter_mut().for_each(|d| *d = plenka_filmscan::negative::MAX_D - *d);
        }
        let f = &self.frames[i];
        // The preview not turned yet as the view is: its values are not of
        // this place.
        let values = f.image.as_ref().filter(|_| f.orient == orient && f.span.at.is_positive()).map(|image| {
            let p = egui::pos2(at.0 * f.span.full.x, at.1 * f.span.full.y);
            let of = (p - f.span.at.min) / f.span.at.size();
            // The scan's pixels the square covers, in the preview's.
            let px = f.proxy.as_ref().map_or(0.0, |p| READ_MM / 25.4 * p.whole().resolution as f64) as f32;
            let [w, h] = image.resolution();
            mean_at(image, of.clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.0)), (px * w as f32 / f.span.at.width(), px * h as f32 / f.span.at.height()))
        });
        Some(words(values, &d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_pixels_are_marked() {
        let px = vec![Color32::from_rgb(0, 10, 20), Color32::from_gray(128), Color32::from_rgb(9, 255, 0), Color32::from_gray(254)];
        let m = clips(&egui::ColorImage::new([2, 2], px)).unwrap();
        assert_eq!(m.pixels(), [over::CLIPPED[0], Color32::TRANSPARENT, over::CLIPPED[1], Color32::TRANSPARENT]);
        assert!(clips(&egui::ColorImage::filled([3, 3], Color32::from_gray(1))).is_none());
    }

    #[test]
    fn a_square_is_read_within_the_image() {
        let px = (0..16).map(|k| Color32::from_gray(k * 10)).collect();
        let image = egui::ColorImage::new([4, 4], px);
        // One pixel, then the four in the middle, then a corner's edge.
        assert_eq!(mean_at(&image, egui::vec2(0.4, 0.1), (0.1, 0.1)), [10; 3]);
        assert_eq!(mean_at(&image, egui::vec2(0.5, 0.5), (2.0, 2.0)), [75; 3]);
        assert_eq!(mean_at(&image, egui::vec2(1.0, 1.0), (1.0, 1.0)), [150; 3]);
        assert_eq!(mean_at(&image, egui::vec2(0.0, 0.0), (100.0, 100.0)), [75; 3]);
    }

    #[test]
    fn the_values_in_words() {
        assert_eq!(words(Some([1, 2, 3]), &[0.5, 0.614, 1.0]), "R 1 G 2 B 3   density 0.50 0.61 1.00");
        assert_eq!(words(Some([7; 3]), &[0.5]), "gray 7   density 0.50");
        assert_eq!(words(None, &[0.5]), "density 0.50");
    }
}
