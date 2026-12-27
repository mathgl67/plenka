// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The point curve's rows: its graph (`app/curve.rs`), and the curves to
//! choose from, the classic ones and the user's.

use super::*;

/// The curve's graph at most, points.
const CURVE_MAX: f32 = 300.0;

/// Whether the curve's graph is shown (remembered).
fn graph_open(ui: &egui::Ui) -> bool {
    ui.data_mut(|d| *d.get_persisted_mut_or(egui::Id::unique("curve-graph"), false))
}

/// The curve's button: its graph shown or folded.
pub(super) fn graph_button(ui: &mut egui::Ui) {
    let open = graph_open(ui);
    let button = ui.add(egui::Button::selectable(open, tr!("Graph")).frame_when_inactive(true));
    if button.on_hover_text(tr!("Show or fold the curve's graph, to draw it")).clicked() {
        ui.data_mut(|d| d.insert_persisted(egui::Id::unique("curve-graph"), !open));
    }
}

impl App {
    /// Under the curve's row: its graph when it is unfolded
    /// ([`graph_button`]), as wide as the panel, the frame's histogram
    /// behind (the roll's: all its frames'); then what keeps a curve drawn
    /// among the user's. The setting's new value when it changed.
    pub(super) fn curve_graph(&mut self, ui: &mut egui::Ui, args: &ConvertArgs, frame: Option<u32>, label: egui::Id) -> Option<Option<toml::Value>> {
        let curve = args.curve.clone().unwrap_or_default();
        let open = graph_open(ui);
        let mut out = None;
        if open {
            let hist = match frame {
                Some(n) => self.frames.iter().find(|f| f.number == n).and_then(|f| f.histogram.clone()),
                None => Histogram::mean(&self.frames.iter().filter_map(|f| f.histogram.as_ref()).collect::<Vec<_>>()),
            }
            .map(|h| h.luma);
            let side = (ui.available_width() - SCROLL_GAP).min(CURVE_MAX);
            let hint = CONTROLS.iter().find(|c| c.key == "curve").map_or("", |c| t(c.hint));
            out = crate::app::curve::editor(ui, side, &curve, hist.as_deref(), &mut self.panel.curve_drag, label, hint).map(|new| (frame.is_some() || !new.is_identity()).then(|| toml::Value::String(new.text())));
        }
        if open || curve.name_of().is_none() {
            self.curve_keeping(ui, &curve);
        }
        out
    }

    /// The curves to choose from (the classic ones, then the user's), the
    /// one shown matching `curve`. A choice sets `out`: a classic curve by
    /// its name, the user's by its points.
    pub(super) fn curve_presets(&mut self, ui: &mut egui::Ui, curve: &plenka_filmscan::curve::Curve, frame: Option<u32>, out: &mut Option<Option<toml::Value>>) {
        let classic = curve.name_of();
        let mine = self.curves.name_of(curve).map(str::to_string);
        let shown = match (classic, &mine) {
            (Some(id), _) => crate::app::curve::NAMES.iter().find(|n| n.0 == id).map_or(id.to_string(), |n| t(n.1).to_string()),
            (None, Some(name)) => name.clone(),
            (None, None) => tr!("custom").to_string(),
        };
        let mut chosen: Option<toml::Value> = None;
        // As far as a number's row goes, less the graph's button beside it. The
        // list is cut to the room it is given: all of the row's, without this.
        let graph = egui::WidgetText::from(tr!("Graph")).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button).size().x + 2.0 * ui.spacing().button_padding.x;
        let width = (ui.spacing().slider_width + super::VALUE_W - graph).max(48.0);
        let r = ui.scope(|ui| {
            ui.set_max_width(width);
            egui::ComboBox::from_id_salt(("curve-preset", frame))
                .selected_text(shown)
                .width(width)
                .truncate()
                // Tall enough for the classic curves and a few of the user's
                // without scrolling.
                .height(480.0)
                .show_ui(ui, |ui| {
                    for &(id, name) in crate::app::curve::NAMES {
                        if ui.selectable_label(classic == Some(id), t(name)).clicked() {
                            chosen = Some(toml::Value::String(id.to_string()));
                        }
                    }
                    if !self.curves.list.is_empty() {
                        ui.separator();
                    }
                    for (name, c) in &self.curves.list {
                        if ui.selectable_label(mine.as_deref() == Some(name), name).clicked() {
                            chosen = Some(toml::Value::String(c.text()));
                        }
                    }
                })
                .response
        })
        .inner;
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), tr!("Preset")));
        r.on_hover_text(tr!("Classic curves, and yours (kept in your configuration folder)"));
        if let Some(v) = chosen {
            let identity = v.as_str().is_some_and(|s| plenka_filmscan::curve::Curve::parse(s).is_ok_and(|c| c.is_identity()));
            *out = Some((frame.is_some() || !identity).then_some(v));
        }
    }

    /// The curve shown kept under a name, or the user's own removed.
    fn curve_keeping(&mut self, ui: &mut egui::Ui, curve: &plenka_filmscan::curve::Curve) {
        let mine = self.curves.name_of(curve).map(str::to_string);
        if self.panel.curve_name.is_none() {
            ui.horizontal(|ui| {
                if ui.button(tr!("Save…")).on_hover_text(tr!("Keep this curve under a name, for any roll")).clicked() {
                    self.panel.curve_name = Some(mine.clone().unwrap_or_default());
                    self.panel.curve_error = None;
                }
                if let Some(name) = mine.as_deref()
                    && ui.button(tr!("Remove")).on_hover_text(tr!("Remove {} from your curves", name)).clicked()
                {
                    self.curves.remove(name);
                    self.save_curves();
                }
            });
        }
        if let Some(mut name) = self.panel.curve_name.take() {
            let mut keep = true;
            ui.horizontal(|ui| {
                let label = ui.label(tr!("Name"));
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(100.0)).labelled_by(label.id);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(tr!("Save")).clicked() || enter {
                    match self.curves.set(name.trim(), curve) {
                        Ok(()) => {
                            self.save_curves();
                            keep = false;
                        }
                        Err(e) => self.panel.curve_error = Some(format!("{e:#}")),
                    }
                }
                if ui.button(tr!("Cancel")).clicked() {
                    keep = false;
                }
            });
            if keep {
                self.panel.curve_name = Some(name);
                if let Some(e) = &self.panel.curve_error {
                    notice::error(ui, e.clone());
                }
            } else {
                self.panel.curve_error = None;
            }
        }
    }

    /// The user's curves written to their file, if they have one.
    fn save_curves(&mut self) {
        let Some(path) = self.curves_path.clone() else { return };
        match self.curves.save(&path) {
            Ok(()) => self.log.push(format!("saved {}", path.display())),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }
}
