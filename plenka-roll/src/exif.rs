// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What `roll.toml` says about a frame, as EXIF: the part of the XMP packet
//! ([`crate::xmp`]) that cameras write too, for the viewers and phone
//! galleries that read nothing else. Only what is known: a year is no date,
//! "pose B" no speed.

use crate::roll::Roll;
use crate::tiff::Val;
use crate::xmp;

/// What a positive says of itself besides its pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// The XMP packet.
    pub xmp: Vec<u8>,
    pub exif: Exif,
}

/// The EXIF fields of a positive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exif {
    pub description: Option<String>,
    pub author: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// Seconds, as a fraction.
    pub exposure: Option<(u32, u32)>,
    pub f_number: Option<(u32, u32)>,
    pub iso: Option<u16>,
    /// `YYYY:MM:DD HH:MM:SS`, at midnight: EXIF has no day alone.
    pub date: Option<String>,
}

/// What the positive of frame `n` says, or `None` when the roll file says
/// nothing.
pub fn info(roll: &Roll, n: u32) -> Option<Info> {
    Some(Info { xmp: xmp::packet(roll, n)?, exif: Exif::of(roll, n) })
}

impl Exif {
    fn of(roll: &Roll, n: u32) -> Exif {
        let fields = roll.resolved(n);
        // A text ends at its first zero.
        let text = |k: &str| {
            let v = fields.iter().find(|(key, _)| *key == k)?.1.display();
            Some(v.replace('\0', "").trim().to_string()).filter(|s| !s.is_empty())
        };
        let ratio = |s: String| {
            let (a, b) = s.split_once('/')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        };
        let description: Vec<String> = [text("description"), text("note")].into_iter().flatten().collect();
        Exif {
            description: (!description.is_empty()).then(|| description.join(" — ")),
            author: text("author"),
            camera: text("camera"),
            lens: text("lens"),
            exposure: text("speed").as_deref().and_then(xmp::exposure_time).and_then(ratio),
            f_number: text("aperture").as_deref().and_then(xmp::f_number).map(xmp::rational).and_then(ratio).filter(|r| r.0 > 0),
            iso: text("ei").and_then(|e| e.parse().ok()).filter(|&i| i > 0),
            date: text("shot").as_deref().and_then(xmp::single_date).filter(|d| d.len() == 10).map(|d| format!("{} 00:00:00", d.replace('-', ":"))),
        }
    }

    /// The tags of a file: the image's, and those of the picture's taking in
    /// a directory of their own. `camera`: whether to name it, which a DNG
    /// does not (its Model says how to develop it).
    pub(crate) fn tags(&self, camera: bool) -> Vec<(u16, Val)> {
        let ascii = |tag: u16, s: &Option<String>| s.clone().map(|s| (tag, Val::Ascii(s)));
        let ratio = |tag: u16, r: Option<(u32, u32)>| r.map(|r| (tag, Val::Rational(vec![r])));
        let taken: Vec<(u16, Val)> = [
            ratio(33434, self.exposure),                                // ExposureTime
            ratio(33437, self.f_number),                                // FNumber
            self.iso.map(|i| (34855, Val::Short(vec![i]))),             // PhotographicSensitivity
            ascii(36867, &self.date),                                   // DateTimeOriginal
            ascii(42036, &self.lens),                                   // LensModel
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut tags: Vec<(u16, Val)> = [ascii(270, &self.description), ascii(272, &self.camera.clone().filter(|_| camera)), ascii(315, &self.author)].into_iter().flatten().collect();
        if !taken.is_empty() {
            let version = (36864, Val::Undefined(b"0232".to_vec()));
            tags.push((34665, Val::Ifd([vec![version], taken].concat())));
        }
        tags
    }

    /// The payload of a JPEG's APP1 segment, for a picture at `dpi`; `None`
    /// when there is nothing to say.
    pub(crate) fn segment(&self, dpi: u32) -> Option<Vec<u8>> {
        let mut tags = self.tags(true);
        if tags.is_empty() {
            return None;
        }
        tags.extend([(282, Val::Rational(vec![(dpi, 1)])), (283, Val::Rational(vec![(dpi, 1)])), (296, Val::Short(vec![2]))]);
        Some([&b"Exif\0\0"[..], &crate::tiff::tags_alone(tags)].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_known() {
        let roll = Roll::parse(
            "camera = \"Pen F\"\nauthor = \"M.\"\ndescription = \"Été\"\nei = 400\n\
             [frames.1]\nlens = \"38 mm\"\naperture = \"f/2.8\"\nspeed = \"1/30\"\nshot = 2026-07-20\nnote = \"La vache\"\n\
             [frames.2]\naperture = \"grand\"\nspeed = \"pose B\"\nshot = \"2026-07\"\nei = \"400/27\"\n",
            "r",
        )
        .unwrap();
        let e = info(&roll, 1).unwrap().exif;
        assert_eq!((e.camera.as_deref(), e.lens.as_deref(), e.author.as_deref()), (Some("Pen F"), Some("38 mm"), Some("M.")));
        assert_eq!((e.exposure, e.f_number, e.iso, e.date.as_deref()), (Some((1, 30)), Some((28, 10)), Some(400), Some("2026:07:20 00:00:00")));
        assert_eq!(e.description.as_deref(), Some("Été — La vache"));
        let e = info(&roll, 2).unwrap().exif;
        assert_eq!((e.exposure, e.f_number, e.iso, e.date), (None, None, None, None));
        assert!(info(&Roll::default(), 1).is_none());
        assert_eq!(Exif::default().segment(300), None);
        // A DNG's Model is its own.
        assert!(roll.get("camera").is_some() && !info(&roll, 1).unwrap().exif.tags(false).iter().any(|t| t.0 == 272));
    }
}
