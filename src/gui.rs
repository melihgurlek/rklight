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

/// RK65 layout: (legend, width in key units), 16 units per row.
const LAYOUT: [&[(&str, f32)]; 5] = [
    &[("Esc", 1.), ("1", 1.), ("2", 1.), ("3", 1.), ("4", 1.), ("5", 1.), ("6", 1.), ("7", 1.), ("8", 1.), ("9", 1.), ("0", 1.), ("-", 1.), ("=", 1.), ("Bksp", 2.), ("PgUp", 1.)],
    &[("Tab", 1.5), ("Q", 1.), ("W", 1.), ("E", 1.), ("R", 1.), ("T", 1.), ("Y", 1.), ("U", 1.), ("I", 1.), ("O", 1.), ("P", 1.), ("[", 1.), ("]", 1.), ("\\", 1.5), ("PgDn", 1.)],
    &[("Caps", 1.75), ("A", 1.), ("S", 1.), ("D", 1.), ("F", 1.), ("G", 1.), ("H", 1.), ("J", 1.), ("K", 1.), ("L", 1.), (";", 1.), ("'", 1.), ("Enter", 2.25), ("Home", 1.)],
    &[("Shift", 2.25), ("Z", 1.), ("X", 1.), ("C", 1.), ("V", 1.), ("B", 1.), ("N", 1.), ("M", 1.), (",", 1.), (".", 1.), ("/", 1.), ("Shift", 1.75), ("↑", 1.), ("End", 1.)],
    &[("Ctrl", 1.25), ("Win", 1.25), ("Alt", 1.25), ("", 6.25), ("Alt", 1.), ("Fn", 1.), ("Ctrl", 1.), ("←", 1.), ("↓", 1.), ("→", 1.)],
];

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
    /// The "identify effects" walkthrough, while it runs.
    guide: Option<Guide>,
}

/// Walkthrough state: the lighting to put back afterwards.
struct Guide {
    before: Lighting,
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
            guide: None,
        };
        app.connect();
        // Screenshot-only: show the walkthrough panel without writing to the keyboard.
        if std::env::var_os("RKLIGHT_SCREENSHOT_GUIDE").is_some() {
            app.guide = Some(Guide { before: app.draft });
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

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A rounded button that can show a selected state.
fn pill_button(ui: &mut egui::Ui, size: Vec2, label: &str, selected: bool, acc: &Accent, dot: Option<&dyn Fn(f32) -> Color32>) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let (bg, line, fg) = if selected {
        (acc.bg, acc.line, acc.fg)
    } else if resp.hovered() {
        (RAISED, Color32::from_rgb(0x30, 0x32, 0x39), TEXT)
    } else {
        (PILL, LINE, Color32::from_rgb(0xC4, 0xC7, 0xCD))
    };
    let p = ui.painter();
    p.rect(r, (size.y / 2.0) as u8, bg, Stroke::new(1.0, line), StrokeKind::Inside);
    let galley = p.layout_no_wrap(label.into(), FontId::proportional(12.5), fg);
    let dot_w = if dot.is_some() { 16.0 } else { 0.0 };
    let x = r.center().x - (galley.size().x + dot_w) / 2.0;
    if let Some(fill) = dot {
        // A small swatch: one colour, or a rainbow when fill varies.
        let c = Pos2::new(x + 5.0, r.center().y);
        for i in 0..12 {
            let a0 = i as f32 / 12.0 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / 12.0 * std::f32::consts::TAU;
            let pts = vec![c, c + Vec2::angled(a0) * 5.0, c + Vec2::angled(a1) * 5.0];
            p.add(egui::Shape::convex_polygon(pts, fill(i as f32 / 12.0), Stroke::NONE));
        }
    }
    p.galley(Pos2::new(x + dot_w, r.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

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

fn keyboard(ui: &mut egui::Ui, l: &Lighting, on: bool) {
    let w = ui.available_width();
    let (pad, gap, key_h) = (14.0, 3.0, 21.0);
    let h = pad * 2.0 + 5.0 * key_h + 4.0 * gap;
    let (card, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(card, 16, CARD);

    let (hue, sat, b) = (hue_deg(l), sat_pct(l), l.brightness as f32 / 255.0);
    if on {
        // Ambient light spilling onto the card below the keys.
        let glow = Rect::from_min_max(card.left_bottom() + Vec2::new(30.0, -50.0), card.right_bottom() - Vec2::new(30.0, 6.0));
        p.add(RectShape::filled(glow, 20, hsla(hue, sat, 55.0, 0.06 + 0.16 * b)).with_blur_width(50.0));
    }

    let unit = (w - pad * 2.0 + gap) / 16.0;
    let energy = 0.2 + 0.8 * b;
    let lum = 58.0 + (100.0 - sat) * 0.3;
    let legend_font = FontId::monospace(7.0);
    let mut keys = vec![];
    for (row, keys_in_row) in LAYOUT.iter().enumerate() {
        let mut x = card.left() + pad;
        let y = card.top() + pad + row as f32 * (key_h + gap);
        for &(legend, kw) in *keys_in_row {
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(kw * unit - gap, key_h));
            keys.push((r, legend));
            x += kw * unit;
        }
    }
    if on && energy > 0.5 {
        for (r, _) in &keys {
            p.add(RectShape::filled(*r, 5, hsla(hue, sat, 55.0, energy * 0.4)).with_blur_width(4.0 + 8.0 * energy));
        }
    }
    for (r, legend) in keys {
        if on {
            p.rect_filled(r, 5, KEY);
            p.rect_filled(r, 5, hsla(hue, sat, lum, energy));
            let ink = if energy > 0.6 { Color32::from_black_alpha(90) } else { Color32::from_white_alpha(55) };
            p.text(r.center(), Align2::CENTER_CENTER, legend, legend_font.clone(), ink);
        } else {
            p.rect_stroke(r, 5, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, legend, legend_font.clone(), Color32::from_white_alpha(35));
        }
    }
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

/// With RKLIGHT_SCREENSHOT=file.ppm set, saves the window to that file after a
/// few frames and quits. Used for the README and the verify agent; captures
/// only this window, whatever else is on screen.
fn screenshot_hook(ctx: &egui::Context) {
    static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let Some(path) = std::env::var_os("RKLIGHT_SCREENSHOT") else { return };
    let n = FRAMES.fetch_add(1, Ordering::Relaxed);
    if n < 10 {
        ctx.request_repaint();
    }
    if n == 10 {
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

        keyboard(ui, &self.draft, on);

        if !on {
            ui.add_space(gap);
            self.unplugged(ui);
            return;
        }
        if self.guide.is_some() {
            ui.add_space(gap);
            self.guide_panel(ui, &acc);
            ui.add_space(gap);
            ui.add_space(gap);
        } else {
            ui.add_space(gap);
            self.effects(ui, &acc);
            ui.add_space(gap);
            self.controls(ui);
            ui.add_space(gap);
            self.profiles(ui, &acc);
        }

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
                // Number on top, name (or "unnamed") below: the tile says
                // what the effect is, not a colour it may not even use.
                let num_color = if center { acc.fg } else { Color32::from_rgb(0x9A, 0x9E, 0xA6).gamma_multiply(fade) };
                p.text(r.left_top() + Vec2::new(8.0, 7.0), Align2::LEFT_TOP, format!("{n:02}"), FontId::monospace(if center { 15.0 } else { 12.0 }), num_color);
                let name_font = FontId::proportional(if center { 11.0 } else { 9.5 });
                let label = self.cfg.effect_names.get(&(n as u8)).cloned().or_else(|| self.cfg.effect_kind.get(&(n as u8)).map(|k| capitalise(k)));
                let (name, color) = match label {
                    Some(name) => (elide(p, &name, &name_font, r.width() - 14.0), if center { TEXT } else { Color32::from_rgb(0xB8, 0xBB, 0xC2).gamma_multiply(fade) }),
                    None => ("unnamed".to_string(), Color32::from_rgb(0x5E, 0x61, 0x68).gamma_multiply(fade)),
                };
                p.text(Pos2::new(r.left() + 8.0, r.bottom() - 7.0), Align2::LEFT_BOTTOM, name, name_font, color);
                let hover = match self.cfg.effect_names.get(&(n as u8)) {
                    Some(name) => format!("{n} · {name}"),
                    None => format!("Effect {n}"),
                };
                if resp.on_hover_text(hover).clicked() && !center {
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
            let hint = format!("Effect {} · name it", self.draft.effect);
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
                .height(320.0)
                .selected_text(egui::RichText::new(format!("{:02}", picked)).monospace().color(Color32::from_rgb(0xA5, 0xA9, 0xB1)))
                .show_ui(ui, |ui| {
                    for n in 0..=MAX_EFFECT {
                        let label = match self.cfg.effect_names.get(&n) {
                            Some(name) => format!("{n:02}  {name}"),
                            None => format!("{n:02}"),
                        };
                        ui.selectable_value(&mut picked, n, egui::RichText::new(label).monospace());
                    }
                });
            if picked != self.draft.effect {
                self.set_effect(picked as i32);
            }
        });

        let left = (0..=MAX_EFFECT).filter(|n| !self.cfg.effect_follows_colour.contains_key(n)).count();
        if left > 0 {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                let text = if left == EFFECTS as usize {
                    "Don't know what these effects are? Identify them →".to_string()
                } else {
                    format!("Identify the remaining {left} effects →")
                };
                let r = ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).color(acc.fg.gamma_multiply(0.85))).sense(Sense::click()));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.start_guide();
                }
            });
        }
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

            // Hue and saturation, with a readout.
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Colour").size(11.5).color(MUTED))
                    .on_hover_text("Some effects use their own built-in colours and ignore this setting. Effect 1 (solid) always shows it.");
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
            let spd = self.draft.speed.to_string();
            changed |= fill_bar(ui, &mut self.draft.speed, "Speed", spd, Color32::from_rgb(0x2C, 0x2E, 0x34)).changed();

            if changed {
                self.changed();
            }
        });
    }

    // ----- "identify effects" walkthrough -----

    /// Effects are shown in green, so any that stay another colour are
    /// clearly using their own. One flash write per step.
    fn start_guide(&mut self) {
        let before = self.draft;
        let first = (0..=MAX_EFFECT).find(|n| !self.cfg.effect_follows_colour.contains_key(n)).unwrap_or(0);
        self.guide = Some(Guide { before });
        self.goto_guide(first);
    }

    fn goto_guide(&mut self, n: u8) {
        let mut test = self.draft;
        test.hue = 85; // green
        test.sat = 255;
        test.brightness = self.guide.as_ref().map_or(150, |g| g.before.brightness.max(150));
        test.effect = n;
        self.write(test);
        self.sync_effect_name();
    }

    fn stop_guide(&mut self) {
        self.save_cfg();
        if let Some(g) = self.guide.take() {
            self.write(g.before);
            self.sync_effect_name();
        }
    }

    fn guide_panel(&mut self, ui: &mut egui::Ui, acc: &Accent) {
        let n = self.draft.effect;
        let done = (0..=MAX_EFFECT).filter(|e| self.cfg.effect_follows_colour.contains_key(e)).count();
        let panel = egui::Frame::NONE.fill(PANEL).corner_radius(16).inner_margin(16);
        let mut action: Option<i32> = None; // -1 back, +1 next, 0 stop
        panel.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            let w = ui.available_width();

            // Title + progress.
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Identify effects").size(11.5).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{done} of {EFFECTS} done")).monospace().size(11.0).color(MUTED));
                });
            });
            ui.add_space(8.0);
            let (bar, _) = ui.allocate_exact_size(Vec2::new(w, 4.0), Sense::hover());
            ui.painter().rect_filled(bar, 2, TRACK);
            let filled = Rect::from_min_size(bar.min, Vec2::new(w * done as f32 / EFFECTS as f32, 4.0));
            ui.painter().rect_filled(filled, 2, acc.fg);
            ui.add_space(16.0);
            ui.label(egui::RichText::new(format!("Effect {n:02}")).font(semibold(22.0)).color(TEXT));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Look at your keyboard. It's showing this effect now.").size(12.0).color(MUTED));

            // Q1: colour.
            ui.add_space(18.0);
            ui.label(egui::RichText::new("Is it green?").size(12.5).color(TEXT));
            ui.add_space(8.0);
            let follows = self.cfg.effect_follows_colour.get(&n).copied();
            ui.horizontal(|ui| {
                let half = Vec2::new((w - 8.0) / 2.0, 38.0);
                let green = |_t: f32| hsla(120.0, 70.0, 50.0, 1.0);
                if pill_button(ui, half, "Yes, green", follows == Some(true), acc, Some(&green)).clicked() {
                    self.cfg.effect_follows_colour.insert(n, true);
                }
                let rainbow = |t: f32| hsla(t * 360.0, 85.0, 58.0, 1.0);
                if pill_button(ui, half, "No, its own colours", follows == Some(false), acc, Some(&rainbow)).clicked() {
                    self.cfg.effect_follows_colour.insert(n, false);
                }
            });

            // Q2: kind.
            ui.add_space(18.0);
            ui.label(egui::RichText::new("What does it look like?").size(12.5).color(TEXT));
            ui.add_space(8.0);
            let kind = self.cfg.effect_kind.get(&n).cloned();
            const KINDS: [(&str, &str); 6] = [
                ("static", "Doesn't move"),
                ("breathing", "Fades in and out"),
                ("wave", "Sweeps across the keys"),
                ("ripple", "Spreads out in rings"),
                ("reactive", "Lights up when you type. Try pressing some keys"),
                ("other", "Something else, or the lights are off"),
            ];
            for row in KINDS.chunks(3) {
                ui.horizontal(|ui| {
                    let size = Vec2::new((w - 16.0) / 3.0, 32.0);
                    for &(k, tip) in row {
                        if pill_button(ui, size, &capitalise(k), kind.as_deref() == Some(k), acc, None).on_hover_text(tip).clicked() {
                            self.cfg.effect_kind.insert(n, k.to_string());
                        }
                    }
                });
                ui.add_space(8.0);
            }

            // Optional name.
            ui.add_space(10.0);
            let hint = match &kind {
                Some(k) => format!("Name (optional, shows as \"{}\")", capitalise(k)),
                None => "Name (optional)".to_string(),
            };
            let r = pill_input(ui, &mut self.effect_name, &hint, w, false, FontId::proportional(12.5));
            if r.lost_focus() {
                let name = self.effect_name.trim().to_string();
                if name.is_empty() {
                    self.cfg.effect_names.remove(&n);
                } else {
                    self.cfg.effect_names.insert(n, name);
                }
            }

            // Navigation.
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                let stop = ui.add(egui::Label::new(egui::RichText::new("Stop and restore my lighting").size(11.5).color(MUTED)).sense(Sense::click()));
                if stop.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    action = Some(0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = n == MAX_EFFECT;
                    let answered = self.cfg.effect_follows_colour.contains_key(&n);
                    let label = if last { "Finish" } else if answered { "Next →" } else { "Skip →" };
                    if pill_button(ui, Vec2::new(96.0, 34.0), label, answered, acc, None).clicked() {
                        action = Some(if last { 0 } else { 1 });
                    }
                    if n > 0 && pill_button(ui, Vec2::new(70.0, 34.0), "← Back", false, acc, None).clicked() {
                        action = Some(-1);
                    }
                });
            });
        });

        match action {
            Some(0) => self.stop_guide(),
            Some(d) => {
                self.save_cfg();
                self.goto_guide((n as i32 + d).clamp(0, MAX_EFFECT as i32) as u8);
            }
            None => {}
        }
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
