//! The window ("Filmstrip" design). Edits change a draft; the draft is written
//! once, 300 ms after the last change and only while no mouse button is held,
//! so dragging a bar costs at most one flash write per value.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use anyhow::Result;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2,
    Rect, Response, Sense, Stroke, StrokeKind, Vec2, epaint::RectShape,
};
use hidapi::HidApi;

use crate::config::Config;
use crate::device::{Keyboard, Lighting, MAX_EFFECT};
use crate::effects::{self, Colour, Sim};

const DEBOUNCE: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_secs(2);
const EFFECTS: i32 = MAX_EFFECT as i32 + 1;

// Palette.
const BG: Color32 = Color32::from_rgb(0x11, 0x12, 0x15);
const CARD: Color32 = Color32::from_rgb(0x16, 0x17, 0x1B);
const PANEL: Color32 = Color32::from_rgb(0x17, 0x18, 0x1C);
const PILL: Color32 = Color32::from_rgb(0x18, 0x19, 0x1D);
const RAISED: Color32 = Color32::from_rgb(0x1B, 0x1C, 0x21);
const KEY: Color32 = Color32::from_rgb(0x1D, 0x1E, 0x23);
const TRACK: Color32 = Color32::from_rgb(0x1F, 0x20, 0x25);
const LINE: Color32 = Color32::from_rgb(0x24, 0x26, 0x2C);
const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE9, 0xEC);
const MUTED: Color32 = Color32::from_rgb(0x8E, 0x92, 0x9A);
const KNOB: Color32 = Color32::from_rgb(0xF4, 0xF5, 0xF7);
const OK: Color32 = Color32::from_rgb(0x3D, 0xBE, 0x7B);

/// Preset colours: (name, hue in degrees, saturation in percent).
const SWATCHES: &[(&str, f32, f32)] = &[
    ("Red", 0.0, 100.0),
    ("Orange", 28.0, 100.0),
    ("Yellow", 52.0, 100.0),
    ("Green", 135.0, 80.0),
    ("Cyan", 186.0, 90.0),
    ("Blue", 220.0, 90.0),
    ("Purple", 272.0, 75.0),
    ("Pink", 328.0, 85.0),
    ("White", 0.0, 0.0),
];

/// RK65 layout: (legend, width in key units, matrix column), 16 units per row;
/// the matrix row is the row index. Matrix positions come from RK's R65
/// firmware source and pick the key's LED in the effect simulator. Two keys
/// have no LED there (the top-right key and the right Ctrl, which the 2024
/// board lacks), so they borrow their neighbour's: PgDn's and Fn's.
const LAYOUT: [&[(&str, f32, u8)]; 5] = [
    &[("Esc", 1., 0), ("1", 1., 1), ("2", 1., 2), ("3", 1., 3), ("4", 1., 4), ("5", 1., 5), ("6", 1., 6), ("7", 1., 7), ("8", 1., 8), ("9", 1., 9), ("0", 1., 10), ("-", 1., 11), ("=", 1., 12), ("Bksp", 2., 13), ("PgUp", 1., 14)],
    &[("Tab", 1.5, 0), ("Q", 1., 1), ("W", 1., 2), ("E", 1., 3), ("R", 1., 4), ("T", 1., 5), ("Y", 1., 6), ("U", 1., 7), ("I", 1., 8), ("O", 1., 9), ("P", 1., 10), ("[", 1., 11), ("]", 1., 12), ("\\", 1.5, 13), ("PgDn", 1., 14)],
    &[("Caps", 1.75, 0), ("A", 1., 1), ("S", 1., 2), ("D", 1., 3), ("F", 1., 4), ("G", 1., 5), ("H", 1., 6), ("J", 1., 7), ("K", 1., 8), ("L", 1., 9), (";", 1., 10), ("'", 1., 11), ("Enter", 2.25, 13), ("Home", 1., 14)],
    &[("Shift", 2.25, 0), ("Z", 1., 1), ("X", 1., 2), ("C", 1., 3), ("V", 1., 4), ("B", 1., 5), ("N", 1., 6), ("M", 1., 7), (",", 1., 8), (".", 1., 9), ("/", 1., 10), ("Shift", 1.75, 11), ("↑", 1., 13), ("End", 1., 14)],
    &[("Ctrl", 1.25, 0), ("Win", 1.25, 1), ("Alt", 1.25, 2), ("", 6.25, 5), ("Alt", 1., 8), ("Fn", 1., 9), ("Ctrl", 1., 9), ("←", 1., 11), ("↓", 1., 13), ("→", 1., 14)],
];

/// Tile labels: the firmware's names shortened to fit a filmstrip tile.
const SHORT: [&str; 46] = [
    "Off", "Solid", "Alphas", "Grad ↕", "Grad ↔", "Breathe", "Band S", "Band V", "Pinwh. S", "Pinwh. V",
    "Spiral S", "Spiral V", "Cycle", "Cycle ↔", "Cycle ↕", "Chevron", "Out-in", "Out-in ×2", "Pinwheel", "Spiral",
    "Beacon ×2", "Beacon", "Pinwheels", "Raindrop", "Jellybean", "Hue bre.", "Pendulum", "Hue wave", "Px rain", "Px flow",
    "Px fractal", "Heatmap", "Dig. rain", "Simple", "Reactive", "Wide", "Wide ×", "Cross", "Cross ×", "Nexus",
    "Nexus ×", "Splash", "Splash ×", "S. splash", "S. spl. ×", "RK's own",
];

/// The LED a drawn key shows: its own, or its stand-in's (see LAYOUT).
fn key_led(row: usize, col: u8) -> Option<usize> {
    let find = |r: usize, c: u8| effects::LEDS.iter().position(|l| l.row as usize == r && l.col == c);
    find(row, col).or_else(|| if row == 0 && col == 14 { find(1, 14) } else { None })
}

/// Matrix position of a key typed into the window, for the reactive effects.
fn key_matrix(k: egui::Key) -> Option<(u8, u8)> {
    use egui::Key::*;
    let rows: [&[egui::Key]; 5] = [
        &[Escape, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0, Minus, Equals, Backspace, PageUp],
        &[Tab, Q, W, E, R, T, Y, U, I, O, P, OpenBracket, CloseBracket, Backslash, PageDown],
        &[A, S, D, F, G, H, J, K, L, Semicolon, Quote, Enter, Home],
        &[Z, X, C, V, B, N, M, Comma, Period, Slash, ArrowUp, End],
        &[Space, ArrowLeft, ArrowDown, ArrowRight],
    ];
    let cols: [&[u8]; 5] = [
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 14],
        &[5, 11, 13, 14],
    ];
    rows.iter().zip(cols).enumerate().find_map(|(r, (keys, cols))| keys.iter().position(|&x| x == k).map(|i| (r as u8, cols[i])))
}

// ---------- colour helpers ----------

fn hsla(h_deg: f32, s_pct: f32, l_pct: f32, a: f32) -> Color32 {
    let (s, l) = (s_pct / 100.0, l_pct / 100.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h_deg.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let u = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(u(r), u(g), u(b), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn hue_deg(l: &Lighting) -> f32 {
    l.hue as f32 * 360.0 / 256.0
}
fn sat_pct(l: &Lighting) -> f32 {
    l.sat as f32 * 100.0 / 255.0
}
fn deg_to_byte(d: f32) -> u8 {
    ((d / 360.0 * 256.0).round() as i32).rem_euclid(256) as u8
}
fn pct_to_byte(p: f32) -> u8 {
    (p / 100.0 * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Accent colours tinted by the keyboard's light.
struct Accent {
    fg: Color32,
    bg: Color32,
    line: Color32,
}

fn accent(l: &Lighting) -> Accent {
    let (h, s) = (hue_deg(l), sat_pct(l));
    Accent {
        fg: if s < 8.0 { Color32::from_rgb(0xE6, 0xE7, 0xEA) } else { hsla(h, s.min(75.0), 74.0, 1.0) },
        bg: hsla(h, s, 60.0, 0.14),
        line: hsla(h, s, 62.0, 0.45),
    }
}

// ---------- fonts ----------

/// Uses Inter and JetBrains Mono when fontconfig can find them; egui's
/// built-in fonts otherwise. Nothing is bundled, to keep the binary small.
fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let mut add = |family: FontFamily, key: &str, query: &str, base: FontFamily| {
        let mut list = vec![];
        if let Some(data) = find_font(query) {
            defs.font_data.insert(key.into(), Arc::new(data));
            list.push(key.to_string());
        }
        list.extend(defs.families.get(&base).cloned().unwrap_or_default());
        defs.families.insert(family, list);
    };
    add(FontFamily::Proportional, "inter-medium", "Inter:style=Medium", FontFamily::Proportional);
    add(FontFamily::Name("semibold".into()), "inter-semibold", "Inter:style=SemiBold", FontFamily::Proportional);
    add(FontFamily::Monospace, "jbmono", "JetBrains Mono:style=Medium", FontFamily::Monospace);
    ctx.set_fonts(defs);
}

fn find_font(query: &str) -> Option<FontData> {
    // fc-list rather than fc-match: fc-match may pick a 13 MB font collection
    // when a 400 KB single-face file is right there.
    let out = std::process::Command::new("fc-list")
        .args([query, "file"])
        .output()
        .ok()?;
    let list = String::from_utf8(out.stdout).ok()?;
    let file = list
        .lines()
        .map(|l| l.trim().trim_end_matches(':'))
        .filter(|f| f.ends_with(".ttf") || f.ends_with(".otf"))
        .filter_map(|f| Some((std::fs::metadata(f).ok()?.len(), f)))
        .min()?
        .1;
    Some(FontData::from_owned(std::fs::read(file).ok()?))
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

// ---------- app ----------

pub fn run(cfg: Config) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rklight")
            .with_app_id("rklight")
            .with_inner_size([440.0, 700.0])
            .with_min_inner_size([400.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "rklight",
        options,
        Box::new(|cc| {
            install_fonts(&cc.egui_ctx);
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            v.extreme_bg_color = PILL;
            v.selection.bg_fill = Color32::from_rgb(0x3A, 0x3D, 0x46);
            v.widgets.inactive.weak_bg_fill = PILL;
            v.widgets.inactive.corner_radius = CornerRadius::same(14);
            v.widgets.hovered.corner_radius = CornerRadius::same(14);
            v.widgets.active.corner_radius = CornerRadius::same(14);
            v.widgets.open.corner_radius = CornerRadius::same(14);
            cc.egui_ctx.set_visuals(v);
            Ok(Box::new(App::new(cfg, cc.egui_ctx.clone())?))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

struct App {
    api: HidApi,
    kb: Option<Keyboard>,
    /// Set by the watcher thread; read on each frame.
    present: Arc<AtomicBool>,
    cfg: Config,
    draft: Lighting,
    pending: Option<Instant>,
    error: Option<String>,
    /// Profile last applied or saved, for the "modified" dot.
    profile: Option<String>,
    new_profile: String,
    effect_name: String,
    scroll: f32,
    /// Height of everything but the gaps, measured last frame.
    content_h: f32,
    fitted: bool,
    /// Runs the keyboard's effects for the preview.
    sim: Sim,
    started: Instant,
    /// Last real or demo key press, for the typing-driven effects.
    last_press: Instant,
    demo_seed: u32,
}

impl App {
    fn new(cfg: Config, ctx: egui::Context) -> Result<Self> {
        let present = Arc::new(AtomicBool::new(false));
        spawn_watcher(present.clone(), ctx);
        let mut app = Self {
            api: HidApi::new()?,
            kb: None,
            present,
            draft: cfg.original.unwrap_or(Lighting { brightness: 153, effect: 1, speed: 128, hue: 170, sat: 255 }),
            cfg,
            pending: None,
            error: None,
            profile: None,
            new_profile: String::new(),
            effect_name: String::new(),
            scroll: 0.0,
            content_h: 0.0,
            fitted: false,
            sim: Sim::new(),
            started: Instant::now(),
            last_press: Instant::now(),
            demo_seed: 0x2545_F491,
        };
        app.connect();
        // Screenshot-only: preview another effect without writing to the keyboard.
        if let Some(n) = std::env::var("RKLIGHT_SCREENSHOT_EFFECT").ok().and_then(|v| v.parse::<u8>().ok()) {
            app.draft.effect = n.min(MAX_EFFECT);
            app.sync_effect_name();
        }
        app.profile = app.cfg.profiles.iter().find(|(_, l)| **l == app.draft).map(|(n, _)| n.clone());
        Ok(app)
    }

    fn connect(&mut self) {
        let res = Keyboard::open(&mut self.api).and_then(|kb| {
            let now = kb.read()?;
            self.cfg.backup_once(now)?;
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

    /// Your name for the effect, or the firmware's.
    fn effect_label(&self, n: u8) -> String {
        self.cfg.effect_names.get(&n).cloned().unwrap_or_else(|| effects::info(n).name.to_string())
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

    fn changed(&mut self) {
        self.pending = Some(Instant::now());
    }

    fn set_effect(&mut self, n: i32) {
        self.draft.effect = n.rem_euclid(EFFECTS) as u8;
        self.sync_effect_name();
        self.changed();
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.error = Some(format!("{e:#}"));
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let present = self.present.load(Ordering::Relaxed);
        if present && self.kb.is_none() {
            self.connect();
        } else if !present && self.kb.is_some() {
            self.kb = None;
            self.pending = None;
            self.error = None;
        }
        if let Some(since) = self.pending {
            let held = ctx.input(|i| i.pointer.any_down());
            let left = DEBOUNCE.saturating_sub(since.elapsed());
            if !held && left.is_zero() {
                self.write(self.draft);
            } else {
                ctx.request_repaint_after(left.max(Duration::from_millis(50)));
            }
        }
    }
}

/// Checks every 2 s whether the keyboard is plugged in and wakes the window
/// only when that changes, so an idle window uses no CPU.
fn spawn_watcher(present: Arc<AtomicBool>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let Ok(mut api) = HidApi::new() else { return };
        loop {
            let now = Keyboard::present(&mut api);
            if present.swap(now, Ordering::Relaxed) != now {
                ctx.request_repaint();
            }
            std::thread::sleep(POLL);
        }
    });
}

// ---------- drawing pieces ----------

/// Shortens `text` with an ellipsis until it fits `max_w`.
fn elide(p: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let fits = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), TEXT).size().x <= max_w;
    if fits(text) {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
        if fits(&t) {
            return t;
        }
    }
    "…".into()
}

fn chevron(ui: &mut egui::Ui, left: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() { Color32::from_rgb(0x25, 0x27, 0x2D) } else { RAISED };
    p.circle_filled(r.center(), 16.0, fill);
    let c = r.center();
    let d = if left { -1.0 } else { 1.0 };
    let pts = [c + Vec2::new(-2.0 * d + 0.5 * d, -4.0), c + Vec2::new(2.0 * d + 0.5 * d, 0.0), c + Vec2::new(-2.0 * d + 0.5 * d, 4.0)];
    let s = Stroke::new(1.6, Color32::from_rgb(0xD3, 0xD5, 0xDA));
    p.line_segment([pts[0], pts[1]], s);
    p.line_segment([pts[1], pts[2]], s);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A rounded horizontal gradient bar, `fill(t)` for t in 0..1.
fn gradient(p: &egui::Painter, rect: Rect, fill: &dyn Fn(f32) -> Color32) {
    let r = rect.height() / 2.0;
    p.circle_filled(Pos2::new(rect.left() + r, rect.center().y), r, fill(0.0));
    p.circle_filled(Pos2::new(rect.right() - r, rect.center().y), r, fill(1.0));
    let inner = rect.shrink2(Vec2::new(r, 0.0));
    let mut mesh = Mesh::default();
    const STEPS: u32 = 48;
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let x = inner.left() + t * inner.width();
        mesh.colored_vertex(Pos2::new(x, inner.top()), fill(t));
        mesh.colored_vertex(Pos2::new(x, inner.bottom()), fill(t));
        if i > 0 {
            let b = i * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b, b + 1);
        }
    }
    p.add(mesh);
}

/// Value from a pointer drag/click on `rect`, plus mouse-wheel nudges.
fn drag_value(ui: &egui::Ui, resp: &mut Response, rect: Rect, value: &mut u8) {
    if let Some(pos) = resp.interact_pointer_pos() {
        let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let v = (t * 255.0).round() as u8;
        if v != *value {
            *value = v;
            resp.mark_changed();
        }
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if scroll.abs() > 0.5 {
            let v = (*value as f32 + scroll.signum() * 3.0).clamp(0.0, 255.0) as u8;
            if v != *value {
                *value = v;
                resp.mark_changed();
            }
        }
    }
}

/// Thin rainbow/saturation track with a round knob.
fn track(ui: &mut egui::Ui, value: &mut u8, fill: &dyn Fn(f32) -> Color32, knob: &dyn Fn(f32) -> Color32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::click_and_drag());
    let bar = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 14.0));
    let span = bar.shrink2(Vec2::new(7.0, 0.0));
    drag_value(ui, &mut resp, span, value);
    let p = ui.painter();
    gradient(p, bar, fill);
    let t = *value as f32 / 255.0;
    let c = Pos2::new(span.left() + t * span.width(), bar.center().y);
    p.circle_filled(c + Vec2::new(0.0, 1.0), 10.0, Color32::from_black_alpha(90));
    p.circle(c, 7.5, knob(t), Stroke::new(3.0, KNOB));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Thick filled bar with the label inside, like a progress pill.
fn fill_bar(ui: &mut egui::Ui, value: &mut u8, label: &str, readout: String, fill: Color32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click_and_drag());
    drag_value(ui, &mut resp, rect, value);
    let p = ui.painter();
    p.rect_filled(rect, 10, if resp.hovered() { Color32::from_rgb(0x23, 0x24, 0x2A) } else { TRACK });
    let w = rect.width() * *value as f32 / 255.0;
    if w > 0.5 {
        let f = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        let right = if w > rect.width() - 10.0 { 10 } else { 0 };
        p.rect_filled(f, CornerRadius { nw: 10, sw: 10, ne: right, se: right }, fill);
    }
    p.text(rect.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(12.5), TEXT);
    p.text(rect.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, readout, FontId::monospace(12.0), TEXT);
    resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
}

fn pill_input(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32, centered: bool, font: FontId) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, 14, PILL);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(12.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let align = if centered { egui::Align2::CENTER_CENTER } else { egui::Align2::LEFT_CENTER };
    child.add(
        egui::TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .hint_text(egui::RichText::new(hint).color(MUTED))
            .align(align)
            .font(font)
            .text_color(TEXT)
            .desired_width(rect.width() - 24.0),
    )
}

// ---------- the window ----------

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        let frame = egui::Frame::NONE.fill(BG).inner_margin(16);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| self.body(ui));
        screenshot_hook(&ctx);
    }
}

/// With RKLIGHT_SCREENSHOT=file.ppm set, saves the window to that file after
/// 1.5 s (so effects have run a while) and quits. Used for the README and the verify agent; captures
/// only this window, whatever else is on screen.
fn screenshot_hook(ctx: &egui::Context) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    static TAKEN: AtomicBool = AtomicBool::new(false);
    let Some(path) = std::env::var_os("RKLIGHT_SCREENSHOT") else { return };
    let start = *START.get_or_init(Instant::now);
    if start.elapsed() < Duration::from_millis(1500) {
        ctx.request_repaint();
    } else if !TAKEN.swap(true, Ordering::Relaxed) {
        let cb = egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.resolution();
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            for p in img.pixels() {
                out.extend_from_slice(&[p.r(), p.g(), p.b()]);
            }
            let _ = std::fs::write(&path, out);
            std::process::exit(0);
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        ctx.request_repaint();
    }
}

impl App {
    fn body(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
        let on = self.kb.is_some();
        let acc = accent(&self.draft);
        // Spread the spare height evenly over the gaps, using the content
        // height measured last frame (first frame: a default gap, then the
        // window is resized to fit).
        const GAPS: f32 = 3.6; // 0.6 under the header + 3 between sections
        let top = ui.cursor().top();
        let avail = ui.available_height();
        let gap = if self.content_h > 0.0 { ((avail - self.content_h) / GAPS).clamp(8.0, 48.0) } else { 20.0 };

        // Header.
        ui.horizontal(|ui| {
            ui.set_height(24.0);
            ui.label(egui::RichText::new("rklight").font(semibold(14.0)).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = if on { "RK65" } else { "Not connected" };
                let galley = ui.painter().layout_no_wrap(text.into(), FontId::proportional(11.0), MUTED);
                let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 30.0, 22.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, 11, PILL);
                p.circle_filled(Pos2::new(r.left() + 12.0, r.center().y), 3.0, if on { OK } else { Color32::from_rgb(0x5A, 0x5D, 0x64) });
                p.galley(Pos2::new(r.left() + 21.0, r.center().y - galley.size().y / 2.0), galley, MUTED);
            });
        });
        ui.add_space(gap * 0.6);

        self.keyboard(ui, on);

        if !on {
            ui.add_space(gap);
            self.unplugged(ui);
            return;
        }
        ui.add_space(gap);
        self.effects(ui, &acc);
        ui.add_space(gap);
        self.controls(ui);
        ui.add_space(gap);
        self.profiles(ui, &acc);

        let content = ui.cursor().top() - top - GAPS * gap;
        if (content - self.content_h).abs() > 0.5 {
            self.content_h = content;
            ui.ctx().request_repaint();
        }
        if !self.fitted {
            self.fitted = true;
            let h = content + GAPS * 20.0 + 32.0; // 16 px margin top and bottom
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(440.0, h)));
        }

        if self.pending.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        }
    }

    /// The keyboard drawing, lit by the simulated effect. Typing in the
    /// window or clicking a key presses it for the effects that react to
    /// typing; when nobody types, a few demo presses show what they do.
    fn keyboard(&mut self, ui: &mut egui::Ui, on: bool) {
        let w = ui.available_width();
        let (pad, gap, key_h) = (14.0, 3.0, 21.0);
        let h = pad * 2.0 + 5.0 * key_h + 4.0 * gap;
        let (card, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let unit = (w - pad * 2.0 + gap) / 16.0;
        let mut keys = vec![];
        for (row, keys_in_row) in LAYOUT.iter().enumerate() {
            let mut x = card.left() + pad;
            let y = card.top() + pad + row as f32 * (key_h + gap);
            for &(legend, kw, col) in *keys_in_row {
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(kw * unit - gap, key_h));
                keys.push((r, legend, row, col));
                x += kw * unit;
            }
        }

        let l = self.draft;
        let info = effects::info(l.effect);
        let now = self.started.elapsed();
        if on {
            let mut presses: Vec<(u8, u8)> = vec![];
            if resp.clicked() {
                if let Some(&(_, _, row, col)) = resp.interact_pointer_pos().and_then(|pos| keys.iter().find(|k| k.0.contains(pos))) {
                    presses.push((row as u8, col));
                }
            }
            if !ui.ctx().egui_wants_keyboard_input() {
                ui.input(|i| {
                    for e in &i.events {
                        if let egui::Event::Key { key, pressed: true, repeat: false, .. } = e {
                            presses.extend(key_matrix(*key));
                        }
                    }
                });
            }
            if presses.is_empty() && info.reactive && self.last_press.elapsed() > Duration::from_millis(700) {
                // Demo typing: a random lit key.
                self.demo_seed ^= self.demo_seed << 13;
                self.demo_seed ^= self.demo_seed >> 17;
                self.demo_seed ^= self.demo_seed << 5;
                let led = &effects::LEDS[self.demo_seed as usize % effects::LEDS.len()];
                presses.push((led.row, led.col));
            }
            if !presses.is_empty() {
                self.last_press = Instant::now();
            }
            for (row, col) in presses {
                self.sim.press(row, col);
            }
        }
        let params = effects::Params { effect: l.effect, hue: l.hue, sat: l.sat, val: l.brightness, speed: l.speed };
        let leds = self.sim.frame(&params, now.as_millis() as u32);

        let p = ui.painter();
        p.rect_filled(card, 16, CARD);
        let b = l.brightness as f32 / 255.0;
        let energy = 0.2 + 0.8 * b;
        // Each key's light as (full-strength colour, how lit it is 0..1).
        let lit = |row: usize, col: u8| -> (Color32, f32) {
            let Some(i) = key_led(row, col) else { return (KEY, 0.0) };
            let [r, g, bl] = leds[i];
            let m = r.max(g).max(bl);
            if m == 0 {
                return (KEY, 0.0);
            }
            let k = 255.0 / m as f32;
            let c = Color32::from_rgb((r as f32 * k) as u8, (g as f32 * k) as u8, (bl as f32 * k) as u8);
            // Lighten a little, like light through a keycap.
            let c = c.lerp_to_gamma(Color32::WHITE, 0.12);
            (c, (m as f32 / l.brightness.max(1) as f32).min(1.0))
        };
        if on {
            // Ambient light spilling onto the card below the keys: the bottom row's average.
            let (mut sum, mut n) = ([0.0f32; 3], 0.0);
            for &(_, _, row, col) in keys.iter().filter(|k| k.2 >= 3) {
                let (c, a) = lit(row, col);
                for (s, v) in sum.iter_mut().zip([c.r(), c.g(), c.b()]) {
                    *s += v as f32 * a;
                }
                n += 1.0;
            }
            let avg = Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
            let glow = Rect::from_min_max(card.left_bottom() + Vec2::new(30.0, -50.0), card.right_bottom() - Vec2::new(30.0, 6.0));
            p.add(RectShape::filled(glow, 20, avg.gamma_multiply(0.06 + 0.16 * b)).with_blur_width(50.0));
            if energy > 0.5 {
                for &(r, _, row, col) in &keys {
                    let (c, a) = lit(row, col);
                    if a > 0.05 {
                        p.add(RectShape::filled(r, 5, c.gamma_multiply(energy * 0.4 * a)).with_blur_width(4.0 + 8.0 * energy));
                    }
                }
            }
        }
        let legend_font = FontId::monospace(7.0);
        for (r, legend, row, col) in keys {
            if on {
                let (c, a) = lit(row, col);
                let fill = KEY.lerp_to_gamma(c, energy * a);
                p.rect_filled(r, 5, fill);
                let ink = if energy * a > 0.6 { Color32::from_black_alpha(90) } else { Color32::from_white_alpha(55) };
                p.text(r.center(), Align2::CENTER_CENTER, legend, legend_font.clone(), ink);
            } else {
                p.rect_stroke(r, 5, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
                p.text(r.center(), Align2::CENTER_CENTER, legend, legend_font.clone(), Color32::from_white_alpha(35));
            }
        }
        if on && !info.known {
            let msg = p.layout_no_wrap("RK's own effect: not in their published source, so no preview".into(), FontId::proportional(11.5), TEXT);
            let pill = Rect::from_center_size(card.center(), msg.size() + Vec2::new(28.0, 14.0));
            p.rect_filled(pill, (pill.height() / 2.0) as u8, Color32::from_black_alpha(200));
            p.galley(pill.center() - msg.size() / 2.0, msg, TEXT);
        }
        // Animate while the window has focus; a still effect needs no frames.
        let still = matches!(l.effect, 0..=4 | 45);
        let focused = ui.input(|i| i.viewport().focused.unwrap_or(true));
        if on && focused && !still {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }

    fn unplugged(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(egui::RichText::new("Plug in your RK65").font(semibold(18.0)).color(TEXT));
            ui.add_space(8.0);
            ui.label(egui::RichText::new("rklight connects on its own as soon as it sees the keyboard.").size(12.5).color(MUTED));
            if let Some(err) = &self.error {
                if err.contains("Permission") || err.contains("udev") {
                    ui.add_space(18.0);
                    ui.label(egui::RichText::new("The keyboard is there, but Linux won't let rklight open it.").size(12.5).color(Color32::from_rgb(0xF0, 0xA0, 0x8A)));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Install the udev rule from the README, then replug.").size(12.5).color(MUTED));
                }
            }
        });
    }

    fn effects(&mut self, ui: &mut egui::Ui, acc: &Accent) {
        let cur = self.draft.effect as i32;
        let mut go = None;

        // Filmstrip row: ‹ tiles ›
        let row_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.set_height(56.0);
            if chevron(ui, true).clicked() {
                go = Some(cur - 1);
            }
            let tiles_w = 78.0 + 4.0 * 52.0 + 4.0 * 6.0;
            ui.add_space(((row_w - 2.0 * 32.0 - tiles_w) / 2.0 - 12.0).max(0.0));
            let strip_start = ui.cursor().min;
            for d in -2..=2 {
                let n = (cur + d).rem_euclid(EFFECTS);
                let center = d == 0;
                let size = if center { Vec2::new(78.0, 56.0) } else { Vec2::new(52.0, 46.0) };
                let (slot, _) = ui.allocate_exact_size(Vec2::new(size.x, 56.0), Sense::hover());
                let r = Rect::from_center_size(slot.center(), size);
                let resp = ui.interact(r, ui.scope_id().with(("tile", d)), Sense::click());
                let fade = if d.abs() == 2 { 0.55 } else { 1.0 };
                let p = ui.painter();
                let (bg, line) = if center { (acc.bg, Stroke::new(1.5, acc.line)) } else if resp.hovered() { (RAISED, Stroke::new(1.0, Color32::from_rgb(0x30, 0x32, 0x39))) } else { (PANEL, Stroke::new(1.0, LINE)) };
                p.rect(r, 12, bg.gamma_multiply(fade), Stroke::new(line.width, line.color.gamma_multiply(fade)), StrokeKind::Inside);
                // Number on top, name below: the tile says what the effect
                // is, not a colour it may not even use.
                let num_color = if center { acc.fg } else { Color32::from_rgb(0x9A, 0x9E, 0xA6).gamma_multiply(fade) };
                p.text(r.left_top() + Vec2::new(8.0, 7.0), Align2::LEFT_TOP, format!("{n:02}"), FontId::monospace(if center { 15.0 } else { 12.0 }), num_color);
                let name_font = FontId::proportional(if center { 11.0 } else { 9.5 });
                let label = self.effect_label(n as u8);
                let short = if self.cfg.effect_names.contains_key(&(n as u8)) { label.clone() } else { SHORT[n as usize].to_string() };
                let color = if center { TEXT } else { Color32::from_rgb(0xB8, 0xBB, 0xC2).gamma_multiply(fade) };
                p.text(Pos2::new(r.left() + 8.0, r.bottom() - 7.0), Align2::LEFT_BOTTOM, elide(p, &short, &name_font, r.width() - 14.0), name_font, color);
                if resp.on_hover_text(format!("{n} · {label}")).clicked() && !center {
                    go = Some(n);
                }
            }
            let strip = Rect::from_min_max(strip_start, ui.cursor().min + Vec2::new(0.0, 56.0));
            let over_strip = ui.rect_contains_pointer(strip);
            if over_strip {
                // One effect per wheel notch (~50 px of smooth scroll).
                self.scroll += ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
                if self.scroll.abs() >= 50.0 {
                    go = Some(cur - self.scroll.signum() as i32);
                    self.scroll = 0.0;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chevron(ui, false).clicked() {
                    go = Some(cur + 1);
                }
            });
        });
        if let Some(n) = go {
            self.set_effect(n);
        }

        // Name + jump menu.
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let total = 200.0 + 6.0 + 64.0;
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            let hint = self.effect_label(self.draft.effect);
            let r = pill_input(ui, &mut self.effect_name, &hint, 200.0, true, semibold(13.0));
            if r.lost_focus() {
                let name = self.effect_name.trim().to_string();
                let key = self.draft.effect;
                if name.is_empty() {
                    self.cfg.effect_names.remove(&key);
                } else {
                    self.cfg.effect_names.insert(key, name);
                }
                self.save_cfg();
            }
            let mut picked = self.draft.effect;
            egui::ComboBox::from_id_salt("jump")
                .width(64.0)
                .height(360.0)
                .selected_text(egui::RichText::new(format!("{:02}", picked)).monospace().color(Color32::from_rgb(0xA5, 0xA9, 0xB1)))
                .show_ui(ui, |ui| {
                    for n in 0..=MAX_EFFECT {
                        let label = format!("{n:02}  {}", self.effect_label(n));
                        ui.selectable_value(&mut picked, n, egui::RichText::new(label).monospace());
                    }
                });
            if picked != self.draft.effect {
                self.set_effect(picked as i32);
            }
        });

    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let panel = egui::Frame::NONE.fill(PANEL).corner_radius(16).inner_margin(14);
        panel.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 12.0);
            let mut changed = false;

            // Swatches, evenly spread.
            ui.horizontal(|ui| {
                let n = SWATCHES.len() as f32;
                let space = (ui.available_width() - n * 30.0) / (n - 1.0);
                ui.spacing_mut().item_spacing.x = space;
                for &(name, h, s) in SWATCHES {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                    let (hb, sb) = (deg_to_byte(h), pct_to_byte(s));
                    let selected = self.draft.sat == sb && (sb == 0 || self.draft.hue == hb);
                    let c = if s == 0.0 { Color32::from_rgb(0xED, 0xED, 0xED) } else { hsla(h, s, 56.0, 1.0) };
                    let p = ui.painter();
                    if selected {
                        p.rect_stroke(r.expand(4.0), 13, Stroke::new(2.0, c), StrokeKind::Inside);
                    }
                    p.rect_filled(r, 10, c);
                    if resp.hovered() && !selected {
                        p.rect_stroke(r, 10, Stroke::new(1.5, Color32::from_white_alpha(70)), StrokeKind::Inside);
                    }
                    if resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.draft.hue = hb;
                        self.draft.sat = sb;
                        changed = true;
                    }
                }
            });

            // Hue and saturation, with a readout, and whether this effect
            // shows the colour at all.
            let info = effects::info(self.draft.effect);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Colour").size(11.5).color(MUTED));
                let note = match info.colour {
                    Colour::Follows => None,
                    Colour::Partly => Some(("Background only", "The background is this colour; the effect's ripples cycle through every colour.")),
                    Colour::Own => Some(("Not used by this effect", "This effect makes its own colours. The keyboard keeps this setting for effects that use it.")),
                    Colour::None => Some(("Not used by this effect", "This effect shows no colour setting.")),
                };
                if let Some((short, long)) = note {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(short).size(11.0).color(Color32::from_rgb(0xD9, 0xA8, 0x6A))).on_hover_text(long);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let txt = format!("{:.0}° · {:.0}%", hue_deg(&self.draft), sat_pct(&self.draft));
                    ui.label(egui::RichText::new(txt).monospace().size(11.0).color(MUTED));
                });
            });
            let rainbow = |t: f32| hsla(t * 360.0, 100.0, 58.0, 1.0);
            changed |= track(ui, &mut self.draft.hue, &rainbow, &|t| hsla(t * 360.0, 100.0, 55.0, 1.0)).changed();
            let h = hue_deg(&self.draft);
            let sat_fill = move |t: f32| {
                let grey = Color32::from_rgb(0x5E, 0x61, 0x68);
                grey.lerp_to_gamma(hsla(h, 100.0, 52.0, 1.0), t)
            };
            changed |= track(ui, &mut self.draft.sat, &sat_fill, &|t| hsla(h, t * 100.0, 55.0, 1.0)).changed();

            let (h, s) = (hue_deg(&self.draft), sat_pct(&self.draft));
            let bri = format!("{}%", (self.draft.brightness as u32 * 100 + 127) / 255);
            changed |= fill_bar(ui, &mut self.draft.brightness, "Brightness", bri, hsla(h, s, 58.0, 0.32)).changed();
            let spd = if info.speed { self.draft.speed.to_string() } else { format!("unused · {}", self.draft.speed) };
            let mut r = fill_bar(ui, &mut self.draft.speed, "Speed", spd, Color32::from_rgb(0x2C, 0x2E, 0x34));
            if !info.speed {
                r = r.on_hover_text("This effect doesn't use speed.");
            }
            changed |= r.changed();

            if changed {
                self.changed();
            }
        });
    }

    fn profiles(&mut self, ui: &mut egui::Ui, acc: &Accent) {
        let mut apply = None;
        let mut delete = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            // "Original" is the first-run backup, shown as a permanent profile.
            if let Some(orig) = self.cfg.original {
                let active = orig == self.draft;
                let galley = ui.painter().layout_no_wrap("Original".into(), FontId::proportional(12.5), TEXT);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 40.0, 30.0), Sense::click());
                let (bg, line, fg) = if active {
                    (acc.bg, acc.line, acc.fg)
                } else if resp.hovered() {
                    (RAISED, Color32::from_rgb(0x30, 0x32, 0x39), TEXT)
                } else {
                    (PANEL, LINE, Color32::from_rgb(0xB8, 0xBB, 0xC2))
                };
                let p = ui.painter();
                p.rect(r, 15, bg, Stroke::new(1.0, line), StrokeKind::Inside);
                // Small restore arrow.
                let c = Pos2::new(r.left() + 15.0, r.center().y);
                let arc: Vec<Pos2> = (0..=12).map(|i| {
                    let a = std::f32::consts::PI * (0.25 + 1.5 * i as f32 / 12.0);
                    c + Vec2::new(a.cos(), -a.sin()) * 4.5
                }).collect();
                p.add(egui::Shape::line(arc.clone(), Stroke::new(1.3, fg)));
                let tip = arc[12];
                p.line_segment([tip, tip + Vec2::new(-2.8, 0.4)], Stroke::new(1.3, fg));
                p.line_segment([tip, tip + Vec2::new(0.3, -2.8)], Stroke::new(1.3, fg));
                p.galley(Pos2::new(r.left() + 26.0, r.center().y - galley.size().y / 2.0), galley, fg);
                let tip_text = format!("The lighting your keyboard had before rklight: effect {}, brightness {}%", orig.effect, (orig.brightness as u32 * 100 + 127) / 255);
                if resp.on_hover_text(tip_text).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !active {
                    apply = Some((String::new(), orig));
                }
            }
            for (name, l) in &self.cfg.profiles {
                let active = self.profile.as_deref() == Some(name.as_str());
                let dirty = active && *l != self.draft;
                let label = if dirty { format!("{name} •") } else { name.clone() };
                let galley = ui.painter().layout_no_wrap(label, FontId::proportional(12.5), TEXT);
                let extra = if active { 20.0 } else { 0.0 };
                let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 24.0 + extra, 30.0), Sense::hover());
                let main = Rect::from_min_size(r.min, Vec2::new(r.width() - extra, 30.0));
                let resp = ui.interact(main, ui.scope_id().with(("profile", name)), Sense::click());
                let (bg, line, fg) = if active {
                    (acc.bg, acc.line, acc.fg)
                } else if resp.hovered() {
                    (RAISED, Color32::from_rgb(0x30, 0x32, 0x39), TEXT)
                } else {
                    (PANEL, LINE, Color32::from_rgb(0xB8, 0xBB, 0xC2))
                };
                let p = ui.painter();
                p.rect(r, 15, bg, Stroke::new(1.0, line), StrokeKind::Inside);
                p.galley(Pos2::new(r.left() + 12.0, r.center().y - galley.size().y / 2.0), galley, fg);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    apply = Some((name.clone(), *l));
                }
                if active {
                    let x = Rect::from_min_size(Pos2::new(r.right() - 26.0, r.top()), Vec2::new(22.0, 30.0));
                    let xr = ui.interact(x, ui.scope_id().with(("del", name)), Sense::click());
                    let col = if xr.hovered() { fg } else { fg.gamma_multiply(0.6) };
                    let c = x.center();
                    let p = ui.painter();
                    p.line_segment([c + Vec2::new(-3.5, -3.5), c + Vec2::new(3.5, 3.5)], Stroke::new(1.4, col));
                    p.line_segment([c + Vec2::new(-3.5, 3.5), c + Vec2::new(3.5, -3.5)], Stroke::new(1.4, col));
                    if xr.on_hover_text("Delete profile").clicked() {
                        delete = Some(name.clone());
                    }
                }
            }

            // "Save current as…" pill with a + button.
            let w = ui.available_width().max(150.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
            ui.painter().rect(r, 15, Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_rgb(0x2E, 0x30, 0x36)), StrokeKind::Inside);
            let field = Rect::from_min_max(r.min + Vec2::new(12.0, 0.0), r.max - Vec2::new(32.0, 0.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(egui::Layout::left_to_right(egui::Align::Center)));
            let edit = child.add(
                egui::TextEdit::singleline(&mut self.new_profile)
                    .frame(egui::Frame::NONE)
                    .hint_text(egui::RichText::new("Save current as…").color(MUTED))
                    .font(FontId::proportional(12.5))
                    .text_color(TEXT)
                    .desired_width(field.width()),
            );
            let plus = Rect::from_center_size(Pos2::new(r.right() - 15.0, r.center().y), Vec2::splat(22.0));
            let pr = ui.interact(plus, ui.scope_id().with("save-profile"), Sense::click());
            let p = ui.painter();
            p.circle_filled(plus.center(), 11.0, if pr.hovered() { acc.line } else { acc.bg });
            let c = plus.center();
            p.line_segment([c - Vec2::new(3.5, 0.0), c + Vec2::new(3.5, 0.0)], Stroke::new(1.6, acc.fg));
            p.line_segment([c - Vec2::new(0.0, 3.5), c + Vec2::new(0.0, 3.5)], Stroke::new(1.6, acc.fg));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let name = self.new_profile.trim().to_string();
            if (pr.on_hover_text("Save profile").clicked() || enter) && !name.is_empty() {
                self.cfg.profiles.insert(name.clone(), self.draft);
                self.profile = Some(name);
                self.new_profile.clear();
                self.save_cfg();
            }
        });

        if let Some((name, l)) = apply {
            self.write(l);
            self.profile = (!name.is_empty()).then_some(name);
            self.sync_effect_name();
        }
        if let Some(name) = delete {
            self.cfg.profiles.remove(&name);
            self.profile = None;
            self.save_cfg();
        }
    }
}
