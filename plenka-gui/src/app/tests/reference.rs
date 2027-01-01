// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A frame set by eye stays as it was while the roll grows.

use super::*;
use plenka_roll::settings_file::{REFERENCE, UNCOUNTED};

/// Frames `from..` of the roll in `d` put aside, to be "scanned" later.
fn aside(d: &Path, from: u32, to: u32) {
    for k in from..=to {
        std::fs::rename(d.join(format!("r-{k:02}.tiff")), d.join(format!("{k}.bin"))).unwrap();
    }
}

fn scan(h: &mut Harness<'_, App>, d: &Path, k: u32) {
    let path = d.join(format!("r-{k:02}.tiff"));
    std::fs::rename(d.join(format!("{k}.bin")), &path).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().scanned(&ctx, Scanned { path, first: false, dir: d.to_path_buf(), black: None, frame_size: None, slide: false, batch: None, imported: None, warning: None });
    settle(h);
}

fn set(h: &mut Harness<'_, App>, i: usize, key: &str, v: Option<f64>) {
    let n = h.state().frames[i].number;
    h.state_mut().set(Some(n), key, v.map(toml::Value::Float));
    h.state_mut().setting_changed(key, Some(i));
    settle(h);
}

fn pixels(h: &Harness<'_, App>, i: usize) -> Vec<egui::Color32> {
    h.state().frames[i].image.as_ref().unwrap().pixels().to_vec()
}

fn kept(h: &Harness<'_, App>, n: u32) -> Option<String> {
    h.state().settings.frames.get(&n)?.get(REFERENCE)?.as_str().map(String::from)
}

/// The farthest two pictures are, in levels of 255.
fn farthest(a: &[egui::Color32], b: &[egui::Color32]) -> u8 {
    a.iter().zip(b).flat_map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c])).collect::<Vec<_>>()).max().unwrap()
}

/// How far they are on average, in levels.
fn mean_off(a: &[egui::Color32], b: &[egui::Color32]) -> f64 {
    let sum: u64 = a.iter().zip(b).map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c]) as u64).sum::<u64>()).sum();
    sum as f64 / (3 * a.len()) as f64
}

/// Frame 1 set, the frames after it scanned: it does not move, frame 2, not
/// set, does; undo and redo, before and after, neither. The file has it, and
/// opened again shows the same.
#[test]
fn a_frame_set_stays_while_the_roll_grows() {
    for bw in [true, false] {
        let d = if bw { bw_roll("keep-bw", 5) } else { synthetic_roll("keep", 5) };
        aside(&d, 3, 5);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        // The place of the picture keeps nothing.
        set(&mut h, 0, "sharpen", Some(0.2));
        assert_eq!(kept(&h, 1), None);
        let plain = pixels(&h, 0);
        set(&mut h, 0, "contrast", Some(0.2));
        let reference = kept(&h, 1).expect("kept with its contrast");
        assert!(h.state().work.apart.is_empty(), "nothing moved yet");
        h.state_mut().save();
        set(&mut h, 0, "contrast", Some(0.3));
        let (one, two) = (pixels(&h, 0), pixels(&h, 1));
        h.state_mut().save();
        for k in 3..=5 {
            scan(&mut h, &d, k);
        }
        assert!(pixels(&h, 0) == one, "bw {bw}: frame 1 moved");
        assert!(pixels(&h, 1) != two && pixels(&h, 0) != plain);
        assert_eq!(kept(&h, 1).as_ref(), Some(&reference));
        assert!(h.state().work.apart.contains_key(&0), "told that the roll moved");
        // Back to the contrast before, on the same analysis; and forth.
        let ctx = h.ctx.clone();
        h.state_mut().undo(&ctx);
        settle(&mut h);
        assert_eq!(kept(&h, 1).as_ref(), Some(&reference));
        h.state_mut().redo(&ctx);
        settle(&mut h);
        assert!(pixels(&h, 0) == one);
        // From its file, all scans there.
        h.state_mut().save();
        let mut again = harness(d.clone(), false);
        settle(&mut again);
        assert!(pixels(&again, 0) == one, "bw {bw}: opened again");
        // Its last setting of tone goes: the roll's again.
        set(&mut h, 0, "contrast", None);
        assert_eq!(kept(&h, 1), None);
        assert!(h.state().work.apart.is_empty());
    }
}

/// Brought to the roll as it is: the look kept (exact in black and white but
/// for the rounding), or the settings; a step for undo each.
#[test]
fn a_frame_is_brought_to_the_roll() {
    for bw in [true, false] {
        let d = if bw { bw_roll("bring-bw", 5) } else { synthetic_roll("bring", 5) };
        aside(&d, 3, 5);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        set(&mut h, 0, "contrast", Some(0.2));
        let (one, reference) = (pixels(&h, 0), kept(&h, 1));
        for k in 3..=5 {
            scan(&mut h, &d, k);
        }
        h.state_mut().bring_to_roll(&[0], true);
        settle(&mut h);
        assert!(h.state().work.apart.is_empty() && kept(&h, 1) != reference);
        let looked = pixels(&h, 0);
        assert!(!bw || farthest(&looked, &one) <= 1, "{} levels", farthest(&looked, &one));
        assert_eq!(h.state().settings.frames[&1].contains_key("white-point"), bw);
        let ctx = h.ctx.clone();
        h.state_mut().undo(&ctx);
        settle(&mut h);
        assert!(pixels(&h, 0) == one && kept(&h, 1) == reference);
        h.state_mut().bring_to_roll(&[0], false);
        settle(&mut h);
        assert!(pixels(&h, 0) != one && kept(&h, 1) != reference);
        // In color, near on the whole picture.
        let (look, values) = (mean_off(&looked, &one), mean_off(&pixels(&h, 0), &one));
        println!("bw {bw}: look {look}, values {values}, farthest {}", farthest(&looked, &one));
        assert!(look < 3.0 && look < values / 4.0, "bw {bw}: {look} {values}");
        assert_eq!(h.state().settings.frames[&1].len(), 2, "its contrast, its reference");
        h.state_mut().undo(&ctx);
        settle(&mut h);
        assert!(pixels(&h, 0) == one);
        h.state_mut().redo(&ctx);
        settle(&mut h);
        assert!(pixels(&h, 0) != one);
    }
}

/// A roll set with an earlier plenka, without references: its frames keep
/// theirs when one is scanned, or deleted, and undo does not lose it.
#[test]
fn a_roll_set_before_keeps_its_frames() {
    let d = bw_roll("keep-old", 4);
    aside(&d, 4, 4);
    std::fs::write(d.join(FILE_NAME), "crop = \"none\"\nrotate = \"0\"\n[frames.1]\ncontrast = 0.3\n").unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let one = pixels(&h, 0);
    // Opening writes nothing.
    assert!(kept(&h, 1).is_none() && !std::fs::read_to_string(d.join(FILE_NAME)).unwrap().contains(REFERENCE));
    set(&mut h, 1, "contrast", Some(0.1));
    h.state_mut().save();
    let steps = h.state().saving.undo.len();
    scan(&mut h, &d, 4);
    assert!(kept(&h, 1).is_some() && pixels(&h, 0) == one);
    h.state_mut().save();
    assert_eq!(h.state().saving.undo.len(), steps, "no step of its own");
    // Undoing frame 2's leaves frame 1 as it is.
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    settle(&mut h);
    assert!(kept(&h, 1).is_some() && kept(&h, 2).is_none() && pixels(&h, 0) == one);
    h.state_mut().delete_frames(&[3]);
    settle(&mut h);
    assert!(pixels(&h, 0) == one);
}

/// The roll's analysis asked otherwise moves every frame; those set keep the
/// new one. Undone, all is as before.
#[test]
fn the_roll_analysed_otherwise_moves_every_frame() {
    let d = synthetic_roll("keep-gamma", 4);
    aside(&d, 4, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    set(&mut h, 0, "contrast", Some(0.2));
    h.state_mut().save();
    let (one, reference) = (pixels(&h, 0), kept(&h, 1));
    let steps = h.state().saving.undo.len();
    h.state_mut().set(None, "film-gamma", Some(toml::Value::Float(0.8)));
    h.state_mut().setting_changed("film-gamma", None);
    settle(&mut h);
    // One step, whether the analysis came before it was saved or after.
    h.state_mut().save();
    assert_eq!(h.state().saving.undo.len(), steps + 1);
    let other = pixels(&h, 0);
    assert!(other != one && kept(&h, 1).is_some() && kept(&h, 1) != reference);
    scan(&mut h, &d, 4);
    assert!(pixels(&h, 0) == other);
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    settle(&mut h);
    assert!(pixels(&h, 0) == one && kept(&h, 1) == reference);
}

/// Copied in the roll, the settings bring the analysis with them; from
/// another film, they do not.
#[test]
fn a_reference_is_copied_in_its_roll() {
    let d = synthetic_roll("keep-copy", 4);
    aside(&d, 3, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    set(&mut h, 0, "contrast", Some(0.2));
    scan(&mut h, &d, 3);
    scan(&mut h, &d, 4);
    let ctx = h.ctx.clone();
    h.state_mut().copy_frame(&ctx, 0);
    let text = h.state().frame_settings_text(0);
    h.state_mut().paste_frame_settings(1, &text).unwrap();
    assert!(kept(&h, 2).is_some() && kept(&h, 2) == kept(&h, 1));
    // Another film's, whatever was copied here last.
    h.state_mut().paste_frame_settings(2, &text.replace("exposure=", "exposure=0")).unwrap();
    let now = h.state().reference_now(2).unwrap();
    assert_eq!(kept(&h, 3).as_deref(), now.as_str(), "this roll's, as it is now");
    assert_ne!(kept(&h, 3), kept(&h, 1));
    settle(&mut h);
}

/// Picked for the roll on a frame that keeps an older analysis, a point is
/// the roll's.
#[test]
fn a_point_picked_for_the_roll_is_the_roll_s() {
    let d = synthetic_roll("keep-pick", 4);
    // A film base of its own in frame 3 and 4: the roll's moves.
    aside(&d, 2, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    set(&mut h, 0, "contrast", Some(0.2));
    for k in 2..=4 {
        scan(&mut h, &d, k);
    }
    let a = h.state();
    let (orient, at) = (a.frames[0].orient, (0.5, 0.5));
    let an = a.work.analysis.as_ref().unwrap();
    assert_ne!(an.of_roll(0).bases, an.of_frame(0).bases, "the test needs another base");
    let [own, roll] = [false, true].map(|of_roll| a.densities_at(0, orient, at, of_roll).unwrap());
    for c in 0..3 {
        let moved = (an.of_roll(0).bases[c] / an.of_frame(0).bases[c]).log10();
        assert!((roll[c] - own[c] - moved).abs() < 1e-4);
    }
}

/// A frame left out of the analysis: the others not set move, it is told, and
/// counted again.
#[test]
fn a_frame_is_left_out_of_the_roll() {
    let d = bw_roll("uncounted", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    set(&mut h, 0, "contrast", Some(0.2));
    let (one, two) = (pixels(&h, 0), pixels(&h, 1));
    h.state_mut().count_frames(&[2]);
    settle(&mut h);
    assert!(h.state().uncounted(2) && h.state().settings.frames[&3].contains_key(UNCOUNTED));
    assert!(pixels(&h, 0) == one && pixels(&h, 1) != two);
    assert!(h.state().set_apart(2).is_empty());
    h.state_mut().count_frames(&[2]);
    settle(&mut h);
    assert!(!h.state().uncounted(2) && pixels(&h, 1) == two);
}

/// Set while the roll's exposure was given by hand, which is then automatic
/// again: the frame keeps the automatic one too.
#[test]
fn a_frame_keeps_the_exposure_made_automatic() {
    let d = bw_roll("keep-exposure", 4);
    aside(&d, 3, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let roll = |h: &mut Harness<'_, App>, v: Option<f64>| {
        h.state_mut().set(None, "exposure", v.map(toml::Value::Float));
        h.state_mut().setting_changed("exposure", None);
        settle(h);
    };
    roll(&mut h, Some(1.0));
    set(&mut h, 0, "contrast", Some(0.2));
    let by_hand = pixels(&h, 0);
    roll(&mut h, None);
    let one = pixels(&h, 0);
    assert!(one != by_hand, "the roll's settings still reach it");
    scan(&mut h, &d, 3);
    scan(&mut h, &d, 4);
    assert!(pixels(&h, 0) == one, "moved with the roll");
    // By hand again: the roll's.
    roll(&mut h, Some(1.0));
    assert!(pixels(&h, 0) == by_hand || h.state().work.apart.contains_key(&0));
}

/// A frame set before it is measured keeps the first analysis it is in, not
/// the one that was under way without it.
#[test]
fn a_frame_set_before_it_is_measured() {
    let d = bw_roll("keep-early", 4);
    aside(&d, 3, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let path = d.join("r-03.tiff");
    std::fs::rename(d.join("3.bin"), &path).unwrap();
    let ctx = h.ctx.clone();
    let a = h.state_mut();
    a.scanned(&ctx, Scanned { path: path.clone(), first: false, dir: d.to_path_buf(), black: None, frame_size: None, slide: false, batch: None, imported: None, warning: None });
    a.set(Some(3), "contrast", Some(toml::Value::Float(0.2)));
    a.setting_changed("contrast", Some(2));
    assert!(a.work.to_keep.contains(&path));
    // The roll's analysis of before, come late.
    a.analysis_came();
    assert!(a.work.to_keep.contains(&path), "forgotten");
    settle(&mut h);
    assert!(kept(&h, 3).is_some() && h.state().work.to_keep.is_empty());
    let three = pixels(&h, 2);
    scan(&mut h, &d, 4);
    assert!(pixels(&h, 2) == three);
}

/// A contrast given to several frames at once: each keeps the analysis.
#[test]
fn frames_set_together_are_kept_together() {
    let d = bw_roll("keep-several", 4);
    aside(&d, 4, 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().extend_to(1);
    h.run_steps(2);
    h.state_mut().nudge("contrast", 2.0);
    settle(&mut h);
    assert!(kept(&h, 1).is_some() && kept(&h, 2).is_some() && kept(&h, 3).is_none());
    let before = [0, 1, 2].map(|i| pixels(&h, i));
    scan(&mut h, &d, 4);
    assert_eq!([0, 1, 2].map(|i| pixels(&h, i) == before[i]), [true, true, false]);
    // Found by the Select menu, then brought to the roll together.
    h.state_mut().select_marked(crate::app::selection::Marked::Apart);
    assert_eq!(h.state().selection(), [0, 1]);
    h.state_mut().bring_to_roll(&[0, 1, 2], true);
    settle(&mut h);
    assert!(h.state().work.apart.is_empty());
    assert!([0, 1].iter().all(|&i| farthest(&pixels(&h, i), &before[i]) <= 1));
}

/// A long history of steps: a frame coming does not hold the interface.
#[test]
#[ignore]
fn time_to_keep_a_long_history() {
    let d = bw_roll("keep-long", 36);
    let own: String = (1..=36).map(|n| format!("[frames.{n}]\ncontrast = 0.3\nexposure = 0.5\n")).collect();
    std::fs::write(d.join(FILE_NAME), own).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    for k in 0..200 {
        h.state_mut().set(None, "clarity", Some(toml::Value::Float(k as f64 / 200.0)));
        h.state_mut().save();
    }
    let t = std::time::Instant::now();
    h.state_mut().keep_all();
    println!("kept in {:?}", t.elapsed());
    let t = std::time::Instant::now();
    h.state_mut().analysis_came();
    println!("compared in {:?}", t.elapsed());
}

/// A frame that stayed is brought to the roll by its tile's menu, or by its line in the panel.
#[test]
fn brought_to_the_roll_from_the_menus() {
    let d = bw_roll("bring-menus", 5);
    aside(&d, 3, 5);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    set(&mut h, 0, "contrast", Some(0.2));
    for k in 3..=5 {
        scan(&mut h, &d, k);
    }
    let one = pixels(&h, 0);
    assert!(h.state().work.apart.contains_key(&0));
    h.get_by_label("r-01.tiff").click_secondary();
    h.run_steps(3);
    h.get_by_label_contains("Bring to the roll as it is now").click();
    h.run_steps(3);
    h.get_by_label("Keep its look").click();
    h.run_steps(3);
    settle(&mut h);
    assert!(h.state().work.apart.is_empty() && farthest(&pixels(&h, 0), &one) <= 1);
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    settle(&mut h);
    assert!(h.state().work.apart.contains_key(&0));
    h.state_mut().select(0);
    go(&mut h, Step::Frame);
    let words = h.state().apart_words(0).expect("told in the panel");
    h.get_all_by_label(&words).last().unwrap().click();
    h.run_steps(3);
    h.get_by_label("Keep its settings").click();
    h.run_steps(3);
    settle(&mut h);
    assert!(h.state().work.apart.is_empty() && pixels(&h, 0) != one);
}
