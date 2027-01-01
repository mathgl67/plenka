// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! From the lines of a pass to an image: the three color rows of the sensor
//! read a place of the film one after the other, and are put back over each
//! other; the pixels are averaged to the resolution kept, as they come.

use crate::esci::job::{ColorFormat, Image};

/// How the lines of a pass lie on the film.
#[derive(Debug, Clone, Copy)]
pub struct Lay {
    /// Pixels of a line.
    pub pixels: usize,
    /// Pixels and lines averaged into one.
    pub across: usize,
    pub along: usize,
    /// Whether the line is read from right to left.
    pub flip: bool,
    /// Lines by which red, green and blue lie late.
    pub late: [usize; 3],
    /// Lines more for one pixel of the line in two, the first or the second:
    /// the sensor's two rows.
    pub comb: usize,
    pub comb_first: bool,
    /// Lines of the image before the pass' first one (the pass began late).
    pub before: usize,
    /// One channel, the mean of the three rows (infrared).
    pub gray: bool,
}

/// The pixels of one color whose lines are late by as much.
struct Row {
    channel: usize,
    start: usize,
    step: usize,
    late: usize,
    sums: Vec<u32>,
}

/// An image being made of the lines of a pass.
pub struct Stack {
    lay: Lay,
    rows: Vec<Row>,
    line: usize,
    /// Bytes of a line not whole yet.
    part: Vec<u8>,
    width: usize,
    height: usize,
    data: Vec<u16>,
}

impl Stack {
    pub fn new(lay: Lay, lines: usize) -> Stack {
        debug_assert!(lay.comb == 0 || lay.across == 1);
        let (width, height) = Self::size(&lay, lines);
        let rows = (0..3)
            .flat_map(|channel| {
                let late = lay.late[channel];
                if lay.comb == 0 {
                    vec![(channel, 0, 1, late)]
                } else {
                    let even = !lay.comb_first as usize;
                    vec![(channel, even, 2, late + lay.comb), (channel, 1 - even, 2, late)]
                }
            })
            .map(|(channel, start, step, late)| Row { channel, start, step, late, sums: vec![0; width] })
            .collect();
        let samples = if lay.gray { 1 } else { 3 };
        Stack { lay, rows, line: 0, part: Vec::new(), width, height, data: vec![0; width * height * samples] }
    }

    /// Width and height of the image of a pass of `lines` lines.
    pub fn size(lay: &Lay, lines: usize) -> (usize, usize) {
        let lost = lay.late.into_iter().max().unwrap_or(0) + lay.comb;
        (lay.pixels / lay.across, lay.before + lines.saturating_sub(lost) / lay.along)
    }

    pub fn push(&mut self, mut data: &[u8]) {
        let whole = self.lay.pixels * 6;
        if !self.part.is_empty() {
            let n = data.len().min(whole - self.part.len());
            self.part.extend_from_slice(&data[..n]);
            data = &data[n..];
            if self.part.len() < whole {
                return;
            }
            let part = std::mem::take(&mut self.part);
            self.add(&part);
        }
        let mut lines = data.chunks_exact(whole);
        for l in &mut lines {
            self.add(l);
        }
        self.part.extend_from_slice(lines.remainder());
    }

    /// One line of the pass.
    pub fn add(&mut self, line: &[u8]) {
        let (y, lay) = (self.line, self.lay);
        self.line += 1;
        let samples = line.as_chunks::<2>().0;
        for r in &mut self.rows {
            let Some(place) = y.checked_sub(r.late) else { continue };
            let out = lay.before + place / lay.along;
            if out >= self.height {
                continue;
            }
            for x in (r.start..self.width * lay.across).step_by(r.step) {
                r.sums[x / lay.across] += u16::from_le_bytes(samples[3 * x + r.channel]) as u32;
            }
            if place % lay.along + 1 < lay.along {
                continue;
            }
            let n = (lay.along * lay.across) as u32;
            for x in (r.start..self.width).step_by(r.step) {
                let v = (std::mem::take(&mut r.sums[x]) + n / 2) / n;
                let to = out * self.width + if lay.flip { self.width - 1 - x } else { x };
                if lay.gray {
                    // Thirds, with what the division leaves on the last.
                    let v = (v + r.channel as u32) / 3;
                    self.data[to] = self.data[to].saturating_add(v as u16);
                } else {
                    self.data[3 * to + r.channel] = v as u16;
                }
            }
        }
    }

    pub fn done(self, resolution: u32) -> Plane {
        Plane { width: self.width, height: self.height, resolution, gray: self.lay.gray, data: self.data }
    }
}

/// A whole pass, kept to cut the frames from.
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub resolution: u32,
    pub(super) gray: bool,
    pub(super) data: Vec<u16>,
}

/// Pixels of an area (left, top, width, height).
pub type Pixels = (usize, usize, usize, usize);

impl Plane {
    pub fn cut(&self, (left, top, width, height): Pixels) -> Image {
        let n = if self.gray { 1 } else { 3 };
        let mut data = Vec::with_capacity(width * height * n * 2);
        for row in self.data.chunks_exact(self.width * n).skip(top).take(height) {
            data.extend(row[left * n..(left + width) * n].iter().flat_map(|v| v.to_le_bytes()));
        }
        Image { width: width as u32, height: height as u32, color: if self.gray { ColorFormat::Gray16 } else { ColorFormat::Rgb48 }, resolution: self.resolution, data }
    }

    pub fn whole(&self) -> Image {
        self.cut((0, 0, self.width, self.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The film at line `y`, pixel `x`, color `c`.
    fn film(x: usize, y: usize, c: usize) -> u16 {
        (1000 * c + 100 * (x / 2) + 7 * (y / 2)) as u16
    }

    fn pass(lay: &Lay, lines: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..lines {
            for x in 0..lay.pixels {
                for c in 0..3 {
                    let even = (x % 2 == 0) == lay.comb_first;
                    let late = lay.late[c] + if even { lay.comb } else { 0 };
                    out.extend(film(x, y.saturating_sub(late), c).to_le_bytes());
                }
            }
        }
        out
    }

    #[test]
    fn colors_are_put_back_over_each_other() {
        let lay = Lay { pixels: 9, across: 1, along: 1, flip: true, late: [4, 2, 0], comb: 0, comb_first: true, before: 1, gray: false };
        for (lay, lines) in [(lay, 20), (Lay { across: 2, along: 2, flip: false, ..lay }, 21), (Lay { comb: 4, before: 0, ..lay }, 24)] {
            let mut s = Stack::new(lay, lines);
            // In pieces that are not whole lines.
            pass(&lay, lines).chunks(37).for_each(|d| s.push(d));
            let p = s.done(600);
            assert_eq!((p.width, p.height), Stack::size(&lay, lines));
            for y in lay.before..p.height {
                for x in 0..p.width {
                    let from = if lay.flip { p.width - 1 - x } else { x };
                    let want: [u16; 3] = std::array::from_fn(|c| film(from * lay.across, (y - lay.before) * lay.along, c));
                    assert_eq!(p.data[3 * (y * p.width + x)..][..3], want, "{x},{y} of {lay:?}");
                }
            }
            let cut = p.cut((1, 2, 3, 4));
            assert_eq!((cut.width, cut.height, cut.data.len()), (3, 4, 72));
            assert_eq!(cut.data[..2], p.data[3 * (2 * p.width + 1)].to_le_bytes());
        }
        let lay = Lay { gray: true, before: 0, ..lay };
        let mut s = Stack::new(lay, 20);
        s.push(&pass(&lay, 20));
        let ir = s.done(3600);
        assert!(ir.whole().color == ColorFormat::Gray16 && ir.data[0].abs_diff(1000 + 100 * 4) <= 1, "{}", ir.data[0]);
    }
}
