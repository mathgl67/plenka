// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! `plenka` stopped by a signal (SIGTERM: a script's `&` has SIGINT ignored), or left alone by who read its messages: the program itself.
#![cfg(unix)]

use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_roll::testutil::{tmp_dir, TmpDir};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};

fn plenka(args: &[&str], dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_plenka")).args(args).current_dir(dir).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap()
}

fn interrupt(c: &Child) {
    assert!(Command::new("kill").args(["-TERM", &c.id().to_string()]).status().unwrap().success());
}

/// Some negatives, `side` pixels wide.
fn roll(name: &str, count: u32, side: u32) -> TmpDir {
    let d = tmp_dir(name);
    let data: Vec<u8> = (0..side * side).flat_map(|i| (8000 + ((i % side) * 37 + (i / side) * 91) % 20000).to_le_bytes()[..2].to_vec()).collect();
    for n in 1..=count {
        let img = Image { width: side, height: side, color: ColorFormat::Gray16, resolution: 1200, data: data.clone() };
        plenka_roll::output::write_tiff(&img, &d.join(format!("{n:02}.tiff"))).unwrap();
    }
    d
}

#[test]
fn a_conversion_stops_and_says_so() {
    let d = roll("ctrl-c", 24, 1500);
    let mut c = plenka(&["convert", ".", "-o", "out/"], &d);
    let mut told = BufReader::new(c.stderr.take().unwrap());
    let mut first = String::new();
    told.read_line(&mut first).unwrap();
    interrupt(&c);
    let mut rest = String::new();
    told.read_to_string(&mut rest).unwrap();
    assert_eq!(c.wait().unwrap().code(), Some(143), "{first}{rest}");
    assert!(rest.ends_with("Cancelled.\n"), "{rest}");
}

#[test]
fn a_folder_watched_until_then_is_no_failure() {
    let d = tmp_dir("ctrl-c-watch");
    std::fs::create_dir(d.join("in")).unwrap();
    let mut c = plenka(&["import", "--watch", "in", "-o", "roll", "--film", "bw"], &d);
    let mut told = BufReader::new(c.stderr.take().unwrap());
    let mut first = String::new();
    told.read_line(&mut first).unwrap();
    assert!(first.starts_with("watching"), "{first}");
    interrupt(&c);
    assert_eq!(c.wait().unwrap().code(), Some(0));
}

#[test]
fn nobody_reads_its_messages() {
    let d = roll("unread", 1, 300);
    let mut c = plenka(&["convert", ".", "-o", "out/"], &d);
    drop(c.stderr.take());
    assert_eq!(c.wait().unwrap().code(), Some(0));
    assert!(std::fs::read_dir(d.join("out")).unwrap().next().is_some());
}
