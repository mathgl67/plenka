// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The left column: its steps, whose settings each one shows, the bar over
//! them all.

use super::*;
use crate::app::views::Tool;

const ALL: [Step; 10] = [Step::Scan, Step::Sheet, Step::Frame, Step::Tool(Tool::Crop), Step::Tool(Tool::Masks), Step::Tool(Tool::Retouch), Step::Tool(Tool::Print), Step::Tool(Tool::Ring), Step::Information, Step::Export];

/// The buttons of the column that are lit.
fn lit(h: &Harness<'_, App>) -> Vec<String> {
    h.get_all(By::new().role(Role::Button)).filter(|n| n.rect().right() < 76.0 && n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)).filter_map(|n| n.accesskit_node().label()).collect()
}

/// From any step to any other: the one gone to is the only one lit, and says
/// whose what it shows is.
#[test]
fn one_step_at_a_time() {
    let d = synthetic_roll("steps", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    for from in ALL {
        for to in ALL {
            if from == to {
                continue;
            }
            h.state_mut().select(1);
            go(&mut h, from);
            go(&mut h, to);
            assert_eq!((h.state().step(), lit(&h)), (to, vec![to.name().to_string()]), "from {from:?}");
            let scope = match to {
                Step::Scan => None,
                // The frame selected, at every step; Export lets it go.
                Step::Export => Some("The whole roll"),
                Step::Sheet | Step::Information if from == Step::Export => Some("The whole roll"),
                _ => Some("Frame 2 alone"),
            };
            if let Some(scope) = scope {
                h.get_by_label(scope);
            }
            assert!(to != Step::Scan || h.query_by_label("Whole roll").is_none());
            assert_eq!(h.state().panel.target == Target::Frame, h.state().selected.is_some(), "{from:?} {to:?}");
        }
    }
    settle(&mut h);
}

/// A tool's button again puts it down, the frame still large; a tool from the
/// sheet opens the frame selected.
#[test]
fn a_tool_from_the_column() {
    let d = synthetic_roll("step-tools", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    for tool in [Tool::Crop, Tool::Masks, Tool::Retouch, Tool::Print, Tool::Ring] {
        go(&mut h, Step::Sheet);
        h.state_mut().select(2);
        go(&mut h, Step::Tool(tool));
        assert_eq!((h.state().step(), h.state().view.open, h.state().selected), (Step::Tool(tool), true, Some(2)));
        go(&mut h, Step::Tool(tool));
        assert_eq!((h.state().step(), h.state().view.open), (Step::Frame, true), "{tool:?}");
    }
    settle(&mut h);
}

/// Without a roll, nothing to go to but the Scan screen, its first step alone.
#[test]
fn the_steps_without_a_roll() {
    let mut h = Harness::builder().with_size(egui::vec2(960.0, 600.0)).build_eframe(|cc| App::new(cc, None));
    h.run_steps(2);
    assert!(h.query_by_label("Preview").is_none());
    for s in ALL {
        let can = s == Step::Scan;
        assert_eq!(h.state().can_go(s), can, "{s:?}");
        assert_eq!(h.get(By::new().role(Role::Button).label(s.name())).accesskit_node().is_disabled(), !can, "{s:?}");
        let before = h.state().step();
        go(&mut h, s);
        assert_eq!(h.state().step(), if can { s } else { before });
    }
}

/// Export after one frame looked at is the whole roll's; after several
/// selected together, theirs.
#[test]
fn export_is_the_roll_s_after_a_frame() {
    let d = synthetic_roll("step-export", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    go(&mut h, Step::Frame);
    go(&mut h, Step::Export);
    assert!(h.state().selection().is_empty());
    h.get_by_label(&keys("Export 4 frames: tiff (Ctrl+E)"));
    h.state_mut().select(1);
    h.state_mut().extend_to(2);
    go(&mut h, Step::Sheet);
    go(&mut h, Step::Export);
    h.get_by_label("Frames 2, 3");
    h.get_by_label(&keys("Export the 2 selected frames: tiff (Ctrl+E)"));
    // The contact sheet is the roll's: said, not made.
    h.get_by_label("Contact sheet (PDF)").click();
    h.run_steps(3);
    h.get_by_label("Left as it is: only an export of the whole roll makes it");
    h.get_by_label("Whole roll").click();
    h.run_steps(3);
    assert!(h.query_by_label("Left as it is: only an export of the whole roll makes it").is_none());
}

/// Info: under each frame what is noted of it; the form is the roll's, or
/// that of the frames selected, never both.
#[test]
fn the_information_step() {
    let d = synthetic_roll("step-info", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1200.0));
    settle(&mut h);
    let tile = |h: &Harness<'_, App>| h.get_by_label("r-02.tiff").rect().height();
    let plain = tile(&h);
    go(&mut h, Step::Information);
    assert!(tile(&h) > plain, "room for the caption");
    let count = |h: &Harness<'_, App>, label: &str| h.query_all(By::new().label(label)).count();
    assert_eq!((count(&h, "Number"), count(&h, "Aperture")), (1, 0));
    h.state_mut().select(1);
    h.run_steps(3);
    assert_eq!((count(&h, "Number"), count(&h, "Aperture")), (0, 1));
    // The keys of the settings do nothing here.
    let before = h.state().settings.roll.clone();
    h.key_press(egui::Key::PageUp);
    h.run_steps(3);
    assert!(h.state().settings.roll == before && h.state().settings.frames.is_empty());
    // A frame large in passing: still at this step, then back to every frame.
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!((h.state().step(), h.state().view.open), (Step::Information, true));
    h.get_by_label("All the frames").click();
    h.run_steps(3);
    assert_eq!((h.state().step(), h.state().view.open), (Step::Information, false));
    settle(&mut h);
}

/// The whole column fits the smallest window, in both languages, and the bar
/// keeps its height from step to step, whatever the work says.
#[test]
fn the_column_and_the_bar_in_small_windows() {
    for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Fr] {
        for width in [960.0, 1400.0] {
            let d = synthetic_roll("step-small", 3);
            let mut h = harness_sized(d.clone(), false, egui::vec2(width, 600.0));
            settle(&mut h);
            crate::i18n::set(lang);
            h.run_steps(3);
            let top = |h: &Harness<'_, App>| h.get(By::new().role(Role::Button).label(Step::Sheet.name())).rect().top();
            let at = top(&h);
            let foot = h.get_by_label("?").rect().top();
            for s in ALL {
                h.state_mut().select(1);
                go(&mut h, s);
                assert_eq!(top(&h), at, "{lang:?} {width} {s:?}");
                let r = h.get(By::new().role(Role::Button).label(s.name())).rect();
                assert!(r.left() >= 0.0 && r.right() <= 76.0 && r.bottom() <= foot, "{lang:?} {s:?}: {r:?}");
            }
            // The most it can say: measuring, stoppable, over a failed export.
            go(&mut h, Step::Frame);
            h.state_mut().export = Some(Export { cancel: Default::default(), scans: Vec::new(), pass: Pass::Render, at: 1, count: 3, made: Default::default(), done: Some(Err("no".into())) });
            h.run_steps(2);
            assert_eq!(top(&h), at, "{lang:?} {width}, export failed");
            let ctx = h.ctx.clone();
            h.state_mut().recompute(&ctx);
            h.step();
            assert_eq!(top(&h), at, "{lang:?} {width}, measuring");
            crate::i18n::set(crate::i18n::Lang::En);
            settle(&mut h);
        }
    }
}

/// A roll's long name keeps its beginning and its end in the bar.
#[test]
fn a_long_name_shortened() {
    let short = super::super::shortened;
    assert_eq!(short("2026-020"), "2026-020");
    assert_eq!(short("exactly-twenty-four-lett"), "exactly-twenty-four-lett");
    let long = short("2026-020 Été à Çatalhöyük, Portra 400");
    assert_eq!(long.chars().count(), 24);
    assert!(long.starts_with("2026-020 ") && long.contains('…') && long.ends_with("400"), "{long}");
}
