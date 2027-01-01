// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The settings' value parsers (clap's `value_parser`, also used by
//! `plenka.toml`), and `shell_quote` for the commands written back.

use super::{AreaMm, BaseArg, ExposureArg, Extra, FirstArg, OutFormat, Perspective, PointArg, Ratio, Rotate, RotateEntry};

/// `s` as one shell word: unchanged when it is plain, else single-quoted.
pub fn shell_quote(s: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-+=.,:/@%".contains(c);
    if !s.is_empty() && s.chars().all(plain) { s.to_string() } else { format!("'{}'", s.replace('\'', "'\\''")) }
}

pub fn parse_frame_size(s: &str) -> std::result::Result<plenka_filmscan::frames::FrameSize, String> {
    plenka_filmscan::frames::FrameSize::parse(s)
}

/// `--ratio`: `free` (or `none`), a film format of
/// [`plenka_filmscan::frames::FRAME_SIZES`], `W:H` (or `WxH`, a frame size in mm)
/// or a number; either way round.
pub fn parse_ratio(s: &str) -> std::result::Result<Ratio, String> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("free") || t.eq_ignore_ascii_case("none") {
        return Ok(Ratio::Free);
    }
    let names: Vec<&str> = plenka_filmscan::frames::FRAME_SIZES.iter().map(|f| f.0).collect();
    let err = || format!("ratio: free, a film format ({}), W:H such as 3:2, or a number such as 1.5", names.join(", "));
    let (a, b) = if let Some(&(_, along, across, _)) = plenka_filmscan::frames::FRAME_SIZES.iter().find(|f| f.0.eq_ignore_ascii_case(t)) {
        (along, across)
    } else if let Some((w, h)) = t.split_once([':', 'x', 'X']) {
        (w.trim().parse().map_err(|_| err())?, h.trim().parse().map_err(|_| err())?)
    } else {
        (t.parse().map_err(|_| err())?, 1.0)
    };
    if !(a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0) {
        return Err(err());
    }
    let value = a.max(b) / a.min(b);
    if value > 10.0 {
        return Err("ratio: at most 10:1".into());
    }
    Ok(Ratio::Fixed { text: t.to_string(), value })
}

pub fn parse_first(s: &str) -> std::result::Result<FirstArg, String> {
    match s {
        "next" => Ok(FirstArg::Next),
        _ => s.parse().ok().filter(|n| (1..=crate::files::LAST_NUMBER).contains(n)).map(FirstArg::Number).ok_or_else(|| "--first is a frame number (1 or more) or `next`".into()),
    }
}

pub fn parse_preview_resolution(s: &str) -> std::result::Result<u32, String> {
    match s.parse::<u32>() {
        Ok(dpi) if dpi > 0 && dpi <= 800 && dpi % 100 == 0 => Ok(dpi),
        _ => Err("100, 200, ... 800 dpi".into()),
    }
}

pub fn parse_extra(s: &str) -> std::result::Result<Extra, String> {
    let (format, px) = s.split_once(':').ok_or("expected FORMAT:PX, e.g. jpeg:2048")?;
    let format = match format.to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => OutFormat::Jpeg,
        "tiff" | "tif" => OutFormat::Tiff,
        _ => return Err("the format of a reduced copy is jpeg or tiff".into()),
    };
    let long_edge: u32 = px.parse().map_err(|_| format!("{px}: not a number of pixels"))?;
    if long_edge < 16 {
        return Err("the long edge must be at least 16 px".into());
    }
    Ok(Extra { format, long_edge })
}

pub fn parse_depth(s: &str) -> std::result::Result<u8, String> {
    match s {
        "8" => Ok(8),
        "16" => Ok(16),
        _ => Err("depth must be 8 or 16".into()),
    }
}

pub fn parse_exposure(s: &str) -> std::result::Result<ExposureArg, String> {
    if s == "auto" {
        return Ok(ExposureArg(None));
    }
    match s.parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(ExposureArg(Some(v))),
        _ => Err("exposure must be auto or a number of stops".to_string()),
    }
}

/// A finite number for which `ok` holds, else `what` as the error.
fn checked<T: std::str::FromStr + Into<f64> + Copy>(s: &str, ok: fn(f64) -> bool, what: &str) -> std::result::Result<T, String> {
    match s.trim().parse::<T>() {
        Ok(v) if v.into().is_finite() && ok(v.into()) => Ok(v),
        Ok(v) if v.into().is_finite() => Err(what.to_string()),
        _ => Err(format!("not a number ({what})")),
    }
}

/// A file always written as a TIFF: another format's name is refused.
pub fn parse_tiff_path(s: &str) -> std::result::Result<std::path::PathBuf, String> {
    let p = std::path::PathBuf::from(s);
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        None | Some("tif" | "tiff") => Ok(p),
        _ => Err("this file is a TIFF: name it .tiff".into()),
    }
}

pub fn fraction_f32(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| (0.0..=1.0).contains(&v), "must be between 0 and 1")
}

pub fn unit_range_f32(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| (-1.0..=1.0).contains(&v), "must be between -1 and 1")
}

/// The contrast, as `tone::contrast_saturation` takes it.
pub fn contrast(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| plenka_filmscan::tone::CONTRAST.contains(&(v as f32)), "must be between -1.5 and 4")
}

/// The vignette's stops, as `tone::vignette` takes them.
pub fn vignette_stops(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| v.abs() <= plenka_filmscan::tone::VIGNETTE_MAX_STOPS as f64, "must be between -3 and 3 stops")
}

pub fn positive_f32(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| v > 0.0, "must be more than 0")
}

pub fn positive_f64(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| v > 0.0, "must be more than 0")
}

pub fn finite_f64(s: &str) -> std::result::Result<f64, String> {
    checked(s, |_| true, "must be a number")
}

/// `--angle`: degrees, -45 to 45 (beyond, `--rotate`'s quarter turns).
pub fn parse_angle(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| (-45.0..=45.0).contains(&v), "must be degrees from -45 to 45 (beyond, use --rotate)")
}

/// `--perspective`: none, auto, or V,H[,F].
pub fn parse_perspective(s: &str) -> std::result::Result<Perspective, String> {
    use plenka_filmscan::perspective::{FOCALS, MAX_TILT};
    if s.trim().eq_ignore_ascii_case("none") {
        return Ok(Perspective::None);
    }
    if s.trim().eq_ignore_ascii_case("auto") {
        return Ok(Perspective::Auto);
    }
    let parts: Vec<&str> = s.split(',').collect();
    let tilt = |s: &str| checked(s, |v: f64| v.abs() <= MAX_TILT, "each tilt must be degrees from -45 to 45");
    match parts[..] {
        [v, h] => Ok(Perspective::Tilt { vertical: tilt(v)?, horizontal: tilt(h)?, focal: None }),
        [v, h, f] => Ok(Perspective::Tilt { vertical: tilt(v)?, horizontal: tilt(h)?, focal: Some(checked(f, |v: f64| FOCALS.contains(&v), "the focal length must be 12 to 400 mm")?) }),
        _ => Err("expected none, auto, or V,H or V,H,F: degrees up, degrees right, focal length in mm".into()),
    }
}

/// `--stretch`: percent.
pub fn parse_stretch(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| plenka_filmscan::perspective::STRETCH.contains(&v), "must be a percentage from -50 to 100")
}

pub fn non_negative_f32(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| v >= 0.0, "must be 0 or more")
}

pub fn non_negative_f64(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| v >= 0.0, "must be 0 or more")
}

/// A radius on the film, µm: more would only be a slower blur of the whole.
pub fn radius_um(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| v > 0.0 && v <= 200.0, "must be more than 0, at most 200 (µm on the film)")
}

/// The scanner's blur, µm on the film.
pub fn blur_um(s: &str) -> std::result::Result<f32, String> {
    checked(s, |v| (0.0..=100.0).contains(&v), "must be from 0 to 100 (µm on the film)")
}

/// The size of a defect, mm on the film.
pub fn defect_mm(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| v > 0.0 && v <= 10.0, "must be more than 0, at most 10 (mm on the film)")
}

pub fn clip_percent(s: &str) -> std::result::Result<f64, String> {
    checked(s, |v| (0.0..50.0).contains(&v), "must be a percentage from 0 to under 50")
}

/// Comma-separated finite numbers.
fn numbers(s: &str) -> std::result::Result<Vec<f32>, String> {
    s.split(',')
        .map(|p| match p.trim().parse::<f32>() {
            Ok(v) if v.is_finite() => Ok(v),
            _ => Err(format!("{p:?} is not a number")),
        })
        .collect()
}

pub fn parse_rgb(s: &str) -> std::result::Result<[f32; 3], String> {
    <[f32; 3]>::try_from(numbers(s)?).map_err(|_| "expected r,g,b".to_string())
}

/// `--balance-shadows`, `--balance-highlights`: a balance that keeps the
/// tones in their order.
pub fn parse_tint(s: &str) -> std::result::Result<[f32; 3], String> {
    let most = plenka_filmscan::negative::MOST_TINT;
    let v = parse_rgb(s)?;
    if v.iter().all(|b| b.abs() <= most) { Ok(v) } else { Err(format!("expected r,g,b in stops, from -{most} to {most}")) }
}

/// `--black`: transmissions the opaque holder reads, well under 1.
pub fn parse_black(s: &str) -> std::result::Result<[f32; 3], String> {
    let v = parse_rgb(s)?;
    if v.iter().all(|b| (0.0..0.5).contains(b)) { Ok(v) } else { Err("black levels must be from 0 to under 0.5".into()) }
}

pub fn parse_base(s: &str) -> std::result::Result<BaseArg, String> {
    let v = numbers(s)?;
    if v.len() != 1 && v.len() != 3 {
        return Err("expected one value (gray) or r,g,b (color)".into());
    }
    if v.iter().any(|b| *b <= 0.0 || *b > 1.0) {
        return Err("film base transmission must be above 0 and at most 1".into());
    }
    Ok(BaseArg(v))
}

/// `--black-point`, `--white-point`: auto, or densities above the base
/// (0 to 4), one or r,g,b.
pub fn parse_point(s: &str) -> std::result::Result<PointArg, String> {
    if s.trim() == "auto" {
        return Ok(PointArg(None));
    }
    let v = numbers(s)?;
    if v.len() != 1 && v.len() != 3 {
        return Err("expected auto, one density or r,g,b".into());
    }
    if v.iter().any(|d| !(0.0..=4.0).contains(d)) {
        return Err("densities above the base go from 0 to 4".into());
    }
    Ok(PointArg(Some(v)))
}

/// `--curve`: x:y points, or none.
pub fn parse_curve(s: &str) -> std::result::Result<plenka_filmscan::curve::Curve, String> {
    plenka_filmscan::curve::Curve::parse(s)
}

/// `--toning`: a toner, or the tints of the shadows and the highlights.
pub fn parse_toning(s: &str) -> std::result::Result<plenka_filmscan::toning::Toning, String> {
    plenka_filmscan::toning::Toning::parse(s)
}

/// `--zone`: a mask.
pub fn parse_zone(s: &str) -> std::result::Result<plenka_filmscan::zone::Zone, String> {
    plenka_filmscan::zone::Zone::parse(s)
}

/// `--retouch`: a stroke of the stamp.
pub fn parse_stamp(s: &str) -> std::result::Result<plenka_filmscan::retouch::Stamp, String> {
    plenka_filmscan::retouch::Stamp::parse(s)
}

pub fn parse_rotate_entry(s: &str) -> std::result::Result<RotateEntry, String> {
    match s.split_once('=') {
        Some((n, r)) => {
            let n: u32 = n.trim().parse().ok().filter(|&n| n >= 1).ok_or_else(|| format!("{s}: N=angle needs a frame number N (1 or more)"))?;
            Ok(RotateEntry::Frame(n, parse_rotation(r.trim())?))
        }
        None => parse_rotation(s).map(RotateEntry::At),
    }
}

pub fn parse_rotation(s: &str) -> std::result::Result<Rotate, String> {
    match s {
        "auto" => Ok(Rotate::Auto),
        _ => match s.parse::<u16>() {
            Ok(r @ (0 | 90 | 180 | 270)) => Ok(Rotate::Angle(r)),
            _ => Err("rotation must be 0, 90, 180, 270 or auto".into()),
        },
    }
}

/// `--area left,top,width,height` in mm: a position on the source and a
/// size that is not empty.
pub fn parse_area(s: &str) -> std::result::Result<AreaMm, String> {
    let v: Vec<f64> = s.split(',').map(finite_f64).collect::<std::result::Result<_, _>>()
        .map_err(|_| "expected left,top,width,height in mm".to_string())?;
    match v[..] {
        [l, t, w, h] if l >= 0.0 && t >= 0.0 && w > 0.0 && h > 0.0 => Ok((l, t, w, h)),
        [_, _, _, _] => Err("left and top must be 0 or more, width and height more than 0".into()),
        _ => Err("expected left,top,width,height in mm".into()),
    }
}

/// `--focus` in mm, within what `ESC p` accepts.
pub fn parse_focus(s: &str) -> std::result::Result<f64, String> {
    use plenka_drivers::esci::job::FOCUS_RANGE_MM as RANGE;
    checked(s, |v| (RANGE.0..=RANGE.1).contains(&v), &format!("focus must be from {} to {} mm", RANGE.0, RANGE.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_parsers() {
        assert_eq!(parse_extra("JPG:2048"), Ok(Extra { format: OutFormat::Jpeg, long_edge: 2048 }));
        assert_eq!(parse_extra("tif:16"), Ok(Extra { format: OutFormat::Tiff, long_edge: 16 }));
        for bad in ["jpeg", "dng:1024", "jpeg:15", "jpeg:-3", "jpeg:"] {
            assert!(parse_extra(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_preview_resolution("100"), Ok(100));
        for bad in ["0", "50", "900", "x"] {
            assert!(parse_preview_resolution(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_first("next"), Ok(FirstArg::Next));
        assert_eq!(parse_first("7"), Ok(FirstArg::Number(7)));
        assert!(parse_first("0").is_err() && parse_first("-1").is_err());
        assert_eq!(parse_depth("16"), Ok(16));
        assert!(parse_depth("12").is_err());
        assert_eq!(parse_area(" 1, 2,3 ,4"), Ok((1.0, 2.0, 3.0, 4.0)));
        assert!(matches!(parse_exposure("auto"), Ok(ExposureArg(None))));
        assert!(matches!(parse_exposure("-1.5"), Ok(ExposureArg(Some(v))) if v == -1.5));
    }

    #[test]
    fn points_and_curves() {
        assert_eq!(parse_point("auto"), Ok(PointArg(None)));
        assert_eq!(parse_point("1.2"), Ok(PointArg(Some(vec![1.2]))));
        assert_eq!(parse_point("0.1,0.2,0.3"), Ok(PointArg(Some(vec![0.1, 0.2, 0.3]))));
        assert!(parse_point("0.1,0.2").is_err() && parse_point("-1").is_err() && parse_point("x").is_err());
        assert_eq!(parse_curve("0.5:0.6").unwrap().text(), "0:0,0.5:0.6,1:1");
        assert!(parse_curve("none").unwrap().is_identity());
        assert_eq!(parse_curve("matte").unwrap().text(), "0:0.08,0.25:0.27,0.75:0.76,1:0.96");
    }

    #[test]
    fn ratios() {
        let v = |s: &str| parse_ratio(s).unwrap().value();
        assert_eq!(parse_ratio("free"), Ok(Ratio::Free));
        assert_eq!(parse_ratio("None"), Ok(Ratio::Free));
        assert_eq!(v("3:2"), Some(1.5));
        assert_eq!(v("2:3"), Some(1.5));
        assert_eq!(v("1.5"), Some(1.5));
        assert_eq!(v("2.35:1"), Some(2.35));
        assert_eq!(v("6x6"), Some(1.0));
        assert_eq!(v("6x7"), Some(69.5 / 56.0));
        assert_eq!(v("645"), Some(56.0 / 41.5));
        assert_eq!(v("4X5"), Some(120.0 / 95.0));
        assert_eq!(v("60x45"), Some(60.0 / 45.0));
        assert_eq!(parse_ratio(" 7:5 "), Ok(Ratio::Fixed { text: "7:5".into(), value: 1.4 }));
        for bad in ["", "0:2", "-3:2", "3:", "x", "11:1", "inf:1", "6x"] {
            assert!(parse_ratio(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn shell_words() {
        assert!(radius_um("200").is_ok() && radius_um("201").is_err() && radius_um("0").is_err() && radius_um("inf").is_err());
        assert!(blur_um("0").is_ok() && blur_um("1e6").is_err() && defect_mm("10").is_ok() && defect_mm("1e9").is_err());
        assert_eq!(shell_quote("roll-01.tiff"), "roll-01.tiff");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("my roll"), "'my roll'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }
}
