// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The raw scans protected, checked and repaired, from the window.

use super::*;
use crate::app::quit::Quit;
use crate::work::{ParityJob, AMOUNTS};
use plenka_roll::parity::{Outcome, Standing};

fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// The window, opened by the roll's menu.
fn open_window(h: &mut Harness<'_, App>, d: &Path) {
    let name = d.file_name().unwrap().to_string_lossy().into_owned();
    h.get(By::new().role(Role::Button).label(&name)).click();
    h.run_steps(2);
    click(h, "Protect the scans…");
    assert!(h.state().protection.open);
}

fn done(h: &mut Harness<'_, App>) {
    wait(h, "the protection", |a| !a.protection.busy() && a.protection.looked());
    h.run_steps(3);
}

fn damage(path: &Path) {
    let mut b = std::fs::read(path).unwrap();
    let n = b.len() / 2;
    b[n] ^= 1;
    std::fs::write(path, b).unwrap();
}

#[test]
fn a_roll_protected_damaged_and_repaired() {
    let d = synthetic_roll("protect", 3);
    let whole = |n: u32| std::fs::read(d.join(format!("r-{n:02}.tiff"))).unwrap();
    let before: Vec<_> = (1..=3).map(whole).collect();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    assert_eq!(h.state().protection.standing, Some(Standing::Unprotected));
    open_window(&mut h, &d);
    h.get_by_label("Not protected");
    // Before the disk says so, it is not said, and nothing begins.
    let known = h.state_mut().protection.standing.take();
    h.run_steps(2);
    assert!(h.query_by_label("Not protected").is_none());
    h.get_by_label("Looking at the scans…");
    assert!(h.get_by_label("Protect").accesskit_node().is_disabled());
    h.state_mut().protection.standing = known;
    h.run_steps(2);
    // Three frames: 10% is less than one, there is nothing to choose.
    assert!(h.query_by_label("A whole frame").is_none());
    h.get_by_label_contains("enough for 1 frame lost whole");
    click(&mut h, "Protect");
    done(&mut h);
    h.get_by_label_contains("(just now)");
    assert_eq!(h.state().protection.standing, Some(Standing::Current));
    h.get_by_label("Protected: 3 files");
    click(&mut h, "Check");
    done(&mut h);
    h.get_by_label("All intact: 3 files");
    assert!(h.query_by_label("Repair").is_none());
    // A scan damaged, another lost.
    damage(&d.join("r-01.tiff"));
    std::fs::remove_file(d.join("r-03.tiff")).unwrap();
    damage(&d.join("r-02.tiff"));
    click(&mut h, "Check");
    done(&mut h);
    h.get_by_label("r-03.tiff: missing");
    assert!(h.query_by_label("Repair").is_none(), "more than a frame is lost");
    std::fs::write(d.join("r-02.tiff"), &before[1]).unwrap();
    std::fs::write(d.join("r-01.tiff"), &before[0]).unwrap();
    click(&mut h, "Check");
    done(&mut h);
    h.get_by_label("Damaged or missing: 1 file; they can be repaired");
    click(&mut h, "Repair");
    done(&mut h);
    h.get_by_label("Repaired: 1 file");
    assert!((1..=3).map(whole).eq(before));
    // The roll is measured again, with it.
    settle(&mut h);
    done(&mut h);
    assert!(h.state().frames.len() == 3 && h.state().errors.is_empty());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().protection.open);
}

#[test]
fn scans_changed_are_protected_only_when_said_so() {
    let d = synthetic_roll("protect-changed", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    let ctx = h.ctx.clone();
    open_window(&mut h, &d);
    click(&mut h, "Protect");
    done(&mut h);
    damage(&d.join("r-02.tiff"));
    click(&mut h, "Protect again");
    done(&mut h);
    assert!(matches!(&h.state().protection.outcome, Some(Ok(Outcome::Refused(_)))));
    // The question's first answer loses nothing.
    click(&mut h, "I changed them myself…");
    assert!(h.state().protection.accepting);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(!h.state().protection.accepting && !h.state().protection.busy() && h.state().protection.open);
    click(&mut h, "I changed them myself…");
    click(&mut h, "Protect them as they are");
    done(&mut h);
    h.get_by_label("Protected: 3 files");
    // The window closed, good news is said, bad news opens it.
    h.state_mut().protection.open = false;
    h.state_mut().start_protection(&ctx, ParityJob::Check);
    assert!(h.state().files_busy());
    done(&mut h);
    assert!(!h.state().protection.open && h.state().toast.as_ref().unwrap().0 == "All intact: 3 files");
    damage(&d.join("r-02.tiff"));
    h.state_mut().start_protection(&ctx, ParityJob::Check);
    done(&mut h);
    assert!(h.state().protection.open);
}

#[test]
fn a_roll_that_changed_is_to_be_protected_again() {
    let d = synthetic_roll("protect-stale", 3);
    plenka_roll::parity::protect_roll(&d, plenka_roll::parity::Amount::Percent(10), None, &plenka_roll::progress::Stderr).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    assert!(h.query_by_label("Protection out of date").is_none());
    h.state_mut().delete_frames(&[1]);
    settle(&mut h);
    done(&mut h);
    assert_eq!(h.state().protection.standing, Some(Standing::Stale { new: 0, gone: 1 }));
    click(&mut h, "Protection out of date");
    assert!(h.state().protection.open);
    // Another roll: nothing of this one is left.
    let other = synthetic_roll("protect-other", 2);
    let ctx = h.ctx.clone();
    h.state_mut().start_protection(&ctx, ParityJob::Check);
    h.state_mut().open(&ctx, &other);
    assert!(!h.state().protection.busy());
    settle(&mut h);
    done(&mut h);
    assert!(h.state().protection.outcome.is_none() && h.state().protection.standing == Some(Standing::Unprotected));
}

#[test]
fn closing_the_window_waits_for_the_protection() {
    let d = synthetic_roll("protect-quit", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().start_protection(&ctx, ParityJob::Protect(plenka_roll::parity::Amount::Frame, None));
    h.state_mut().quit = Quit::Stopping;
    h.state().protection.stop();
    done(&mut h);
    assert_eq!(h.state().quit, Quit::Now);
    // Whole or not at all.
    let left: Vec<_> = std::fs::read_dir(&*d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains(".part")).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Pictures of the protection's window, as `shots` makes them.
#[test]
#[ignore]
fn pictures_of_protection() {
    let d = synthetic_roll("protect-shots", 6);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(d.to_path_buf(), true);
    let ctx = h.ctx.clone();
    settle(&mut h);
    done(&mut h);
    plenka_roll::parity::protect_roll(&d, plenka_roll::parity::Amount::Percent(10), None, &plenka_roll::progress::Stderr).unwrap();
    h.state_mut().look_at_protection();
    done(&mut h);
    damage(&d.join("r-02.tiff"));
    for (theme, size, name) in [(egui::ThemePreference::Dark, egui::vec2(1400.0, 900.0), "dark"), (egui::ThemePreference::Light, egui::vec2(960.0, 600.0), "small")] {
        h.state_mut().set_theme(&ctx, theme);
        h.set_size(size);
        settle(&mut h);
    done(&mut h);
        h.state_mut().protection.standing = Some(Standing::Stale { new: 2, gone: 1 });
        h.state_mut().protection.open = false;
        h.run_steps(3);
        super::shots::shoot(&mut h, &out, &format!("protection-mark-{name}"));
        h.state_mut().protection.open = true;
        for (job, what) in [(ParityJob::Check, "damaged"), (ParityJob::Protect(plenka_roll::parity::Amount::Percent(10), None), "refused")] {
            h.state_mut().start_protection(&ctx, job);
            done(&mut h);
            super::shots::shoot(&mut h, &out, &format!("protection-{what}-{name}"));
        }
        h.state_mut().protection.accepting = true;
        h.run_steps(3);
        super::shots::shoot(&mut h, &out, &format!("protection-accept-{name}"));
        h.state_mut().protection.accepting = false;
    }
}

/// The parity stopped by its button; an error; what is already done.
#[test]
fn the_work_is_stopped_refused_or_not_needed() {
    let d = synthetic_roll("protect-stop", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    open_window(&mut h, &d);
    click(&mut h, "Protect");
    if h.state().protection.busy() {
        h.state().protection.stop();
    }
    done(&mut h);
    let again = h.query_by_label("Protect again").is_some();
    click(&mut h, if again { "Protect again" } else { "Protect" });
    done(&mut h);
    click(&mut h, "Protect again");
    done(&mut h);
    h.get_by_label("Protected already, and intact: 3 files");
    // An index that is a folder: the error is in the window.
    std::fs::remove_file(d.join("scans.par2")).unwrap();
    std::fs::create_dir(d.join("scans.par2")).unwrap();
    click(&mut h, "Protect again");
    done(&mut h);
    assert!(matches!(h.state().protection.outcome, Some(Err(_))), "{:?}", h.state().protection.outcome);
}

/// No frame is scanned into a roll being repaired.
#[test]
fn no_scan_begins_meanwhile() {
    let d = synthetic_roll("protect-held", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    assert!(!h.state().scan.held);
    let ctx = h.ctx.clone();
    h.state_mut().start_protection(&ctx, ParityJob::Protect(plenka_roll::parity::Amount::Frame, None));
    h.state_mut().protection_window(&ctx);
    assert!(h.state().scan.held && !h.state().scan.ready());
    done(&mut h);
    assert!(!h.state().scan.held);
}

/// On a roll of many frames, less parity can be chosen, and is written.
#[test]
fn how_much_parity_is_chosen() {
    let d = synthetic_roll("protect-amount", 40);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    done(&mut h);
    open_window(&mut h, &d);
    h.get_by_label("10%, a frame at least");
    click(&mut h, "A whole frame");
    assert!(h.state().protection.whole_frame);
    click(&mut h, "Protect");
    done(&mut h);
    let made = plenka_roll::parity::cost(&d, AMOUNTS[1]).unwrap().bytes;
    let volume = std::fs::read_dir(&*d).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("scans.vol")).unwrap();
    assert!(volume.file_name().to_string_lossy().ends_with(&format!("+{}.par2", made / 16384)), "{volume:?}");
}
