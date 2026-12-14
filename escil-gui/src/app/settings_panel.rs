//! The Settings tab: the roll's settings, the selected frame's, the
//! export's (all written to `escil.toml`).

use super::{round, slider, value_text, App};
use eframe::egui;
use escil_roll::convert;
use escil_roll::settings::{ColorSpaceArg, ConvertArgs, OutFormat};

/// A slider setting: its option, its label and range, how to read it.
struct Control {
    key: &'static str,
    label: &'static str,
    range: std::ops::RangeInclusive<f32>,
    get: fn(&ConvertArgs) -> f32,
    /// Shown for the selected frame too.
    per_frame: bool,
}

const CONTROLS: &[Control] = &[
    Control { key: "contrast", label: "Contrast", range: -1.0..=1.0, get: |a| a.contrast, per_frame: true },
    Control { key: "saturation", label: "Saturation", range: -1.0..=1.0, get: |a| a.saturation, per_frame: true },
    Control { key: "local", label: "Local tone", range: 0.0..=1.0, get: |a| a.local, per_frame: true },
    Control { key: "shoulder", label: "Shoulder", range: 0.0..=1.0, get: |a| a.shoulder, per_frame: true },
    Control { key: "grain", label: "Grain", range: 0.0..=1.0, get: |a| a.grain, per_frame: true },
    Control { key: "color-noise", label: "Color noise", range: 0.0..=1.0, get: |a| a.color_noise, per_frame: true },
    Control { key: "sharpen", label: "Sharpen", range: 0.0..=2.0, get: |a| a.sharpen, per_frame: true },
    Control { key: "adapt", label: "Adapt frames", range: 0.0..=1.0, get: |a| a.adapt, per_frame: false },
];

const ROTATIONS: &[&str] = &["auto", "0", "90", "180", "270"];

impl App {
    /// Set `key` in a settings table: the roll's, or frame `n`'s.
    pub(super) fn set(&mut self, frame: Option<u32>, key: &str, value: Option<toml::Value>) {
        let table = match frame {
            None => &mut self.settings.roll,
            Some(n) => self.settings.frames.entry(n).or_default(),
        };
        match value {
            Some(v) => {
                table.insert(key.to_string(), v);
            }
            None => {
                table.remove(key);
            }
        }
        if let Some(n) = frame
            && self.settings.frames.get(&n).is_some_and(|t| t.is_empty())
        {
            self.settings.frames.remove(&n);
        }
    }
    pub(super) fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        };
        let roll = res.roll.clone();
        ui.heading("Roll");
        if let Some(an) = &self.analysis {
            ui.label(format!("exposure {:+.2} stops{}", an.analysis.exposure, if roll.exposure.0.is_none() { " (auto)" } else { "" }));
            if let (Some(w), Some(h)) = an.size {
                ui.label(format!("picture {w:.1} x {h:.1} mm"));
            }
        }
        let auto_exposure = self.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
        let mut changed = false;
        egui::Grid::new("roll").num_columns(3).show(ui, |ui| {
            // Exposure: auto, or stops.
            let exposure = ui.label("Exposure");
            let mut auto = roll.exposure.0.is_none();
            let mut stops = roll.exposure.0.unwrap_or(auto_exposure);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut auto, "auto").changed() {
                    let v = if auto { None } else { Some(toml::Value::Float(round(stops))) };
                    self.set(None, "exposure", v);
                    changed = true;
                }
                if ui.add_enabled(!auto, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).labelled_by(exposure.id).changed() {
                    self.set(None, "exposure", Some(toml::Value::Float(round(stops))));
                    changed = true;
                }
            });
            ui.end_row();
            for c in CONTROLS {
                let mut v = (c.get)(&roll);
                let label = ui.label(c.label);
                if ui.add(slider(&mut v, c.range.clone())).labelled_by(label.id).changed() {
                    self.set(None, c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                if self.settings.roll.contains_key(c.key) && ui.small_button("↺").on_hover_text("Default").clicked() {
                    self.set(None, c.key, None);
                    changed = true;
                }
                ui.end_row();
            }
            let combo_label = ui.label("Rotate");
            let current = self.settings.roll.get("rotate").map_or("0".to_string(), value_text);
            egui::ComboBox::from_id_salt("rotate").selected_text(&current).show_ui(ui, |ui| {
                for r in ROTATIONS {
                    if ui.selectable_label(current == *r, *r).clicked() {
                        self.set(None, "rotate", (*r != "0").then(|| toml::Value::String(r.to_string())));
                        changed = true;
                    }
                }
            }).response.labelled_by(combo_label.id);
            ui.end_row();
        });
        if changed {
            self.changed(None);
        }
        ui.separator();
        self.frame_panel(ui, auto_exposure);
        ui.separator();
        egui::CollapsingHeader::new("Export").default_open(true).show(ui, |ui| self.export_panel(ui));
    }
    /// The positives' format and the contact sheet: the roll's settings
    /// (saved in escil.toml), which change no preview.
    fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        let format = roll.format.unwrap_or(OutFormat::Tiff);
        let mut set = None;
        egui::Grid::new("export").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label("Format");
            let names = [(OutFormat::Tiff, "TIFF"), (OutFormat::Jpeg, "JPEG"), (OutFormat::Dng, "DNG")];
            let name = |f: OutFormat| names.iter().find(|n| n.0 == f).map_or("", |n| n.1);
            egui::ComboBox::from_id_salt("out-format")
                .selected_text(name(format))
                .show_ui(ui, |ui| {
                    for (f, n) in names {
                        if ui.selectable_label(f == format, n).clicked() {
                            set = Some(("format", (f != OutFormat::Tiff).then(|| toml::Value::String(n.to_lowercase()))));
                        }
                    }
                })
                .response
                .labelled_by(combo_label.id)
                .on_hover_text("DNG: linear, before the tone curve, for raw converters");
            ui.end_row();
            if format != OutFormat::Dng {
                let combo_label = ui.label("Color space");
                let spaces = [(ColorSpaceArg::Srgb, "sRGB", "srgb"), (ColorSpaceArg::AdobeRgb, "Adobe RGB", "adobe-rgb"), (ColorSpaceArg::Prophoto, "ProPhoto", "prophoto")];
                let now = spaces.iter().find(|s| s.0 == roll.color_space).map_or("", |s| s.1);
                egui::ComboBox::from_id_salt("color-space")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (c, n, key) in spaces {
                            if ui.selectable_label(c == roll.color_space, n).clicked() {
                                set = Some(("color-space", (c != ColorSpaceArg::Srgb).then(|| toml::Value::String(key.into()))));
                            }
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text("Wider spaces keep saturated colors sRGB clips: for 16-bit TIFF and editing");
                ui.end_row();
            }
            match format {
                OutFormat::Tiff => {
                    let combo_label = ui.label("Bits");
                    egui::ComboBox::from_id_salt("output-depth")
                        .selected_text(roll.output_depth.to_string())
                        .show_ui(ui, |ui| {
                            for d in [8u8, 16] {
                                if ui.selectable_label(roll.output_depth == d, d.to_string()).clicked() {
                                    set = Some(("output-depth", (d != 16).then_some(toml::Value::Integer(d as i64))));
                                }
                            }
                        })
                        .response
                        .labelled_by(combo_label.id);
                    ui.end_row();
                }
                OutFormat::Jpeg => {
                    let label = ui.label("Quality");
                    let mut q = roll.jpeg_quality as f32;
                    if ui.add(slider(&mut q, 50.0..=100.0).step_by(1.0).fixed_decimals(0)).labelled_by(label.id).changed() {
                        set = Some(("jpeg-quality", Some(toml::Value::Integer(q.round() as i64))));
                    }
                    ui.end_row();
                }
                OutFormat::Dng => {}
            }
            if format != OutFormat::Dng {
                let mut on = roll.resize.is_some();
                let check = ui.checkbox(&mut on, "Reduce to");
                if check.changed() {
                    set = Some(("resize", on.then_some(toml::Value::Integer(3000))));
                }
                ui.horizontal(|ui| {
                    let mut px = roll.resize.unwrap_or(3000);
                    if ui.add_enabled(on, egui::DragValue::new(&mut px).range(16..=20000).speed(10).suffix(" px")).labelled_by(check.id).changed() {
                        set = Some(("resize", Some(toml::Value::Integer(px as i64))));
                    }
                    ui.label("long edge");
                });
                ui.end_row();
            }
            let label = ui.label("Copies");
            let mut text = self.extra_text.clone().unwrap_or_else(|| {
                self.settings.roll.get("extra").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
            });
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text("jpeg:2048"))
                .labelled_by(label.id)
                .on_hover_text("Reduced copies next to each positive, FORMAT:PX (jpeg or tiff, long edge), comma-separated");
            if r.changed() {
                let items: Vec<&str> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if items.iter().all(|i| escil_roll::settings::parse_extra(i).is_ok()) {
                    let v = (!items.is_empty()).then(|| toml::Value::Array(items.iter().map(|s| toml::Value::String(s.to_string())).collect()));
                    set = Some(("extra", v));
                }
                self.extra_text = Some(text);
            } else if r.lost_focus() {
                self.extra_text = None;
            }
            ui.end_row();
            ui.label("");
            let mut contact = roll.contact_sheet;
            let check = ui.checkbox(&mut contact, "Contact sheet").on_hover_text("A one-page PDF of the roll, frames as on the film, with the roll's information");
            if check.changed() {
                set = Some(("contact-sheet", contact.then_some(toml::Value::Boolean(true))));
            }
            ui.end_row();
        });
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        if let Some(dir) = &self.dir {
            let f = &self.roll_frames();
            let mut lines = vec![format!("Into {}/", dir.join("positives").display())];
            if let Some(first) = f.first().and_then(|f| f.output.file_name()) {
                lines.push(format!("as {}…", first.to_string_lossy()));
            }
            let roll = &self.resolved.as_ref().expect("resolved").roll;
            if let Some(c) = convert::contact_path(f, roll).and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned())) {
                lines.push(format!("and {c}"));
            }
            ui.label(egui::RichText::new(lines.join("\n")).weak());
        }
    }
    /// The selected frame's own settings: each one on or off.
    fn frame_panel(&mut self, ui: &mut egui::Ui, roll_exposure: f32) {
        let Some(i) = self.selected else {
            ui.label("Select a frame for its own settings.");
            return;
        };
        let Ok(res) = &self.resolved else { return };
        let n = self.frames[i].number;
        let fa = res.frames.get(&n).cloned().unwrap_or_else(|| res.roll.clone());
        let own = self.settings.frames.get(&n).cloned().unwrap_or_default();
        ui.heading(format!("Frame {n}"));
        if let Some(e) = &self.frames[i].error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if let Some(s) = self.frames[i].measured.as_ref().and_then(|m| m.skew) {
            ui.label(format!("straightened {:+.2}° / {:+.2}°", -s.horizontal, -s.vertical));
        }
        if let Some((l, t, w, h)) = fa.picture {
            ui.horizontal(|ui| {
                ui.label(format!("picture by hand {w:.1} x {h:.1} mm"))
                    .on_hover_text(format!("at {l:.1}, {t:.1} mm in the straightened scan; drawn in the Negative view"));
                if ui.button("Reset crop").clicked() {
                    self.set(Some(n), "picture", None);
                    self.changed(Some(i));
                }
            });
        }
        let frame_exposure = self.analysis.as_ref().map_or(roll_exposure, |a| a.of_frame(self.item_of(i)).exposure);
        let mut changed = false;
        egui::Grid::new("frame").num_columns(2).show(ui, |ui| {
            let mut on = own.contains_key("exposure");
            let mut stops = fa.exposure.0.filter(|_| on).unwrap_or(frame_exposure);
            let check = ui.checkbox(&mut on, "Exposure");
            if check.changed() {
                self.set(Some(n), "exposure", on.then(|| toml::Value::Float(round(stops))));
                changed = true;
            }
            if ui.add_enabled(on, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).labelled_by(check.id).changed() {
                self.set(Some(n), "exposure", Some(toml::Value::Float(round(stops))));
                changed = true;
            }
            ui.end_row();
            for c in CONTROLS.iter().filter(|c| c.per_frame) {
                let mut on = own.contains_key(c.key);
                let mut v = (c.get)(&fa);
                let check = ui.checkbox(&mut on, c.label);
                if check.changed() {
                    self.set(Some(n), c.key, on.then(|| toml::Value::Float(round(v))));
                    changed = true;
                }
                if ui.add_enabled(on, slider(&mut v, c.range.clone())).labelled_by(check.id).changed() {
                    self.set(Some(n), c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                ui.end_row();
            }
            let mut on = own.contains_key("rotate");
            let current = own.get("rotate").map_or("0".to_string(), value_text);
            let check = ui.checkbox(&mut on, "Rotate");
            if check.changed() {
                self.set(Some(n), "rotate", on.then(|| toml::Value::String(current.clone())));
                changed = true;
            }
            ui.add_enabled_ui(on, |ui| {
                egui::ComboBox::from_id_salt("frame-rotate").selected_text(&current).show_ui(ui, |ui| {
                    for r in &ROTATIONS[1..] {
                        if ui.selectable_label(current == *r, *r).clicked() {
                            self.set(Some(n), "rotate", Some(toml::Value::String(r.to_string())));
                            changed = true;
                        }
                    }
                }).response.labelled_by(check.id);
            });
            ui.end_row();
        });
        if changed {
            // Only this frame's preview changes (the roll's analysis runs
            // again anyway: it places the frame's own rotation).
            self.changed(Some(i));
        }
    }
}
