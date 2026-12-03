//! The window. Edits change a draft; the draft is written once, 300 ms after
//! the last change and only while no mouse button is held, so dragging a bar
//! costs at most one flash write per value.

use std::time::{Duration, Instant};

use anyhow::Result;
use eframe::egui::{
    self, Color32, CornerRadius, Mesh, Pos2, Response, RichText, Sense, Shape, Stroke, Vec2,
    ecolor::Hsva,
};
use hidapi::HidApi;

use crate::config::Config;
use crate::device::{Keyboard, Lighting, MAX_EFFECT};

const DEBOUNCE: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_secs(2);

/// (name, hue, sat) on the keyboard's 0-255 scale.
const SWATCHES: &[(&str, u8, u8)] = &[
    ("Red", 0, 255),
    ("Orange", 21, 255),
    ("Yellow", 43, 255),
    ("Green", 85, 255),
    ("Cyan", 128, 255),
    ("Blue", 170, 255),
    ("Purple", 191, 255),
    ("Pink", 224, 200),
    ("White", 0, 0),
];

pub fn run(cfg: Config) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rklight")
            .with_app_id("rklight")
            .with_inner_size([440.0, 620.0])
            .with_min_inner_size([360.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "rklight",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(App::new(cfg)?))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

struct App {
    api: HidApi,
    kb: Option<Keyboard>,
    cfg: Config,
    /// What the controls show.
    draft: Lighting,
    /// When the draft last changed without being written.
    pending: Option<Instant>,
    last_poll: Instant,
    error: Option<String>,
    note: Option<String>,
    new_profile: String,
    effect_name: String,
}

fn color(hue: u8, sat: u8, value: f32) -> Color32 {
    Hsva::new(hue as f32 / 256.0, sat as f32 / 255.0, value, 1.0).into()
}

impl App {
    fn new(cfg: Config) -> Result<Self> {
        let mut app = Self {
            api: HidApi::new()?,
            kb: None,
            draft: cfg.original.unwrap_or(Lighting { brightness: 153, effect: 1, speed: 128, hue: 170, sat: 255 }),
            cfg,
            pending: None,
            last_poll: Instant::now(),
            error: None,
            note: None,
            new_profile: String::new(),
            effect_name: String::new(),
        };
        app.connect();
        Ok(app)
    }

    fn connect(&mut self) {
        let res = Keyboard::open(&mut self.api).and_then(|kb| {
            let now = kb.read()?;
            if self.cfg.backup_once(now)? {
                self.note = Some("Saved these settings as your original.".into());
            }
            Ok((kb, now))
        });
        match res {
            Ok((kb, now)) => {
                self.kb = Some(kb);
                self.draft = now;
                self.pending = None;
                self.error = None;
                self.sync_effect_name();
            }
            Err(e) => {
                self.kb = None;
                self.error = Some(format!("{e:#}"));
            }
        }
    }

    fn sync_effect_name(&mut self) {
        self.effect_name = self.cfg.effect_names.get(&self.draft.effect).cloned().unwrap_or_default();
    }

    fn write(&mut self, target: Lighting) {
        self.pending = None;
        let Some(kb) = &self.kb else { return };
        match kb.apply(target).and_then(|_| kb.read()) {
            Ok(now) => self.draft = now,
            Err(e) => {
                self.kb = None;
                self.error = Some(format!("{e:#}"));
            }
        }
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.error = Some(format!("{e:#}"));
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if let Some(since) = self.pending {
            let held = ctx.input(|i| i.pointer.any_down());
            let left = DEBOUNCE.saturating_sub(since.elapsed());
            if !held && left.is_zero() {
                self.write(self.draft);
            } else {
                ctx.request_repaint_after(left.max(Duration::from_millis(50)));
            }
        }
        if self.last_poll.elapsed() >= POLL {
            self.last_poll = Instant::now();
            if self.kb.is_none() {
                self.connect();
            } else if !Keyboard::present(&mut self.api) {
                self.kb = None;
                self.error = Some("Keyboard unplugged.".into());
            }
        }
        ctx.request_repaint_after(POLL);
    }
}

/// A bar filled with `fill(t)` for t in 0..1, with a round handle at `value`.
fn gradient_bar(ui: &mut egui::Ui, value: &mut u8, fill: impl Fn(f32) -> Color32) -> Response {
    let height = 22.0;
    let (rect, mut resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click_and_drag());
    let track = rect.shrink2(Vec2::new(height / 2.0, 5.0));

    if let Some(p) = resp.interact_pointer_pos() {
        let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let v = (t * 255.0).round() as u8;
        if v != *value {
            *value = v;
            resp.mark_changed();
        }
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if scroll != 0.0 {
            let v = (*value as f32 + scroll.signum() * 4.0).clamp(0.0, 255.0) as u8;
            if v != *value {
                *value = v;
                resp.mark_changed();
            }
        }
    }

    let painter = ui.painter();
    let mut mesh = Mesh::default();
    const STEPS: usize = 48;
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let x = track.left() + t * track.width();
        let c = fill(t);
        mesh.colored_vertex(Pos2::new(x, track.top()), c);
        mesh.colored_vertex(Pos2::new(x, track.bottom()), c);
        if i > 0 {
            let b = (i * 2) as u32;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b, b + 1);
        }
    }
    painter.add(Shape::mesh(mesh));

    let t = *value as f32 / 255.0;
    let center = Pos2::new(track.left() + t * track.width(), rect.center().y);
    let ring = if resp.hovered() || resp.dragged() { Color32::WHITE } else { Color32::from_gray(220) };
    painter.circle(center, height / 2.0 - 1.0, fill(t), Stroke::new(2.5, ring));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn label_row(ui: &mut egui::Ui, label: &str, value: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).monospace().weak());
        });
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let d = self.draft;
            let connected = self.kb.is_some();

            // Preview + connection status.
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
            let glow = color(d.hue, d.sat, 0.25 + 0.75 * d.brightness as f32 / 255.0);
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(10), if connected { glow } else { Color32::from_gray(40) });
            let ink = if connected && Hsva::from(glow).v > 0.6 && d.sat < 140 { Color32::BLACK } else { Color32::WHITE };
            p.text(
                rect.left_top() + Vec2::new(14.0, 12.0),
                egui::Align2::LEFT_TOP,
                "RK65",
                egui::FontId::proportional(22.0),
                ink,
            );
            let status = if connected {
                self.cfg.effect_label(d.effect)
            } else {
                "Not connected".into()
            };
            p.text(
                rect.left_bottom() + Vec2::new(14.0, -12.0),
                egui::Align2::LEFT_BOTTOM,
                status,
                egui::FontId::proportional(14.0),
                ink,
            );
            if self.pending.is_some() {
                p.text(
                    rect.right_bottom() + Vec2::new(-14.0, -12.0),
                    egui::Align2::RIGHT_BOTTOM,
                    "applying…",
                    egui::FontId::proportional(12.0),
                    ink,
                );
            }

            if let Some(err) = &self.error {
                ui.colored_label(Color32::from_rgb(255, 140, 120), err);
                if err.contains("udev") || err.contains("Permission") || err.contains("open") {
                    ui.label(RichText::new("Install the udev rule from the README, then replug.").weak());
                }
            }
            if let Some(note) = &self.note {
                ui.label(RichText::new(note).weak());
            }

            let mut changed = false;
            ui.add_enabled_ui(connected, |ui| {
                ui.add_space(4.0);

                // Colour.
                label_row(ui, "Colour", format!("hue {} · sat {}", d.hue, d.sat));
                ui.horizontal_wrapped(|ui| {
                    for &(name, h, s) in SWATCHES {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        let selected = self.draft.hue == h && self.draft.sat == s;
                        let stroke = if selected {
                            Stroke::new(2.5, Color32::WHITE)
                        } else if resp.hovered() {
                            Stroke::new(1.5, Color32::from_gray(180))
                        } else {
                            Stroke::new(1.0, Color32::from_gray(70))
                        };
                        ui.painter().circle(r.center(), 11.0, color(h, s, 1.0), stroke);
                        if resp.on_hover_text(name).clicked() {
                            self.draft.hue = h;
                            self.draft.sat = s;
                            changed = true;
                        }
                    }
                });
                let sat = self.draft.sat;
                changed |= gradient_bar(ui, &mut self.draft.hue, |t| {
                    color((t * 255.0) as u8, sat.max(160), 1.0)
                })
                .on_hover_text("Hue")
                .changed();
                let hue = self.draft.hue;
                changed |= gradient_bar(ui, &mut self.draft.sat, |t| color(hue, (t * 255.0) as u8, 1.0))
                    .on_hover_text("Saturation")
                    .changed();

                ui.add_space(6.0);
                label_row(ui, "Brightness", format!("{}%", (d.brightness as u32 * 100 + 127) / 255));
                let (hue, sat) = (self.draft.hue, self.draft.sat);
                changed |= gradient_bar(ui, &mut self.draft.brightness, |t| color(hue, sat, t)).changed();

                ui.add_space(6.0);
                label_row(ui, "Speed", format!("{}", d.speed));
                changed |= gradient_bar(ui, &mut self.draft.speed, |t| Color32::from_gray((50.0 + t * 150.0) as u8))
                    .changed();

                ui.add_space(6.0);
                label_row(ui, "Effect", format!("{} of {MAX_EFFECT}", d.effect));
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.draft.effect > 0, egui::Button::new("⏴")).clicked() {
                        self.draft.effect -= 1;
                        changed = true;
                    }
                    let mut picked = self.draft.effect;
                    egui::ComboBox::from_id_salt("effect")
                        .width(ui.available_width() - 40.0)
                        .selected_text(self.cfg.effect_label(picked))
                        .show_ui(ui, |ui| {
                            for n in 0..=MAX_EFFECT {
                                ui.selectable_value(&mut picked, n, self.cfg.effect_label(n));
                            }
                        });
                    if picked != self.draft.effect {
                        self.draft.effect = picked;
                        changed = true;
                    }
                    if ui.add_enabled(self.draft.effect < MAX_EFFECT, egui::Button::new("⏵")).clicked() {
                        self.draft.effect += 1;
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.effect_name)
                            .hint_text("Name this effect")
                            .desired_width(ui.available_width() - 60.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Name").clicked() || enter {
                        let name = self.effect_name.trim().to_string();
                        if name.is_empty() {
                            self.cfg.effect_names.remove(&self.draft.effect);
                        } else {
                            self.cfg.effect_names.insert(self.draft.effect, name);
                        }
                        self.save_cfg();
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("Profiles").strong());
                let mut apply = None;
                let mut delete = None;
                ui.horizontal_wrapped(|ui| {
                    for (name, l) in &self.cfg.profiles {
                        let active = *l == self.draft;
                        let chip = egui::Button::new(name.as_str()).selected(active);
                        let r = ui.add(chip).on_hover_text("Click to apply, right-click to delete");
                        if r.clicked() {
                            apply = Some(*l);
                        }
                        r.context_menu(|ui| {
                            if ui.button("Delete").clicked() {
                                delete = Some(name.clone());
                            }
                        });
                    }
                    if self.cfg.profiles.is_empty() {
                        ui.label(RichText::new("None yet. Save the current lighting as one below.").weak());
                    }
                });
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.new_profile)
                            .hint_text("New profile name")
                            .desired_width(ui.available_width() - 110.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let name = self.new_profile.trim().to_string();
                    if ui.add_enabled(!name.is_empty(), egui::Button::new("Save current")).clicked()
                        || (enter && !name.is_empty())
                    {
                        self.cfg.profiles.insert(name, self.draft);
                        self.new_profile.clear();
                        self.save_cfg();
                    }
                });
                if let Some(l) = apply {
                    self.write(l);
                    self.sync_effect_name();
                }
                if let Some(name) = delete {
                    self.cfg.profiles.remove(&name);
                    self.save_cfg();
                }

                ui.add_space(4.0);
                if let Some(orig) = self.cfg.original {
                    let r = ui
                        .add_enabled(orig != self.draft, egui::Button::new("Restore original"))
                        .on_hover_text(format!(
                            "brightness {}, effect {}, speed {}, hue {}, sat {}",
                            orig.brightness, orig.effect, orig.speed, orig.hue, orig.sat
                        ));
                    if r.clicked() {
                        self.write(orig);
                        self.sync_effect_name();
                    }
                }
            });

            if changed {
                self.pending = Some(Instant::now());
                self.note = None;
                self.sync_effect_name();
                ctx.request_repaint_after(DEBOUNCE);
            }
        });
    }
}
