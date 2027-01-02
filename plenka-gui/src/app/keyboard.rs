// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The keys' window (F1): what the keys and the mouse do, those of where we
//! are first, and to change them. It reads as a help; what changes a key is
//! only seen on the row pointed at. A key is changed in place: nothing
//! moves while it is pressed, nor when another action has it.
//!
//! The user's keys (`App::user_keys`) are saved at each change, in `keys.toml`.

use super::can::where_it_acts;
use super::library::{self, Left};
use super::{by_hand, App};
use crate::i18n::{folded, tr};
use crate::icons::{self, Icon};
use crate::keymap::{self, place, Act, Cat, Press, Refused, ENTRIES, NOTES};
use crate::{look, question};
use eframe::egui;
use egui::{Event, Key, Modifiers};
use plenka_roll::keys::Keys;

/// The window, points: within the smallest one of the program.
const SIZE: egui::Vec2 = egui::vec2(820.0, 560.0);
/// The list of what is shown, points.
const LIST: f32 = 170.0;
/// A row: its name, and what it does under it.
const ROW: f32 = 40.0;
/// A key's frame; what is at least in it.
const CHIP: f32 = 24.0;
const NARROWEST: f32 = 30.0;
/// Before a name: the dot that gives its keys back.
const MARK: f32 = 16.0;

/// What the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shown {
    /// What can be done now.
    #[default]
    Here,
    Cat(Cat),
    Changed,
    Without,
}

/// A key being chosen for `ENTRIES[entry]`: in place of `old`, or one more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Choosing {
    entry: usize,
    old: Option<Press>,
}

/// What stands in the way of the key pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InTheWay {
    Refused(Refused),
    /// Another action has it: taken from it, or not.
    Taken { by: usize, press: Press },
    /// Its own keys, one of which another action has now.
    Back { by: usize, press: Press },
}

#[derive(Default)]
pub(super) struct Window {
    /// What is looked for.
    pub(super) filter: String,
    pub(super) shown: Shown,
    choosing: Option<Choosing>,
    in_the_way: Option<(usize, InTheWay)>,
    /// The key that the one in question is to replace.
    replacing: Option<Press>,
    /// The keys before each change, the last one last, and what it was.
    undo: Vec<(Keys, String)>,
    /// All the keys given back: asked.
    pub(super) resetting: bool,
    /// Why the last change is not saved.
    pub(super) error: Option<String>,
    /// The field has had the keyboard since the window opened.
    begun: bool,
}

impl Window {
    /// The keys are others: what was under way, and what could be undone, goes.
    pub(super) fn forget(&mut self) {
        (self.choosing, self.in_the_way, self.error) = (None, None, None);
        self.undo.clear();
    }
}

/// What a row asks.
#[derive(Clone, Copy, Debug)]
enum Asked {
    Choose(Choosing),
    Remove(usize, Press),
    GiveBack(usize),
    Replace,
    Cancel,
}

/// A row of the window.
#[derive(Clone, Copy)]
enum Line {
    Entry(usize),
    Note(usize),
}

impl Line {
    fn has(self, words: &[String]) -> bool {
        let (keys, text) = match self {
            Line::Entry(i) => {
                let e = &ENTRIES[i];
                let keys: Vec<String> = keymap::keys(i).iter().map(|p| p.text()).collect();
                (keys.join(" "), format!("{} {} {} {}", e.name(), e.english(), e.what(), e.cats[0].name()))
            }
            Line::Note(n) => (NOTES[n].keys().to_string(), format!("{} {}", NOTES[n].what(), NOTES[n].cats[0].name())),
        };
        let text = folded(&format!("{text} {keys}"));
        words.iter().all(|w| text.contains(w))
    }

    /// Whether `key` (folded) is one of its keys, whole.
    fn has_key(self, key: &str) -> bool {
        matches!(self, Line::Entry(i) if keymap::keys(i).iter().any(|p| folded(&p.text()) == key))
    }
}

/// Every row of `cat`: its actions, then what is not to be changed.
fn lines_of(cat: Cat) -> impl Iterator<Item = Line> {
    let entries = (0..ENTRIES.len()).filter(move |&i| ENTRIES[i].cats.contains(&cat)).map(Line::Entry);
    entries.chain((0..NOTES.len()).filter(move |&n| NOTES[n].cats.contains(&cat)).map(Line::Note))
}

/// What is about `at` itself, first when it is there that we are.
pub(super) fn cats_at(at: u8) -> &'static [Cat] {
    match at {
        place::CROP | place::LINES => &[Cat::Crop],
        place::MASKS => &[Cat::Masks],
        place::RETOUCH => &[Cat::Retouch],
        place::PRINT => &[Cat::Print],
        place::SCAN => &[Cat::Scan],
        place::VIEW => &[Cat::Settings, Cat::Display],
        _ => &[Cat::Frames, Cat::Selection],
    }
}

impl App {
    /// The user's keys in force, what does not do in them in the report.
    pub(super) fn use_keys(&mut self) {
        let wrong = keymap::set(&self.user_keys);
        self.log.extend(wrong.into_iter().map(|w| format!("keys.toml: {w}")));
    }

    /// The window has the keys: the one waited for, Escape (what is under
    /// way, then what is looked for, then the window), what is typed. Whether
    /// nothing is left of them for the roll.
    pub(super) fn keyboard_in_front(&mut self, ctx: &egui::Context) -> bool {
        if self.popup_open {
            return false;
        }
        if let Some(c) = self.keys.choosing {
            let mac = cfg!(target_os = "macos");
            let pressed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Key { key, physical_key, modifiers: m, pressed: true, .. } if !keymap::held_key(*key) => Some(if mac && m.ctrl && !m.command { Err(Refused::MacControl) } else { Ok(Press::of(*key, *physical_key, *m)) }),
                    Event::Copy | Event::Cut | Event::Paste(_) => Some(Err(Refused::Clipboard)),
                    _ => None,
                })
            });
            let escape = ctx.input(|i| i.key_pressed(Key::Escape));
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_))));
            if escape {
                (self.keys.choosing, self.keys.in_the_way) = (None, None);
            } else if let Some(p) = pressed {
                self.key_chosen(c, p);
            }
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.keys.in_the_way.take().is_none() {
                self.help = !self.keys.filter.is_empty();
                self.keys.filter.clear();
                // egui took the keyboard from the field.
                self.keys.begun = false;
            }
            return true;
        }
        if !ctx.text_edit_focused() {
            if keymap::pressed(ctx, Act::Undo, place::ANY) {
                self.undo_key();
            }
            // Those the controls are used with, and with Ctrl, go on.
            let used = [Key::Tab, Key::Enter, Key::Space];
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key, physical_key, modifiers, pressed: true, .. } if !used.contains(key) && !modifiers.command && !keymap::is(Act::Help, *key, *physical_key, *modifiers))));
        }
        true
    }

    /// `p` pressed for `c`: given, unless something is in the way.
    fn key_chosen(&mut self, c: Choosing, p: Result<Press, Refused>) {
        let way = match p.and_then(|p| keymap::refused(c.entry, p).map_or(Ok(p), Err)) {
            // Another can be pressed.
            Err(why) => return self.keys.in_the_way = Some((c.entry, InTheWay::Refused(why))),
            Ok(p) if c.old == Some(p) => None,
            Ok(press) => match keymap::taken_by(c.entry, press) {
                Some(by) => Some(InTheWay::Taken { by, press }),
                None => {
                    self.change_keys(c.entry, |k| keymap::give(k, c.entry, c.old, press));
                    None
                }
            },
        };
        self.keys.in_the_way = way.map(|w| (c.entry, w));
        (self.keys.choosing, self.keys.replacing) = (None, c.old);
    }

    /// The keys of `ENTRIES[i]` changed by `how`, in force and saved.
    fn change_keys(&mut self, i: usize, how: impl FnOnce(&mut Keys)) {
        let before = self.user_keys.clone();
        how(&mut self.user_keys);
        if self.user_keys == before {
            return;
        }
        keymap::set(&self.user_keys);
        let now = keys_text(i);
        let name = ENTRIES[i].name();
        self.keys.undo.push((before, if now.is_empty() { tr!("{}: without a key", name) } else { tr!("{}: {}", name, now) }));
        self.store(by_hand::File::Keys, None);
    }

    /// The keys as they were before the last change.
    fn undo_key(&mut self) {
        let Some((before, _)) = self.keys.undo.pop() else { return };
        self.user_keys = before;
        keymap::set(&self.user_keys);
        self.keys.in_the_way = None;
        self.store(by_hand::File::Keys, None);
    }

    fn do_asked(&mut self, asked: Asked) {
        let way = self.keys.in_the_way.take();
        self.keys.choosing = None;
        match asked {
            Asked::Choose(c) => self.keys.choosing = Some(c),
            Asked::Remove(i, p) => self.change_keys(i, |k| keymap::take_away(k, i, p)),
            Asked::GiveBack(i) => {
                // One of its own may be another's by now.
                let taken = keymap::own(i).iter().filter(|p| !keymap::keys(i).contains(p)).find_map(|&press| keymap::taken_by(i, press).map(|by| InTheWay::Back { by, press }));
                match taken {
                    Some(way) => self.keys.in_the_way = Some((i, way)),
                    None => self.change_keys(i, |k| keymap::give_back(k, i)),
                }
            }
            Asked::Replace => match way {
                Some((i, InTheWay::Taken { press, .. })) => {
                    let old = self.keys.replacing.take();
                    self.change_keys(i, |k| keymap::give(k, i, old, press));
                }
                Some((i, InTheWay::Back { .. })) => self.change_keys(i, |k| keymap::give_back(k, i)),
                _ => {}
            },
            Asked::Cancel => {}
        }
    }

    /// The window, when open.
    pub(super) fn keyboard_window(&mut self, ctx: &egui::Context) {
        if !self.help {
            self.keys = Window { error: self.keys.error.take(), ..Window::default() };
            return;
        }
        let about = tr!("Click a key to change it. The keys changed are saved at once, in keys.toml, for every roll.");
        let frame = library::Frame { id: "keyboard", title: tr!("Keyboard and mouse"), about: about.into(), size: SIZE };
        let mut asked = None;
        let left = frame.show(ctx, |ui| {
            ui.horizontal(|ui| {
                let label = ui.label(tr!("Find"));
                let field = ui.add(egui::TextEdit::singleline(&mut self.keys.filter).desired_width(280.0).hint_text(tr!("an action, or a key"))).labelled_by(label.id);
                if !std::mem::replace(&mut self.keys.begun, true) {
                    field.request_focus();
                }
            });
            ui.add_space(look::GAP);
            let all = ui.available_rect_before_wrap();
            let (room, foot) = all.split_top_bottom_at_y(all.bottom() - CHIP - look::GAP);
            let (list, rows) = library::columns(ui, room, LIST);
            library::column(ui, "keyboard-list", list, |ui| self.keyboard_list(ui));
            library::column(ui, "keyboard-rows", rows, |ui| asked = self.keyboard_rows(ui));
            ui.scope_builder(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| self.keyboard_foot(ui));
        });
        if let Some(asked) = asked {
            self.do_asked(asked);
        } else if self.keys.choosing.is_some() && ctx.input(|i| i.pointer.any_click()) {
            // A click elsewhere: it stays as it was.
            self.do_asked(Asked::Cancel);
        }
        if left == Left::Closed && !self.asked() {
            self.help = false;
        }
        self.reset_keys_window(ctx);
    }

    /// What can be shown: where we are, each category, what was changed.
    fn keyboard_list(&mut self, ui: &mut egui::Ui) {
        let count = |f: fn(usize) -> bool| (0..ENTRIES.len()).filter(|&i| f(i)).count();
        let changed = count(keymap::changed);
        let without = count(|i| keymap::keys(i).is_empty());
        let here = tr!("Here: {}", self.step().name());
        let mut row = |ui: &mut egui::Ui, shown: Shown, text: String| {
            let on = self.keys.filter.trim().is_empty() && self.keys.shown == shown;
            if ui.add(egui::Button::selectable(on, (text, egui::Atom::grow())).min_size(egui::vec2(ui.available_width(), 22.0))).clicked() {
                self.keys.shown = shown;
                self.keys.filter.clear();
                self.keys.in_the_way = None;
            }
        };
        // All of it seen in the smallest window.
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.spacing_mut().interact_size.y = 22.0;
        row(ui, Shown::Here, here);
        ui.add(egui::Separator::default().spacing(look::TIGHT));
        for cat in Cat::ALL {
            row(ui, Shown::Cat(cat), cat.name().into());
        }
        ui.add(egui::Separator::default().spacing(look::TIGHT));
        row(ui, Shown::Changed, tr!("Changed ({})", changed));
        row(ui, Shown::Without, tr!("Without a key ({})", without));
    }

    /// The rows to show, under their titles.
    fn keyboard_lines(&self) -> Vec<(String, Vec<Line>)> {
        let every = |keep: &dyn Fn(Line) -> bool| -> Vec<(String, Vec<Line>)> {
            // Each once, in the category it is of.
            let first = |cat: Cat, l: &Line| match *l {
                Line::Entry(i) => ENTRIES[i].cats[0] == cat,
                Line::Note(n) => NOTES[n].cats[0] == cat,
            };
            Cat::ALL.into_iter().map(|cat| (cat.name().to_string(), lines_of(cat).filter(|l| first(cat, l) && keep(*l)).collect())).collect()
        };
        let filter = folded(self.keys.filter.trim());
        let mut out = if !filter.is_empty() {
            let words: Vec<String> = filter.split_whitespace().map(String::from).collect();
            // A key written whole, before the words it is in.
            let key = (0..ENTRIES.len()).map(Line::Entry).filter(|l| l.has_key(&filter)).collect();
            let mut all = vec![(tr!("The key {}", self.keys.filter.trim()), key)];
            all.extend(every(&|l| !l.has_key(&filter) && l.has(&words)));
            all
        } else {
            match self.keys.shown {
                Shown::Cat(cat) => vec![(cat.name().to_string(), lines_of(cat).collect())],
                Shown::Changed => every(&|l| matches!(l, Line::Entry(i) if keymap::changed(i))),
                Shown::Without => every(&|l| matches!(l, Line::Entry(i) if keymap::keys(i).is_empty())),
                Shown::Here => {
                    let at = self.place();
                    let own = cats_at(at);
                    let now = |l: &Line| match *l {
                        Line::Entry(i) => ENTRIES[i].at & at != 0 && self.can(ENTRIES[i].act).is_ok(),
                        Line::Note(n) => NOTES[n].cats.iter().any(|c| own.contains(c)),
                    };
                    let mut all: Vec<(String, Vec<Line>)> = own.iter().map(|&cat| (cat.name().to_string(), lines_of(cat).filter(now).collect())).collect();
                    let mine = |l: Line| match l {
                        Line::Entry(i) => ENTRIES[i].cats.iter().any(|c| own.contains(c)),
                        Line::Note(_) => true,
                    };
                    all.extend(every(&|l| !mine(l) && now(&l)));
                    all
                }
            }
        };
        out.retain(|(_, lines)| !lines.is_empty());
        out
    }

    fn keyboard_rows(&self, ui: &mut egui::Ui) -> Option<Asked> {
        let mut asked = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let all = self.keyboard_lines();
        if all.is_empty() {
            ui.weak(if self.keys.filter.trim().is_empty() { tr!("None") } else { tr!("No action is so named, no key does that") });
        }
        for (k, (title, lines)) in all.iter().enumerate() {
            if k > 0 {
                ui.add_space(look::WIDE);
            }
            ui.strong(title);
            ui.add_space(look::TIGHT);
            for l in lines {
                match *l {
                    Line::Entry(i) => asked = self.keyboard_entry(ui, i).or(asked),
                    Line::Note(n) => note_row(ui, NOTES[n].what(), NOTES[n].keys()),
                }
            }
        }
        asked
    }

    /// An action: the dot that gives its keys back, its name, what it does (or
    /// what is in the way of the key pressed), its keys.
    fn keyboard_entry(&self, ui: &mut egui::Ui, i: usize) -> Option<Asked> {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() - look::GAP, ROW), egui::Sense::hover());
        if !ui.is_rect_visible(rect) && !ui.memory(|m| m.focused().is_some()) {
            return None;
        }
        let over = ui.rect_contains_pointer(rect);
        if over {
            ui.painter().rect_filled(rect, look::CORNER, ui.visuals().faint_bg_color);
        }
        let mut row = Row { entry: i, rect, id: egui::Id::unique(("keyboard", i)), over, x: rect.right() - look::TIGHT };
        let choosing = self.keys.choosing.filter(|c| c.entry == i);
        let back = row.mark(ui);
        let key = row.keys(ui, choosing);
        let way = self.keys.in_the_way.filter(|w| w.0 == i).map(|w| w.1);
        row.text(ui, choosing.is_some(), way).or(key).or(back)
    }

    /// The last change, to undo; every key given back.
    fn keyboard_foot(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let any = self.user_keys.actions().next().is_some();
            if ui.add_enabled(any, egui::Button::new(tr!("Reset all the keys…"))).on_hover_text(tr!("Every action with the keys plenka comes with")).on_disabled_hover_text(tr!("No key is changed")).clicked() {
                self.keys.resetting = true;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(e) = &self.keys.error {
                    ui.add(egui::Label::new(egui::RichText::new(e).color(ui.visuals().error_fg_color)).truncate());
                } else if let Some(what) = self.keys.undo.last().map(|u| u.1.clone()) {
                    if ui.button(tr!("Undo")).on_hover_text(keymap::hint(tr!("The keys as they were before"), Act::Undo)).clicked() {
                        self.undo_key();
                    }
                    ui.add(egui::Label::new(what).truncate());
                } else {
                    ui.weak(tr!("Click a key to change it"));
                }
            });
        });
    }

    fn reset_keys_window(&mut self, ctx: &egui::Context) {
        if !self.keys.resetting {
            return;
        }
        // As many as the list says: one that gave its key up is another.
        let n = (0..ENTRIES.len()).filter(|&i| keymap::changed(i)).count();
        let title = if n == 1 { tr!("Reset the keys of 1 action?").to_string() } else { tr!("Reset the keys of {} actions?", n) };
        let body = |ui: &mut egui::Ui| {
            ui.label(tr!("Every action has again the keys plenka comes with. It can be undone until this window is closed."));
        };
        let Some(yes) = question::ask(ctx, "reset-keys", &title, body, &[question::safe(false, tr!("Cancel")), question::danger(true, tr!("Reset them"))], false) else { return };
        self.keys.resetting = false;
        if yes {
            let before = self.user_keys.clone();
            let all: Vec<String> = before.actions().map(String::from).collect();
            all.iter().for_each(|a| self.user_keys.remove(a));
            keymap::set(&self.user_keys);
            self.keys.undo.push((before, tr!("every key reset").into()));
            self.store(by_hand::File::Keys, None);
        }
    }
}

/// The frame of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chip {
    Key,
    /// The action has none.
    None,
    /// One more.
    More,
    /// The key is waited for.
    Wait,
}

/// An action's row, drawn.
struct Row {
    entry: usize,
    rect: egui::Rect,
    id: egui::Id,
    /// The pointer is on it.
    over: bool,
    /// What is left of it for the next key, from the right.
    x: f32,
}

impl Row {
    /// The dot of an action whose keys are changed, which gives its own back.
    fn mark(&self, ui: &mut egui::Ui) -> Option<Asked> {
        if keymap::changed(self.entry) {
            let rect = egui::Rect::from_center_size(egui::pos2(self.rect.left() + MARK / 2.0, self.rect.top() + 13.0), egui::Vec2::splat(MARK));
            let r = ui.interact(rect, self.id.with("back"), egui::Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("reset {}", ENTRIES[self.entry].name())));
            if r.hovered() || r.has_focus() {
                icons::paint(ui.painter(), Icon::Reset, rect, ui.visuals().text_color(), ui.visuals().panel_fill);
            } else {
                ui.painter().circle_filled(rect.center(), 3.0, ui.visuals().text_color());
            }
            let own = keymap::own(self.entry).iter().map(|p| p.text()).collect::<Vec<_>>().join(", ");
            let hover = if own.is_empty() { tr!("Without a key again").to_string() } else { tr!("Back to {}", own) };
            if r.on_hover_text(hover).clicked() {
                return Some(Asked::GiveBack(self.entry));
            }
        }
        None
    }

    /// A key's frame, left of those drawn; and the cross that takes the key
    /// away, on the row pointed at.
    fn chip(&mut self, ui: &mut egui::Ui, salt: usize, press: Option<Press>, text: &str, kind: Chip) -> (egui::Response, Option<egui::Response>) {
        let font = egui::FontId::proportional(look::TEXT);
        let wide = ui.painter().layout_no_wrap(text.to_string(), font.clone(), ui.visuals().text_color()).size().x;
        let cross = if kind == Chip::Key { icons::SIZE * 0.7 } else { 0.0 };
        let width = if kind == Chip::More { CHIP } else { (wide + 2.0 * look::GAP).max(NARROWEST) + cross };
        let rect = egui::Rect::from_min_size(egui::pos2(self.x - width, self.rect.center().y - CHIP / 2.0), egui::vec2(width, CHIP));
        self.x = rect.left() - look::TIGHT;
        let r = ui.interact(rect, self.id.with(salt), egui::Sense::click());
        let name = match (kind, press) {
            (Chip::More, _) => tr!("Another key for {}", ENTRIES[self.entry].name()),
            (Chip::Wait, _) => text.to_string(),
            (_, Some(_)) => tr!("Change the key of {}: {}", ENTRIES[self.entry].name(), text),
            _ => tr!("Give a key to {}", ENTRIES[self.entry].name()),
        };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let v = ui.visuals();
        let lit = r.hovered() || r.has_focus() || kind == Chip::Wait;
        if kind == Chip::More && !(self.over || lit) {
            return (r, None);
        }
        let stroke = if kind == Chip::Wait { egui::Stroke::new(1.5, v.hyperlink_color) } else { v.widgets.inactive.bg_stroke };
        let edge = if stroke.width > 0.0 { stroke } else { egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color) };
        if kind != Chip::More || lit {
            ui.painter().rect(rect, look::CORNER, if lit { v.widgets.hovered.weak_bg_fill } else { v.extreme_bg_color }, edge, egui::StrokeKind::Inside);
        }
        let color = if kind == Chip::None || kind == Chip::More { v.weak_text_color() } else { v.text_color() };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, color);
        // It takes its key away, on the row pointed at.
        let out = (kind == Chip::Key).then(|| {
            let at = egui::Rect::from_center_size(egui::pos2(rect.right() - cross / 2.0 - 2.0, rect.center().y), egui::vec2(cross, CHIP));
            let out = ui.interact(at, self.id.with((salt, "out")), egui::Sense::click());
            out.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Remove the key {} of {}", text, ENTRIES[self.entry].name())));
            if self.over || out.has_focus() {
                let color = if out.hovered() || out.has_focus() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                icons::paint(ui.painter(), Icon::Cross, egui::Rect::from_center_size(at.center(), egui::Vec2::splat(cross)), color, ui.visuals().panel_fill);
            }
            out.on_hover_text(tr!("Remove this key"))
        });
        (r, out)
    }

    /// Its keys, from the right: what adds one is always at the same place.
    fn keys(&mut self, ui: &mut egui::Ui, choosing: Option<Choosing>) -> Option<Asked> {
        let mut asked = None;
        let keys = keymap::keys(self.entry);
        if keys.is_empty() {
            // In line with the keys of the others.
            self.x -= CHIP + look::TIGHT;
        }
        if choosing.is_some_and(|c| c.old.is_none()) {
            self.chip(ui, usize::MAX, None, &waiting_text(ui), Chip::Wait);
        } else if !keys.is_empty() {
            let (r, _) = self.chip(ui, usize::MAX, None, "+", Chip::More);
            if r.on_hover_text(tr!("Another key")).clicked() {
                asked = Some(Asked::Choose(Choosing { entry: self.entry, old: None }));
            }
        } else {
            let (r, _) = self.chip(ui, usize::MAX, None, tr!("no key"), Chip::None);
            if r.on_hover_text(tr!("Click, then press the key")).clicked() {
                asked = Some(Asked::Choose(Choosing { entry: self.entry, old: None }));
            }
        }
        for (k, p) in keys.iter().enumerate().rev() {
            if choosing.is_some_and(|c| c.old == Some(*p)) {
                self.chip(ui, k, None, &waiting_text(ui), Chip::Wait);
                continue;
            }
            let (r, out) = self.chip(ui, k, Some(*p), &p.text(), Chip::Key);
            if out.is_some_and(|o| o.clicked()) {
                asked = Some(Asked::Remove(self.entry, *p));
            } else if r.on_hover_text(tr!("Click, then press the key")).clicked() {
                asked = Some(Asked::Choose(Choosing { entry: self.entry, old: Some(*p) }));
            }
        }
        asked
    }

    /// The name and the rest, in what the keys leave.
    fn text(&self, ui: &mut egui::Ui, choosing: bool, way: Option<InTheWay>) -> Option<Asked> {
        let e = &ENTRIES[self.entry];
        let mut asked = None;
        let text = egui::Rect::from_min_max(egui::pos2(self.rect.left() + MARK + look::TIGHT, self.rect.top()), egui::pos2(self.x - look::GAP, self.rect.bottom()));
        let p = ui.painter().with_clip_rect(text.intersect(ui.clip_rect()));
        p.text(text.left_top() + egui::vec2(0.0, 5.0), egui::Align2::LEFT_TOP, e.name(), egui::FontId::proportional(look::TEXT), ui.visuals().text_color());
        let under = text.with_min_y(text.top() + 20.0);
        let small = egui::FontId::proportional(look::SMALL);
        match way {
            None => {
                let at = where_it_acts(e.at).filter(|_| matches!(e.cats[0], Cat::Go | Cat::Tools | Cat::Display | Cat::Frames | Cat::Selection | Cat::Settings) && e.at != place::SETTINGS);
                let what = if choosing { tr!("Escape: as it was").to_string() } else { at.map_or_else(|| e.what().to_string(), |at| format!("{}, {at}", e.what())) };
                let galley = p.layout_no_wrap(what.clone(), small, ui.visuals().weak_text_color());
                let cut = galley.size().x > under.width();
                p.galley(under.left_top() + egui::vec2(0.0, 2.0), galley, egui::Color32::PLACEHOLDER);
                let r = ui.interact(text, self.id.with("text"), egui::Sense::hover());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}: {what}", e.name())));
                if cut {
                    r.on_hover_text(what);
                }
            }
            Some(way) => {
                let (said, can) = match way {
                    InTheWay::Refused(why) => (tr!("Not this one: {}", why.text()), false),
                    InTheWay::Taken { by, press } | InTheWay::Back { by, press } => (tr!("{} is already: {}", press.text(), ENTRIES[by].name()), true),
                };
                let mut line = ui.new_child(egui::UiBuilder::new().max_rect(under).id_salt(self.id.with("way")).layout(egui::Layout::left_to_right(egui::Align::Center)));
                line.set_clip_rect(under.intersect(ui.clip_rect()));
                line.spacing_mut().button_padding.y = 0.0;
                line.label(egui::RichText::new(said).size(look::SMALL).color(line.visuals().warn_fg_color));
                if can {
                    for (text, a) in [(tr!("Replace"), Asked::Replace), (tr!("Cancel"), Asked::Cancel)] {
                        if line.add(egui::Button::new(egui::RichText::new(text).size(look::SMALL)).small()).clicked() {
                            asked = Some(a);
                        }
                    }
                }
            }
        }
        asked
    }
}

/// What is shown while a key is waited for: those held with it.
fn waiting_text(ui: &egui::Ui) -> String {
    let held = ui.input(|i| i.modifiers);
    let keys = [(held.command, if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" }), (held.alt, "Alt+")];
    let mut text: String = keys.iter().filter(|k| k.0).map(|k| k.1).collect();
    if held.shift {
        text += &format!("{}+", tr!("Shift"));
    }
    if text.is_empty() { tr!("Press a key…").to_string() } else { format!("{text}…") }
}

/// The keys of `ENTRIES[i]`, as shown.
fn keys_text(i: usize) -> String {
    keymap::keys(i).iter().map(|p| p.text()).collect::<Vec<_>>().join(", ")
}

/// What is not to be changed: no frame around its keys.
fn note_row(ui: &mut egui::Ui, what: &str, keys: &str) {
    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() - look::GAP, 24.0), egui::Sense::hover());
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(row.with_min_x(row.left() + MARK + look::TIGHT)).layout(egui::Layout::right_to_left(egui::Align::Center)));
    line.add_space(look::TIGHT + CHIP + look::TIGHT);
    line.label(egui::RichText::new(keys).weak());
    line.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(egui::RichText::new(what).size(look::SMALL).weak()).truncate()));
}
