// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The interface's language: English, or French from `i18n/fr.toml`.
//!
//! A text shown is written in English in the code, through [`tr!`] (a
//! literal) or [`t`] (a text from a table); the English is the key of its
//! translation, as in gettext. `{}` stands for the values given to `tr!`,
//! in order (`{0}`, `{1}`… to place them otherwise). Only what is shown is
//! translated: the keys and values written in `plenka.toml` and `roll.toml`,
//! and the report's lines, stay in English.
//!
//! The test `every_text_has_its_french` reads the sources: a text added
//! needs its line in `fr.toml`.

use std::collections::HashMap;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Lang {
    #[default]
    En,
    Fr,
}

/// The languages offered, by their own name.
pub const LANGS: &[(Lang, &str)] = &[(Lang::En, "English"), (Lang::Fr, "Français")];

#[cfg(not(test))]
static LANG: AtomicU8 = AtomicU8::new(0);

#[cfg(not(test))]
pub fn set(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

#[cfg(not(test))]
pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == Lang::Fr as u8 { Lang::Fr } else { Lang::En }
}

// The tests run side by side, each its window: one in French would change
// the names by which the others find their widgets.
#[cfg(test)]
thread_local! {
    static LANG: std::cell::Cell<Lang> = const { std::cell::Cell::new(Lang::En) };
}

#[cfg(test)]
pub fn set(lang: Lang) {
    LANG.set(lang);
}

#[cfg(test)]
pub fn lang() -> Lang {
    LANG.get()
}

/// The system's language, if offered (English otherwise, and in the
/// tests, which find the widgets by their English names).
pub fn system() -> Lang {
    if cfg!(test) {
        return Lang::En;
    }
    match sys_locale::get_locale() {
        Some(l) if l.to_lowercase().starts_with("fr") => Lang::Fr,
        _ => Lang::En,
    }
}

const FR_TOML: &str = include_str!("../i18n/fr.toml");

/// The French of each English text.
static FR: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let table: toml::Table = FR_TOML.parse().expect("i18n/fr.toml");
    table
        .into_iter()
        .filter_map(|(en, fr)| {
            let fr = fr.as_str()?.to_string();
            Some((&*Box::leak(en.into_boxed_str()), &*Box::leak(fr.into_boxed_str())))
        })
        .collect()
});

/// `en` in the interface's language.
pub fn t(en: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Fr => FR.get(en).copied().unwrap_or(en),
    }
}

/// `text` as it is looked for: in small letters, without accents.
pub fn folded(text: &str) -> String {
    let plain = |c| match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        '’' => '\'',
        c => c,
    };
    text.to_lowercase().replace('œ', "oe").chars().map(plain).collect()
}

/// `template` with its `{}` (in order) or `{N}` replaced by `args`.
pub fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else { break };
        let inside = &rest[open + 1..open + close];
        let index = if inside.is_empty() {
            next += 1;
            Some(next - 1)
        } else {
            inside.parse::<usize>().ok()
        };
        match index.and_then(|i| args.get(i)) {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// A text shown, in the interface's language: `tr!("Contrast")`, or with
/// values, `tr!("Frame {}", n)` (a `String`).
macro_rules! tr {
    ($en:literal) => {
        $crate::i18n::t($en)
    };
    ($en:literal, $($a:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::t($en), &[$(&$a as &dyn std::fmt::Display),+])
    };
}
pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    /// The literals of `tr!` in a source file.
    fn literals(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = src;
        while let Some(at) = rest.find("tr!(\"") {
            rest = &rest[at + 5..];
            let mut s = String::new();
            let mut chars = rest.char_indices();
            while let Some((i, c)) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some((_, 'n')) => s.push('\n'),
                        Some((_, c)) => s.push(c),
                        None => {}
                    },
                    '"' => {
                        rest = &rest[i + 1..];
                        break;
                    }
                    c => s.push(c),
                }
            }
            out.push(s);
        }
        out
    }

    fn placeholders(s: &str) -> usize {
        s.matches('{').count()
    }

    /// Every text shown has its French, with as many places for values;
    /// every French line is used.
    #[test]
    fn every_text_has_its_french() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut texts: Vec<String> = crate::app::texts().into_iter().map(String::from).collect();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("i18n.rs") {
                    texts.extend(literals(&std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        let missing: Vec<&String> = texts.iter().filter(|t| !t.is_empty() && !FR.contains_key(t.as_str())).collect();
        assert!(missing.is_empty(), "no French for:\n{}", missing.iter().map(|t| format!("{t:?} = \"\"")).collect::<Vec<_>>().join("\n"));
        for (en, fr) in FR.iter() {
            assert_eq!(placeholders(en), placeholders(fr), "{en:?} -> {fr:?}");
        }
        let gone: Vec<&str> = FR.keys().copied().filter(|en| !texts.iter().any(|t| t == en)).collect();
        assert!(gone.is_empty(), "in fr.toml, not in the interface:\n{}", gone.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(folded("Écrêtage, œil"), "ecretage, oeil");
    }

    #[test]
    fn values_fill_their_places() {
        assert_eq!(fill("Frame {}", &[&3]), "Frame 3");
        assert_eq!(fill("{1} of {0}", &[&"a", &"b"]), "b of a");
        assert_eq!(fill("{} and {}, {}", &[&1, &2]), "1 and 2, {}");
        assert_eq!(literals(r#"x tr!("a \"b\"\nc") tr!("d {}", n)"#), ["a \"b\"\nc", "d {}"]);
    }
}
