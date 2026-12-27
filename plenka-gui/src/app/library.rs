// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the windows of the user's recipes, signatures, borders and presets share: their
//! frame (centered, of a fixed size, the roll dimmed behind), the list, its
//! cards, what is added, copied, removed and put back, the names typed, the
//! saving, and the two columns.

use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::look;
use eframe::egui;
use std::path::{Path, PathBuf};

/// The list's width, points.
pub(super) const LIST: f32 = 210.0;

/// How a window was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Left {
    No,
    Closed,
}

/// A window over the roll.
pub(super) struct Frame<'a> {
    pub(super) id: &'static str,
    pub(super) title: &'a str,
    /// What it is for, where it is saved: under the pointer.
    pub(super) about: String,
    /// Its size where the screen has room for it.
    pub(super) size: egui::Vec2,
}

impl Frame<'_> {
    pub(super) fn show(self, ctx: &egui::Context, content: impl FnOnce(&mut egui::Ui)) -> Left {
        let margin = 2.0 * look::WIDE;
        let size = self.size.min(ctx.content_rect().size() - egui::Vec2::splat(2.0 * margin));
        let mut left = Left::No;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(look::WIDE);
        let r = egui::Modal::new(egui::Id::unique(self.id)).frame(frame).show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.horizontal(|ui| {
                ui.heading(self.title);
                ui.add(egui::Button::new("?").small()).on_hover_text(&self.about);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Cross, tr!("Close window"), &format!("{} (Esc)", tr!("Close window"))).clicked() {
                        left = Left::Closed;
                    }
                });
            });
            ui.separator();
            content(ui);
        });
        if r.backdrop_response.clicked() && !r.any_popup_open {
            left = Left::Closed;
        }
        left
    }
}

/// What becomes of a name typed in its field: the thing's, and what is
/// typed. It is taken once the field is left, so that what names the thing
/// does not follow each letter (through another one's name).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Typed {
    Still((String, String)),
    Renamed(String, String),
    /// Another one has it.
    Taken(String),
    Same,
}

/// `typing`, `left` its field or not; `taken`: whether a name is one's. What
/// is typed goes with a thing removed meanwhile.
pub(super) fn typed(typing: Option<(String, String)>, left: bool, taken: impl Fn(&str) -> bool) -> Typed {
    let Some((from, to)) = typing.filter(|t| taken(&t.0)) else { return Typed::Same };
    if !left {
        return Typed::Still((from, to));
    }
    match to.trim() {
        t if t == from || t.is_empty() => Typed::Same,
        t if taken(t) => Typed::Taken(t.into()),
        t => Typed::Renamed(from, t.into()),
    }
}

/// A thing of a library: a signature, a border, a recipe.
pub(super) trait Thing: Clone {
    fn name(&self) -> &str;
    fn rename(&mut self, name: &str);
}

/// Whether one of `list` is named `name`.
pub(super) fn has<T: Thing>(list: &[T], name: &str) -> bool {
    list.iter().any(|t| t.name() == name)
}

/// What does not do in `list`, the first thing: one that does not pass
/// `check`, or a name given twice (`twice` says it).
pub(super) fn problem<T: Thing>(list: &[T], check: impl Fn(&T) -> anyhow::Result<()>, twice: impl Fn(&str) -> String) -> Option<String> {
    list.iter().enumerate().find_map(|(i, t)| match check(t) {
        Err(e) => Some(format!("{e:#}")),
        Ok(()) => has(&list[..i], t.name()).then(|| twice(t.name())),
    })
}

/// A library's window: open, the thing shown, what does not do; and where
/// the library is saved (none in the tests, or when the file did not read: it
/// is left as it is).
pub(super) struct Window<T> {
    pub(super) path: Option<PathBuf>,
    pub(super) open: bool,
    pub(super) shown: usize,
    pub(super) error: Option<String>,
    /// A name being typed ([`typed`]).
    pub(super) typing: Option<(String, String)>,
    /// The last one removed.
    pub(super) gone: Option<Gone<T>>,
}

impl<T> Default for Window<T> {
    fn default() -> Window<T> {
        Window { path: None, open: false, shown: 0, error: None, typing: None, gone: None }
    }
}

impl<T: Thing> Window<T> {
    pub(super) fn new(path: Option<PathBuf>) -> Window<T> {
        Window { path, ..Window::default() }
    }

    /// Where the library is saved; `unread`: that it is not.
    pub(super) fn saved(&self, unread: &str) -> String {
        self.path.as_ref().map_or_else(|| unread.to_string(), |p| tr!("Saved in {}", p.display()))
    }

    /// Over the fields: what does not do, or that nothing is saved (`saved`).
    pub(super) fn notices(&self, ui: &mut egui::Ui, saved: String) {
        if let Some(e) = &self.error {
            super::notice::error(ui, e.clone());
        } else if self.path.is_none() {
            super::notice::warning(ui, saved);
        }
    }

    /// The things of `list` in the column `rect`: `card` draws one (its place
    /// in the list, whether it is shown), `copy` makes the copy of one, `new`
    /// one more (none: it is made elsewhere). Returns the one removed, and where it was.
    pub(super) fn list(&mut self, ui: &mut egui::Ui, (id, rect): (&str, egui::Rect), list: &mut Vec<T>, mut card: impl FnMut(&mut egui::Ui, &T, bool) -> Option<Asked>, copy: impl FnOnce(&[T], T) -> T, new: impl FnOnce(&[T]) -> Option<T>) -> Option<(usize, T)> {
        column(ui, id, rect, |ui| {
            let shown = self.shown.min(list.len().saturating_sub(1));
            let mut asked = None;
            for (i, t) in list.iter().enumerate() {
                asked = card(ui, t, i == shown).map(|a| (i, a)).or(asked);
            }
            let mut removed = None;
            match asked {
                Some((i, Asked::Show)) => self.shown = i,
                Some((i, Asked::Duplicate)) => {
                    let t = copy(list, list[i].clone());
                    list.insert(i + 1, t);
                    self.shown = i + 1;
                }
                Some((i, Asked::Remove)) => {
                    removed = Some((i, list.remove(i)));
                    self.shown = if shown > i { shown - 1 } else { shown }.min(list.len().saturating_sub(1));
                }
                None => {}
            }
            ui.add_space(look::TIGHT);
            if ui.button(tr!("Add")).clicked()
                && let Some(t) = new(list)
            {
                list.push(t);
                self.shown = list.len() - 1;
            }
            removed
        })
    }

    /// The window drawn, `closed` or not, `typing` in the name's field of the
    /// thing shown, `left` or not: what becomes of that name. It is taken once
    /// its field is left: by Enter, another field, another thing, or the window
    /// closed. `as_shown`: a name as it is shown.
    pub(super) fn drawn(&mut self, closed: Left, list: &[T], (typing, left): (Option<(String, String)>, bool), as_shown: fn(&str) -> &str, taken: impl Fn(&str) -> bool) -> Typed {
        self.open = closed == Left::No;
        let shown = list.get(self.shown).map(|t| t.name());
        let left = left || !self.open || typing.as_ref().is_some_and(|t| shown != Some(&t.0));
        // Its own name, as shown, is no change.
        let typing = typing.filter(|(from, to)| !left || to.trim() != as_shown(from));
        match typed(typing, left, taken) {
            Typed::Still(typing) => {
                self.typing = Some(typing);
                Typed::Same
            }
            done => done,
        }
    }

    /// The one removed, if it is `name`, was named at `places`.
    pub(super) fn gone_from(&mut self, name: &str, places: Vec<Option<u32>>) {
        if let Some(gone) = self.gone.as_mut().filter(|g| g.thing.name() == name) {
            gone.places = places;
        }
    }

    /// The one removed put back in `list`, under a name free there: that name,
    /// and what named it.
    pub(super) fn put_back(&mut self, list: &mut Vec<T>, taken: impl Fn(&[T], &str) -> bool) -> Option<(String, Vec<Option<u32>>, Vec<String>)> {
        let Gone { at, mut thing, places, recipes } = self.gone.take()?;
        let name = free_name(thing.name(), |n| taken(list, n));
        thing.rename(&name);
        self.shown = at.min(list.len());
        list.insert(self.shown, thing);
        Some((name, places, recipes))
    }

    /// The library changed: `problem`, what does not do; else saved by `save`.
    /// Returned, to be told elsewhere: that it was not, the window not open to
    /// say it (closed on a name typed, or changed from another one).
    #[must_use]
    pub(super) fn changed(&mut self, problem: Option<String>, save: impl FnOnce(&Path) -> anyhow::Result<()>) -> Option<String> {
        self.error = problem;
        if self.error.is_none()
            && let Some(path) = &self.path
            && let Err(e) = save(path)
        {
            let e = format!("{e:#}");
            self.error = Some(super::in_words(&e));
            return (!self.open).then_some(e);
        }
        None
    }
}

/// What a thing named so is now: another name, or gone. In the order it came.
pub(super) type Names = Vec<(String, Option<String>)>;

/// One removed, to be put back while its window is open: its place in the
/// list, the frames that named it (none: the roll), the recipes that did.
pub(super) struct Gone<T> {
    pub(super) at: usize,
    pub(super) thing: T,
    pub(super) places: Vec<Option<u32>>,
    pub(super) recipes: Vec<String>,
}

/// That `name` was removed, at the bottom of `list`, always in view, which is
/// cut by as much (`about`: under the pointer); whether it is put back.
pub(super) fn gone(ui: &mut egui::Ui, list: &mut egui::Rect, name: &str, about: &str) -> bool {
    let (above, below) = list.split_top_bottom_at_y(list.bottom() - GONE);
    *list = above;
    ui.scope_builder(egui::UiBuilder::new().max_rect(below.with_max_x(below.right() - look::GAP)), |ui| {
        ui.separator();
        ui.add(egui::Label::new(tr!("“{}” removed", name)).truncate()).on_hover_text(about);
        ui.button(tr!("Put back")).clicked()
    })
    .inner
}

/// The room of what is said of one removed.
const GONE: f32 = 64.0;

/// A name not `taken` yet: `base`, else `base 2`, `base 3`…
pub(super) fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| !taken(n)).expect("a free name")
}

/// The room left, cut in two: `width` for the first, a line between them.
pub(super) fn columns(ui: &egui::Ui, room: egui::Rect, width: f32) -> (egui::Rect, egui::Rect) {
    let at = room.left() + width + look::GAP;
    ui.painter().vline(at, room.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
    (egui::Rect::from_min_max(room.min, egui::pos2(at - look::GAP, room.bottom())), egui::Rect::from_min_max(egui::pos2(at + look::GAP, room.top()), room.max))
}

/// Draw `content` in `rect`, scrolled when it is taller.
pub(super) fn column<T>(ui: &mut egui::Ui, id: &str, rect: egui::Rect, content: impl FnOnce(&mut egui::Ui) -> T) -> T {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).max_height(rect.height()).show(ui, |ui| content(ui)).inner
    })
    .inner
}

/// What a card's click asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Show,
    Duplicate,
    Remove,
}

/// A thing of the list.
pub(super) struct Card<'a> {
    pub(super) name: &'a str,
    /// Under its name, small.
    pub(super) lines: Vec<String>,
    pub(super) chosen: bool,
    /// Why it cannot be removed.
    pub(super) kept: Option<&'a str>,
}

/// What draws a card's picture, in the room given.
pub(super) type Picture<'a> = &'a dyn Fn(&egui::Painter, egui::Rect);

/// The room of a card's picture, points.
pub(super) const PICTURE: f32 = 40.0;

/// `card` drawn, a picture under its name by `picture` in the room given
/// when there is one; its icons while chosen or under the pointer.
pub(super) fn card(ui: &mut egui::Ui, card: &Card<'_>, picture: Option<Picture<'_>>) -> Option<Asked> {
    let (line, small) = (18.0, 14.0);
    let height = 2.0 * look::GAP + line + small * card.lines.len() as f32 + if picture.is_some() { PICTURE + look::TIGHT } else { 0.0 };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, card.chosen, card.name));
    let over = ui.rect_contains_pointer(rect);
    let v = ui.visuals();
    let (fill, color, weak) = match (card.chosen, over || r.has_focus()) {
        (true, _) => (v.selection.bg_fill, v.selection.stroke.color, v.selection.stroke.color),
        (_, true) => (v.widgets.hovered.weak_bg_fill, v.text_color(), v.text_color()),
        _ => (v.faint_bg_color, v.text_color(), v.weak_text_color()),
    };
    let icons = card.chosen || over;
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, look::CORNER, fill);
    let inner = rect.shrink(look::GAP);
    // Under the icons, the name is cut.
    let room = inner.with_max_x(inner.right() - if icons { 2.0 * icons::SIZE + look::TIGHT } else { 0.0 });
    p.with_clip_rect(room.intersect(p.clip_rect())).text(inner.min, egui::Align2::LEFT_TOP, card.name, egui::FontId::proportional(look::TEXT), color);
    let mut y = inner.top() + line;
    if let Some(picture) = picture {
        picture(&p, egui::Rect::from_min_size(egui::pos2(inner.left(), y + look::TIGHT / 2.0), egui::vec2(inner.width(), PICTURE)));
        y += PICTURE + look::TIGHT;
    }
    for text in &card.lines {
        p.text(egui::pos2(inner.left(), y), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(look::SMALL), weak);
        y += small;
    }
    let mut asked = r.clicked().then_some(Asked::Show);
    if icons {
        let at = egui::Rect::from_min_size(egui::pos2(inner.right() - 2.0 * icons::SIZE, inner.top() - 2.0), egui::vec2(2.0 * icons::SIZE, icons::SIZE));
        // A child of its own: the next card's place does not move.
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)));
        {
            let ui = &mut ui;
            ui.spacing_mut().item_spacing.x = 0.0;
            if card.chosen {
                ui.visuals_mut().widgets.inactive.fg_stroke.color = color;
            }
            if icons::button(ui, Icon::Duplicate, &tr!("Duplicate {}", card.name), tr!("Duplicate")).clicked() {
                asked = Some(Asked::Duplicate);
            }
            let remove = ui.add_enabled(card.kept.is_none(), |ui: &mut egui::Ui| icons::button(ui, Icon::Trash, &tr!("Remove {}", card.name), card.kept.unwrap_or(tr!("Remove"))));
            if remove.clicked() {
                asked = Some(Asked::Remove);
            }
        }
    }
    asked
}
