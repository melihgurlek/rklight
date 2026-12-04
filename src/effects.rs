//! Simulator of the Royal Kludge R65's RGB Matrix effects, ported from RK's public QMK fork
//! (github.com/hangshengkeji/qmk_firmware: quantum/rgb_matrix, lib/lib8tion, quantum/color.c,
//! keyboards/rk/R65/ansi/keyboard.json), so the GUI can draw what the keyboard shows.
//!
//! Notes on fidelity:
//! - The fork never defines FASTLED_SCALE8_FIXED, so scale8/scale16by8 use the old, non-"fixed" maths
//!   (scale8(255, 255) == 254).
//! - RK's published LED x/y step through the chain order; the E481 keyboard behaves as if they were key positions, so LEDS uses those.
//! - QMK renders 66 LEDs in chunks of RGB_MATRIX_LED_PROCESS_LIMIT = (66 + 4) / 5 = 14 per call, five calls per frame,
//!   all sharing one latched g_rgb_timer. Per-chunk effects (raindrops, pixel flow...) are ported with that structure.
//! - Effect numbering follows rgb_matrix_effects.inc filtered by the enabled animations in keyboard.json.
//!   45 is RK's own ("Close All" in their VIA file) and is not in the source: on the keyboard it lights
//!   only WASD and the arrow keys, in green.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colour {
    /// The effect is built from your colour (possibly with a small hue drift or offset).
    Follows,
    /// Starts from your colour but the animation then cycles through hues.
    Partly,
    /// Ignores your colour.
    Own,
    /// Off or unknown.
    None,
}

pub struct Info {
    pub name: &'static str,
    pub colour: Colour,
    /// Reacts to typing.
    pub reactive: bool,
    /// The speed setting changes the output.
    pub speed: bool,
}

const fn inf(name: &'static str, colour: Colour, reactive: bool, speed: bool) -> Info {
    Info { name, colour, reactive, speed }
}

pub const MAX_EFFECT: u8 = 45;

const INFOS: [Info; 46] = [
    inf("Off", Colour::None, false, false),
    inf("Solid Color", Colour::Follows, false, false),
    // No LED on this board carries the modifier flag, so the speed-driven second colour never shows.
    inf("Alphas Mods", Colour::Follows, false, false),
    inf("Gradient Up Down", Colour::Follows, false, true),
    inf("Gradient Left Right", Colour::Follows, false, true),
    inf("Breathing", Colour::Follows, false, true),
    inf("Band Sat", Colour::Follows, false, true),
    inf("Band Val", Colour::Follows, false, true),
    inf("Band Pinwheel Sat", Colour::Follows, false, true),
    inf("Band Pinwheel Val", Colour::Follows, false, true),
    inf("Band Spiral Sat", Colour::Follows, false, true),
    inf("Band Spiral Val", Colour::Follows, false, true),
    inf("Cycle All", Colour::Own, false, true),
    inf("Cycle Left Right", Colour::Own, false, true),
    inf("Cycle Up Down", Colour::Own, false, true),
    inf("Rainbow Moving Chevron", Colour::Own, false, true),
    inf("Cycle Out In", Colour::Own, false, true),
    inf("Cycle Out In Dual", Colour::Own, false, true),
    inf("Cycle Pinwheel", Colour::Own, false, true),
    inf("Cycle Spiral", Colour::Own, false, true),
    inf("Dual Beacon", Colour::Partly, false, true),
    inf("Rainbow Beacon", Colour::Own, false, true),
    inf("Rainbow Pinwheels", Colour::Own, false, true),
    inf("Raindrops", Colour::Follows, false, true),
    inf("Jellybean Raindrops", Colour::Own, false, true),
    inf("Hue Breathing", Colour::Follows, false, true),
    inf("Hue Pendulum", Colour::Follows, false, true),
    inf("Hue Wave", Colour::Follows, false, true),
    inf("Pixel Rain", Colour::Own, false, true),
    inf("Pixel Flow", Colour::Own, false, true),
    inf("Pixel Fractal", Colour::Follows, false, true),
    inf("Typing Heatmap", Colour::Own, true, false),
    inf("Digital Rain", Colour::Own, false, false),
    inf("Solid Reactive Simple", Colour::Follows, true, true),
    inf("Solid Reactive", Colour::Follows, true, true),
    inf("Solid Reactive Wide", Colour::Follows, true, true),
    inf("Solid Reactive Multiwide", Colour::Follows, true, true),
    inf("Solid Reactive Cross", Colour::Follows, true, true),
    inf("Solid Reactive Multicross", Colour::Follows, true, true),
    inf("Solid Reactive Nexus", Colour::Follows, true, true),
    inf("Solid Reactive Multinexus", Colour::Follows, true, true),
    inf("Splash", Colour::Partly, true, true),
    inf("Multisplash", Colour::Partly, true, true),
    inf("Solid Splash", Colour::Follows, true, true),
    inf("Solid Multisplash", Colour::Follows, true, true),
    // RK's own; seen on the keyboard, not in the source: always green.
    inf("WASD and Arrows", Colour::Own, false, false),
];

/// `effect > 45` is treated as 45.
pub fn info(effect: u8) -> Info {
    let i = &INFOS[effect.min(MAX_EFFECT) as usize];
    Info { name: i.name, colour: i.colour, reactive: i.reactive, speed: i.speed }
}

pub struct Led {
    pub row: u8,
    pub col: u8,
    pub x: u8,
    pub y: u8,
    pub flags: u8,
}

/// The 66 LEDs in chain order (keyboards/rk/R65/ansi/keyboard.json), with x/y at the keys' real
/// positions: the published map steps along the chain instead, but the E481 board's effects follow
/// the key layout (Cycle Left Right sweeps left to right on it), as QMK's own maps do.
pub const LEDS: [Led; 66] = [
    Led { row: 4, col: 2, x: 39, y: 64, flags: 4 }, Led { row: 4, col: 1, x: 21, y: 64, flags: 4 }, Led { row: 4, col: 0, x: 2, y: 64, flags: 4 },
    Led { row: 3, col: 0, x: 9, y: 48, flags: 4 }, Led { row: 3, col: 1, x: 34, y: 48, flags: 4 }, Led { row: 3, col: 2, x: 49, y: 48, flags: 4 },
    Led { row: 3, col: 3, x: 63, y: 48, flags: 4 }, Led { row: 3, col: 4, x: 78, y: 48, flags: 4 }, Led { row: 3, col: 5, x: 93, y: 48, flags: 4 },
    Led { row: 3, col: 6, x: 108, y: 48, flags: 4 }, Led { row: 3, col: 7, x: 123, y: 48, flags: 4 }, Led { row: 3, col: 8, x: 138, y: 48, flags: 4 },
    Led { row: 3, col: 9, x: 153, y: 48, flags: 4 }, Led { row: 3, col: 10, x: 168, y: 48, flags: 4 }, Led { row: 3, col: 11, x: 189, y: 48, flags: 4 },
    Led { row: 3, col: 13, x: 209, y: 48, flags: 4 }, Led { row: 2, col: 13, x: 200, y: 32, flags: 4 }, Led { row: 2, col: 11, x: 175, y: 32, flags: 4 },
    Led { row: 2, col: 10, x: 161, y: 32, flags: 4 }, Led { row: 2, col: 9, x: 146, y: 32, flags: 4 }, Led { row: 2, col: 8, x: 131, y: 32, flags: 4 },
    Led { row: 2, col: 7, x: 116, y: 32, flags: 4 }, Led { row: 2, col: 6, x: 101, y: 32, flags: 4 }, Led { row: 2, col: 5, x: 86, y: 32, flags: 4 },
    Led { row: 2, col: 4, x: 71, y: 32, flags: 4 }, Led { row: 2, col: 3, x: 56, y: 32, flags: 4 }, Led { row: 2, col: 2, x: 41, y: 32, flags: 4 },
    Led { row: 2, col: 1, x: 26, y: 32, flags: 4 }, Led { row: 2, col: 0, x: 6, y: 32, flags: 4 }, Led { row: 1, col: 0, x: 4, y: 16, flags: 4 },
    Led { row: 1, col: 1, x: 22, y: 16, flags: 4 }, Led { row: 1, col: 2, x: 37, y: 16, flags: 4 }, Led { row: 1, col: 3, x: 52, y: 16, flags: 4 },
    Led { row: 1, col: 4, x: 67, y: 16, flags: 4 }, Led { row: 1, col: 5, x: 82, y: 16, flags: 4 }, Led { row: 1, col: 6, x: 97, y: 16, flags: 4 },
    Led { row: 1, col: 7, x: 112, y: 16, flags: 4 }, Led { row: 1, col: 8, x: 127, y: 16, flags: 4 }, Led { row: 1, col: 9, x: 142, y: 16, flags: 4 },
    Led { row: 1, col: 10, x: 157, y: 16, flags: 4 }, Led { row: 1, col: 11, x: 172, y: 16, flags: 4 }, Led { row: 1, col: 12, x: 187, y: 16, flags: 4 },
    Led { row: 1, col: 13, x: 205, y: 16, flags: 4 }, Led { row: 0, col: 13, x: 202, y: 0, flags: 4 }, Led { row: 0, col: 12, x: 179, y: 0, flags: 4 },
    Led { row: 0, col: 11, x: 164, y: 0, flags: 4 }, Led { row: 0, col: 10, x: 149, y: 0, flags: 4 }, Led { row: 0, col: 9, x: 134, y: 0, flags: 4 },
    Led { row: 0, col: 8, x: 119, y: 0, flags: 4 }, Led { row: 0, col: 7, x: 105, y: 0, flags: 4 }, Led { row: 0, col: 6, x: 90, y: 0, flags: 4 },
    Led { row: 0, col: 5, x: 75, y: 0, flags: 4 }, Led { row: 0, col: 4, x: 60, y: 0, flags: 4 }, Led { row: 0, col: 3, x: 45, y: 0, flags: 4 },
    Led { row: 0, col: 2, x: 30, y: 0, flags: 4 }, Led { row: 0, col: 1, x: 15, y: 0, flags: 4 }, Led { row: 0, col: 0, x: 0, y: 0, flags: 4 },
    Led { row: 1, col: 14, x: 224, y: 16, flags: 4 }, Led { row: 2, col: 14, x: 224, y: 32, flags: 4 }, Led { row: 3, col: 14, x: 224, y: 48, flags: 4 },
    Led { row: 4, col: 14, x: 224, y: 64, flags: 4 }, Led { row: 4, col: 13, x: 209, y: 64, flags: 4 }, Led { row: 4, col: 11, x: 194, y: 64, flags: 4 },
    Led { row: 4, col: 9, x: 170, y: 64, flags: 4 }, Led { row: 4, col: 8, x: 151, y: 64, flags: 4 }, Led { row: 4, col: 5, x: 95, y: 64, flags: 4 },
];

pub struct Params {
    pub effect: u8,
    pub hue: u8,
    pub sat: u8,
    /// Brightness.
    pub val: u8,
    pub speed: u8,
}

// ---------------------------------------------------------------------------------------------
// lib8tion (lib/lib8tion), C integer semantics. FASTLED_SCALE8_FIXED is not defined in this fork.
// ---------------------------------------------------------------------------------------------

fn scale8(i: u8, scale: u8) -> u8 {
    ((i as u16 * scale as u16) >> 8) as u8
}

fn scale16by8(i: u16, scale: u8) -> u16 {
    ((i as u32 * scale as u32) >> 8) as u16
}

fn qadd8(i: u8, j: u8) -> u8 {
    i.saturating_add(j)
}

fn qsub8(i: u8, j: u8) -> u8 {
    i.saturating_sub(j)
}

/// `abs8(-128)` wraps to -128, as in C.
fn abs8(i: i8) -> i8 {
    if i < 0 { i.wrapping_neg() } else { i }
}

fn sin8(theta: u8) -> u8 {
    const BM16: [u8; 8] = [0, 49, 49, 41, 90, 27, 117, 10];
    let mut offset = theta;
    if theta & 0x40 != 0 {
        offset = 255 - offset;
    }
    offset &= 0x3F;
    let mut secoffset = offset & 0x0F;
    if theta & 0x40 != 0 {
        secoffset += 1;
    }
    let section = (offset >> 4) as usize;
    let b = BM16[section * 2];
    let m16 = BM16[section * 2 + 1];
    let mx = ((m16 as u32 * secoffset as u32) >> 4) as u8;
    let mut y = mx.wrapping_add(b) as i8;
    if theta & 0x80 != 0 {
        y = y.wrapping_neg();
    }
    (y as u8).wrapping_add(128)
}

fn cos8(theta: u8) -> u8 {
    sin8(theta.wrapping_add(64))
}

fn sqrt16(x: u16) -> u8 {
    if x <= 1 {
        return x as u8;
    }
    let mut low: u32 = 1;
    let mut hi: u32 = if x > 7904 { 255 } else { (x as u32 >> 5) + 8 };
    loop {
        let mid = (low + hi) >> 1;
        if ((mid * mid) as u16) > x {
            hi = mid.wrapping_sub(1) & 0xFF;
        } else {
            if mid == 255 {
                return 255;
            }
            low = mid + 1;
        }
        if hi < low {
            break;
        }
    }
    (low - 1) as u8
}

fn atan2_8(dy: i16, dx: i16) -> u8 {
    if dy == 0 {
        return if dx >= 0 { 0 } else { 128 };
    }
    let (dy, dx) = (dy as i32, dx as i32);
    let abs_y = dy.abs();
    let a = (if dx >= 0 { 32 - (32 * (dx - abs_y) / (dx + abs_y)) } else { 96 - (32 * (dx + abs_y) / (abs_y - dx)) }) as i8;
    if dy < 0 { (a as i32).wrapping_neg() as u8 } else { a as u8 }
}

#[derive(Clone, Copy)]
struct Hsv {
    h: u8,
    s: u8,
    v: u8,
}

/// quantum/color.c hsv_to_rgb (no CIE curve: USE_CIE1931_CURVE is not set). rgb_matrix_hsv_to_rgb is the weak alias of it.
fn hsv_to_rgb(c: Hsv) -> [u8; 3] {
    if c.s == 0 {
        return [c.v, c.v, c.v];
    }
    let h = c.h as i32;
    let s = c.s as i32;
    let v = c.v as i32;
    let region = h * 6 / 255;
    let remainder = ((h * 2 - region * 85) * 3) as u8 as i32;
    let p = ((v * (255 - s)) >> 8) as u8;
    let q = ((v * (255 - ((s * remainder) >> 8))) >> 8) as u8;
    let t = ((v * (255 - ((s * (255 - remainder)) >> 8))) >> 8) as u8;
    let v = v as u8;
    match region {
        6 | 0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn add_h(h: u8, d: i32) -> u8 {
    (h as i32 + d) as u8
}

// ---------------------------------------------------------------------------------------------
// The simulator
// ---------------------------------------------------------------------------------------------

const N: usize = 66;
const ROWS: usize = 5;
const COLS: usize = 15;
const MID_COL: usize = COLS / 2;
const PROCESS_LIMIT: usize = (N + 4) / 5;
const CENTER_X: i32 = 112;
const CENTER_Y: i32 = 32;
const NO_LED: u8 = 255;
const LED_FLAG_ALL: u8 = 0xFF;
const HITS: usize = 8;
const FRAME_MS: u32 = 16;
const MAX_CATCH_UP_MS: u32 = 1000;

const HEATMAP_INCREASE_STEP: u8 = 32;
const HEATMAP_DECREASE_DELAY_MS: u16 = 25;
const HEATMAP_SPREAD: u8 = 40;
const HEATMAP_AREA_LIMIT: u8 = 16;
const DIGITAL_RAIN_DROPS: u32 = 24;

/// last_hit_t
#[derive(Clone, Copy, Default)]
struct Hits {
    count: u8,
    x: [u8; HITS],
    y: [u8; HITS],
    index: [u8; HITS],
    tick: [u16; HITS],
}

pub struct Sim {
    // lib8tion random16 state (QMK's RAND16_SEED) and a separate libc-style generator for rand().
    rand16seed: u16,
    crand: u32,
    // Frame timing.
    next_frame: u32,
    jitter: u32,
    now: u32,
    timer_buffer: u32,
    g_timer: u32,
    // Hit tracking: the double-buffered pair of rgb_matrix.c, plus when each buffered hit happened.
    hit_buffer: Hits,
    born: [Option<u32>; HITS],
    tracker: Hits,
    // What the "driver" currently holds.
    buf: [[u8; 3]; N],
    last_effect: u8,
    cur_effect: u8,
    matrix_co: [[u8; COLS]; ROWS],
    frame_buffer: [[u8; COLS]; ROWS],
    // Function statics of the effects.
    pixel_rain_wait: u32,
    pixel_flow_wait: u32,
    pixel_flow_led: [[u8; 3]; N],
    fractal_wait: u32,
    fractal_led: [[bool; MID_COL]; ROWS],
    heat_timer: u16,
    heat_decrease: bool,
    rain_drop: u8,
    rain_decay: u8,
}

impl Default for Sim {
    fn default() -> Self {
        Self::new()
    }
}

impl Sim {
    pub fn new() -> Self {
        let mut matrix_co = [[NO_LED; COLS]; ROWS];
        for (i, l) in LEDS.iter().enumerate() {
            matrix_co[l.row as usize][l.col as usize] = i as u8;
        }
        Sim {
            rand16seed: 1337,
            crand: 0x2545_F491,
            next_frame: 0,
            jitter: 0x9E37_79B9,
            now: 0,
            timer_buffer: 0,
            g_timer: 0,
            hit_buffer: Hits::default(),
            born: [None; HITS],
            tracker: Hits::default(),
            buf: [[0; 3]; N],
            last_effect: u8::MAX,
            cur_effect: 0,
            matrix_co,
            frame_buffer: [[0; COLS]; ROWS],
            pixel_rain_wait: 0,
            pixel_flow_wait: 0,
            pixel_flow_led: [[0; 3]; N],
            fractal_wait: 0,
            fractal_led: [[false; MID_COL]; ROWS],
            heat_timer: 0,
            heat_decrease: false,
            rain_drop: 0,
            rain_decay: 0,
        }
    }

    // --- random ---

    fn random8(&mut self) -> u8 {
        self.rand16seed = self.rand16seed.wrapping_mul(2053).wrapping_add(13849);
        ((self.rand16seed & 0xFF) as u8).wrapping_add((self.rand16seed >> 8) as u8)
    }

    fn random8_max(&mut self, lim: u8) -> u8 {
        ((self.random8() as u32 * lim as u32) >> 8) as u8
    }

    fn random8_min_max(&mut self, min: u8, lim: u8) -> u8 {
        let delta = lim.wrapping_sub(min);
        self.random8_max(delta).wrapping_add(min)
    }

    /// libc `rand()`, 0..=0x7fffffff.
    fn crand(&mut self) -> u32 {
        let mut x = self.crand;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.crand = x;
        x >> 1
    }

    // --- key events ---

    /// A key press at matrix (row, col); ignored if no LED is there. Mirrors rgb_matrix_handle_key_event
    /// (RGB_MATRIX_KEYPRESSES) and the typing heatmap hook.
    pub fn press(&mut self, row: u8, col: u8) {
        if row as usize >= ROWS || col as usize >= COLS {
            return;
        }
        let led = self.matrix_co[row as usize][col as usize];
        if led == NO_LED {
            return;
        }
        let hb = &mut self.hit_buffer;
        if hb.count as usize + 1 > HITS {
            for k in 0..HITS - 1 {
                hb.x[k] = hb.x[k + 1];
                hb.y[k] = hb.y[k + 1];
                hb.tick[k] = hb.tick[k + 1];
                hb.index[k] = hb.index[k + 1];
                self.born[k] = self.born[k + 1];
            }
            hb.count = (HITS - 1) as u8;
        }
        let k = hb.count as usize;
        hb.x[k] = LEDS[led as usize].x;
        hb.y[k] = LEDS[led as usize].y;
        hb.index[k] = led;
        hb.tick[k] = 0;
        self.born[k] = Some(self.now);
        hb.count += 1;

        if self.cur_effect == 31 {
            self.heatmap_press(row as usize, col as usize);
        }
    }

    fn heatmap_press(&mut self, row: usize, col: usize) {
        if self.matrix_co[row][col] == NO_LED {
            return;
        }
        let from = &LEDS[self.matrix_co[row][col] as usize];
        for i_row in 0..ROWS {
            for i_col in 0..COLS {
                if self.matrix_co[i_row][i_col] == NO_LED {
                    continue;
                }
                if i_row == row && i_col == col {
                    self.frame_buffer[row][col] = qadd8(self.frame_buffer[row][col], HEATMAP_INCREASE_STEP);
                } else {
                    let to = &LEDS[self.matrix_co[i_row][i_col] as usize];
                    let dx = from.x as i16 - to.x as i16;
                    let dy = from.y as i16 - to.y as i16;
                    let distance = sqrt16((dx as i32 * dx as i32 + dy as i32 * dy as i32) as u16);
                    if distance <= HEATMAP_SPREAD {
                        let amount = qsub8(HEATMAP_SPREAD, distance).min(HEATMAP_AREA_LIMIT);
                        self.frame_buffer[i_row][i_col] = qadd8(self.frame_buffer[i_row][i_col], amount);
                    }
                }
            }
        }
    }

    // --- frame driver ---

    /// Advance to `now_ms` (monotonic ms since start) and return each LED's RGB in chain order.
    pub fn frame(&mut self, p: &Params, now_ms: u32) -> [[u8; 3]; 66] {
        self.now = self.now.max(now_ms);
        if now_ms.saturating_sub(self.next_frame) > MAX_CATCH_UP_MS {
            self.next_frame = now_ms - MAX_CATCH_UP_MS;
        }
        let effect = p.effect.min(MAX_EFFECT);
        while self.next_frame <= now_ms {
            let t = self.next_frame;
            self.step(p, effect, t);
            // The real loop takes a little over 16 ms per frame; a hair of jitter also avoids phase-locking
            // effects that test the timer modulo something.
            self.jitter ^= self.jitter << 13;
            self.jitter ^= self.jitter >> 17;
            self.jitter ^= self.jitter << 5;
            self.next_frame = t + FRAME_MS + (self.jitter >> 8) % 3;
        }
        self.cur_effect = effect;
        self.buf
    }

    /// One pass of rgb_matrix_task: timers, start (latch), render all chunks, flush.
    fn step(&mut self, p: &Params, effect: u8, t: u32) {
        // rgb_task_timers
        let delta = t.wrapping_sub(self.timer_buffer);
        self.timer_buffer = t;
        let count = self.hit_buffer.count as usize;
        for i in 0..count {
            let d = match self.born[i].take() {
                Some(b) => t.saturating_sub(b),
                None => delta,
            };
            if 65535u32.wrapping_sub(d) < self.hit_buffer.tick[i] as u32 {
                self.hit_buffer.count = self.hit_buffer.count.wrapping_sub(1);
                continue;
            }
            self.hit_buffer.tick[i] = self.hit_buffer.tick[i].wrapping_add(d as u16);
        }
        // rgb_task_start
        self.g_timer = t;
        self.tracker = self.hit_buffer;
        // rgb_task_render until the effect says it is done
        let init = effect != self.last_effect;
        self.cur_effect = effect;
        let mut iter = 0;
        while iter < 8 && self.render(p, effect, iter, init) {
            iter += 1;
        }
        // rgb_task_flush
        self.last_effect = effect;
    }

    fn limits(iter: usize) -> (usize, usize) {
        let min = PROCESS_LIMIT * iter;
        (min.min(N), (min + PROCESS_LIMIT).min(N))
    }

    fn set(&mut self, i: usize, rgb: [u8; 3]) {
        self.buf[i] = rgb;
    }

    fn set_all(&mut self, rgb: [u8; 3]) {
        self.buf = [rgb; N];
    }

    fn flagged(i: usize) -> bool {
        LEDS[i].flags & LED_FLAG_ALL != 0
    }

    // --- generic runners (animations/runners) ---

    fn run_const(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let rgb = hsv_to_rgb(f(cfg(p)));
        for i in min..max {
            if Self::flagged(i) {
                self.set(i, rgb);
            }
        }
        max < N
    }

    fn run_i(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv, usize, u8) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let time = scale16by8(self.g_timer as u16, qadd8(p.speed / 4, 1)) as u8;
        for i in min..max {
            if Self::flagged(i) {
                let rgb = hsv_to_rgb(f(cfg(p), i, time));
                self.set(i, rgb);
            }
        }
        max < N
    }

    fn run_dx_dy(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv, i16, i16, u8) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let time = scale16by8(self.g_timer as u16, p.speed / 2) as u8;
        for i in min..max {
            if Self::flagged(i) {
                let dx = (LEDS[i].x as i32 - CENTER_X) as i16;
                let dy = (LEDS[i].y as i32 - CENTER_Y) as i16;
                let rgb = hsv_to_rgb(f(cfg(p), dx, dy, time));
                self.set(i, rgb);
            }
        }
        max < N
    }

    fn run_dx_dy_dist(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv, i16, i16, u8, u8) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let time = scale16by8(self.g_timer as u16, p.speed / 2) as u8;
        for i in min..max {
            if Self::flagged(i) {
                let dx = (LEDS[i].x as i32 - CENTER_X) as i16;
                let dy = (LEDS[i].y as i32 - CENTER_Y) as i16;
                let dist = sqrt16((dx as i32 * dx as i32 + dy as i32 * dy as i32) as u16);
                let rgb = hsv_to_rgb(f(cfg(p), dx, dy, dist, time));
                self.set(i, rgb);
            }
        }
        max < N
    }

    /// The runner passes (cos, sin) into parameters the animations call `sin, cos`; `f` receives them in call order.
    fn run_sin_cos_i(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv, i32, i32, usize) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let time = scale16by8(self.g_timer as u16, p.speed / 4);
        let cos_value = (cos8(time as u8) as i32 - 128) as i8 as i32;
        let sin_value = (sin8(time as u8) as i32 - 128) as i8 as i32;
        for i in min..max {
            if Self::flagged(i) {
                let rgb = hsv_to_rgb(f(cfg(p), cos_value, sin_value, i));
                self.set(i, rgb);
            }
        }
        max < N
    }

    fn run_reactive(&mut self, p: &Params, iter: usize, f: impl Fn(Hsv, u16) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let spd1 = qadd8(p.speed, 1);
        let max_tick = (65535 / spd1 as u32) as u16;
        for i in min..max {
            if !Self::flagged(i) {
                continue;
            }
            let mut tick = max_tick;
            for j in (0..self.tracker.count as usize).rev() {
                if self.tracker.index[j] as usize == i && self.tracker.tick[j] < tick {
                    tick = self.tracker.tick[j];
                    break;
                }
            }
            let offset = scale16by8(tick, spd1);
            let rgb = hsv_to_rgb(f(cfg(p), offset));
            self.set(i, rgb);
        }
        max < N
    }

    fn run_splash(&mut self, start: u8, p: &Params, iter: usize, f: impl Fn(Hsv, i16, i16, u8, u16) -> Hsv) -> bool {
        let (min, max) = Self::limits(iter);
        let count = self.tracker.count;
        for i in min..max {
            if !Self::flagged(i) {
                continue;
            }
            let mut hsv = cfg(p);
            hsv.v = 0;
            for j in start..count {
                let j = j as usize;
                let dx = (LEDS[i].x as i32 - self.tracker.x[j] as i32) as i16;
                let dy = (LEDS[i].y as i32 - self.tracker.y[j] as i32) as i16;
                let dist = sqrt16((dx as i32 * dx as i32 + dy as i32 * dy as i32) as u16);
                let tick = scale16by8(self.tracker.tick[j], qadd8(p.speed, 1));
                hsv = f(hsv, dx, dy, dist, tick);
            }
            hsv.v = scale8(hsv.v, p.val);
            let rgb = hsv_to_rgb(hsv);
            self.set(i, rgb);
        }
        max < N
    }

    fn last_start(&self) -> u8 {
        qsub8(self.tracker.count, 1)
    }

    // --- the effects ---

    /// Returns "more chunks to render", like the C effects' `rgb_matrix_check_finished_leds` negation.
    fn render(&mut self, p: &Params, effect: u8, iter: usize, init: bool) -> bool {
        let speed = p.speed;
        let timer16 = self.g_timer as u16;
        match effect {
            1 => self.run_const(p, iter, |h| h),
            // Alphas Mods: alphas = colour 1, mods = colour 2 (hue + speed)
            2 => {
                let (min, max) = Self::limits(iter);
                let rgb1 = hsv_to_rgb(cfg(p));
                let mut h2 = cfg(p);
                h2.h = h2.h.wrapping_add(speed);
                let rgb2 = hsv_to_rgb(h2);
                for i in min..max {
                    if Self::flagged(i) {
                        self.set(i, if LEDS[i].flags & 0x01 == 0x01 { rgb2 } else { rgb1 });
                    }
                }
                max < N
            }
            3 => {
                let scale = scale8(64, speed) as i32;
                let (min, max) = Self::limits(iter);
                for i in min..max {
                    if Self::flagged(i) {
                        let mut h = cfg(p);
                        h.h = add_h(h.h, scale * (LEDS[i].y >> 4) as i32);
                        self.set(i, hsv_to_rgb(h));
                    }
                }
                max < N
            }
            4 => {
                let scale = scale8(64, speed) as i32;
                let (min, max) = Self::limits(iter);
                for i in min..max {
                    if Self::flagged(i) {
                        let mut h = cfg(p);
                        h.h = add_h(h.h, (scale * LEDS[i].x as i32) >> 5);
                        self.set(i, hsv_to_rgb(h));
                    }
                }
                max < N
            }
            5 => {
                let time = scale16by8(timer16, speed / 8);
                self.run_const(p, iter, |mut h| {
                    h.v = scale8(breath(sin8(time as u8)), h.v);
                    h
                })
            }
            6 => self.run_i(p, iter, |mut h, i, time| {
                let s = h.s as i32 - ((scale8(LEDS[i].x, 228) as i32 + 28 - time as i32).abs() * 8);
                h.s = scale8(if s < 0 { 0 } else { s as u8 }, h.s);
                h
            }),
            7 => self.run_i(p, iter, |mut h, i, time| {
                let v = h.v as i32 - ((scale8(LEDS[i].x, 228) as i32 + 28 - time as i32).abs() * 8);
                h.v = scale8(if v < 0 { 0 } else { v as u8 }, h.v);
                h
            }),
            8 => self.run_dx_dy(p, iter, |mut h, dx, dy, time| {
                h.s = scale8((h.s as i32 - time as i32 - atan2_8(dy, dx) as i32 * 3) as u8, h.s);
                h
            }),
            9 => self.run_dx_dy(p, iter, |mut h, dx, dy, time| {
                h.v = scale8((h.v as i32 - time as i32 - atan2_8(dy, dx) as i32 * 3) as u8, h.v);
                h
            }),
            10 => self.run_dx_dy_dist(p, iter, |mut h, dx, dy, dist, time| {
                h.s = scale8((h.s as i32 + dist as i32 - time as i32 - atan2_8(dy, dx) as i32) as u8, h.s);
                h
            }),
            11 => self.run_dx_dy_dist(p, iter, |mut h, dx, dy, dist, time| {
                h.v = scale8((h.v as i32 + dist as i32 - time as i32 - atan2_8(dy, dx) as i32) as u8, h.v);
                h
            }),
            12 => self.run_i(p, iter, |mut h, _, time| {
                h.h = time;
                h
            }),
            13 => self.run_i(p, iter, |mut h, i, time| {
                h.h = (LEDS[i].x as i32 - time as i32) as u8;
                h
            }),
            14 => self.run_i(p, iter, |mut h, i, time| {
                h.h = (LEDS[i].y as i32 - time as i32) as u8;
                h
            }),
            15 => self.run_i(p, iter, |mut h, i, time| {
                let d = abs8((LEDS[i].y as i32 - CENTER_Y) as i8) as i32 + (LEDS[i].x as i32 - time as i32);
                h.h = add_h(h.h, d);
                h
            }),
            16 => self.run_dx_dy_dist(p, iter, |mut h, _, _, dist, time| {
                h.h = (3 * dist as i32 / 2 + time as i32) as u8;
                h
            }),
            17 => self.run_dx_dy(p, iter, |mut h, dx, dy, time| {
                let dx = (CENTER_X / 2) - abs8(dx as i8) as i32;
                let dist = sqrt16((dx * dx + dy as i32 * dy as i32) as u16);
                h.h = (3 * dist as i32 + time as i32) as u8;
                h
            }),
            18 => self.run_dx_dy(p, iter, |mut h, dx, dy, time| {
                h.h = (atan2_8(dy, dx) as i32 + time as i32) as u8;
                h
            }),
            19 => self.run_dx_dy_dist(p, iter, |mut h, dx, dy, dist, time| {
                h.h = (dist as i32 - time as i32 - atan2_8(dy, dx) as i32) as u8;
                h
            }),
            // Dual Beacon: (sin, cos) parameters are (cos_value, sin_value) from the runner.
            20 => self.run_sin_cos_i(p, iter, |mut h, sin, cos, i| {
                let (x, y) = (LEDS[i].x as i32, LEDS[i].y as i32);
                h.h = add_h(h.h, ((y - CENTER_Y) * cos + (x - CENTER_X) * sin) / 128);
                h
            }),
            21 => self.run_sin_cos_i(p, iter, |mut h, sin, cos, i| {
                let (x, y) = (LEDS[i].x as i32, LEDS[i].y as i32);
                h.h = add_h(h.h, ((y - CENTER_Y) * 2 * cos + (x - CENTER_X) * 2 * sin) / 128);
                h
            }),
            22 => self.run_sin_cos_i(p, iter, |mut h, sin, cos, i| {
                let (x, y) = (LEDS[i].x as i32, LEDS[i].y as i32);
                let ax = abs8((x - CENTER_X) as i8) as i32;
                h.h = add_h(h.h, ((y - CENTER_Y) * 3 * cos + (56 - ax) * 3 * sin) / 128);
                h
            }),
            23 => self.raindrops(p, iter, init, false),
            24 => self.raindrops(p, iter, init, true),
            25 => {
                let time = scale16by8(timer16, speed / 8);
                self.run_const(p, iter, |mut h| {
                    h.h = add_h(h.h, scale8(breath(sin8(time as u8)), 12) as i32);
                    h
                })
            }
            26 => self.run_i(p, iter, |mut h, i, time| {
                let v = (sin8(time) as i32 + LEDS[i].x as i32 - 128) as i8;
                h.h = add_h(h.h, scale8((abs8(v) as i32 * 2) as u8, 12) as i32);
                h
            }),
            27 => self.run_i(p, iter, |mut h, i, time| {
                let v = (LEDS[i].x as i32 - time as i32) as i8;
                h.h = add_h(h.h, scale8(abs8(v) as u8, 24) as i32);
                h
            }),
            28 => self.pixel_rain(p, iter),
            29 => self.pixel_flow(p, iter, init),
            30 => self.pixel_fractal(p, iter, init),
            31 => self.typing_heatmap(p, iter, init),
            32 => self.digital_rain(p, init),
            33 => self.run_reactive(p, iter, |mut h, offset| {
                h.v = scale8((255 - offset as i32) as u8, h.v);
                h
            }),
            34 => self.run_reactive(p, iter, |mut h, offset| {
                h.h = add_h(h.h, scale8((255 - offset as i32) as u8, 64) as i32);
                h
            }),
            35 => {
                let s = self.last_start();
                self.run_splash(s, p, iter, wide_math)
            }
            36 => self.run_splash(0, p, iter, wide_math),
            37 => {
                let s = self.last_start();
                self.run_splash(s, p, iter, cross_math)
            }
            38 => self.run_splash(0, p, iter, cross_math),
            39 => {
                let s = self.last_start();
                let base = p.hue;
                self.run_splash(s, p, iter, move |h, dx, dy, dist, tick| nexus_math(h, dx, dy, dist, tick, base))
            }
            40 => {
                let base = p.hue;
                self.run_splash(0, p, iter, move |h, dx, dy, dist, tick| nexus_math(h, dx, dy, dist, tick, base))
            }
            41 => {
                let s = self.last_start();
                self.run_splash(s, p, iter, splash_math)
            }
            42 => self.run_splash(0, p, iter, splash_math),
            43 => {
                let s = self.last_start();
                self.run_splash(s, p, iter, solid_splash_math)
            }
            44 => self.run_splash(0, p, iter, solid_splash_math),
            // RK's own: WASD and the arrows in green at your brightness, the rest off.
            45 => {
                const KEYS: [(u8, u8); 8] = [(1, 2), (2, 1), (2, 2), (2, 3), (3, 13), (4, 11), (4, 13), (4, 14)];
                let (min, max) = Self::limits(iter);
                let rgb = hsv_to_rgb(Hsv { h: 85, s: 255, v: p.val });
                for i in min..max {
                    let lit = KEYS.contains(&(LEDS[i].row, LEDS[i].col));
                    self.set(i, if lit { rgb } else { [0; 3] });
                }
                max < N
            }
            // 0 (RGB_MATRIX_NONE): black
            _ => {
                if init {
                    self.set_all([0; 3]);
                }
                false
            }
        }
    }

    fn raindrops(&mut self, p: &Params, iter: usize, init: bool, jelly: bool) -> bool {
        let (min, max) = Self::limits(iter);
        if !init {
            // Change one LED every tick, make sure speed is not 0
            let m = if jelly { 5 } else { 10 };
            if scale16by8(self.g_timer as u16, qadd8(p.speed, 16)) % m == 0 {
                let i = self.random8_max(N as u8) as usize;
                self.raindrop_set(p, i, jelly);
            }
        } else {
            for i in min..max {
                self.raindrop_set(p, i, jelly);
            }
        }
        max < N
    }

    fn raindrop_set(&mut self, p: &Params, i: usize, jelly: bool) {
        if !Self::flagged(i) {
            return;
        }
        if jelly {
            let h = self.random8();
            let s = self.random8_min_max(127, 255);
            self.set(i, hsv_to_rgb(Hsv { h, s, v: p.val }));
        } else {
            // Take the shortest path between hues
            let hue = p.hue as i32;
            let mut delta_h = ((hue + 180) % 360 - hue) / 4;
            if delta_h > 127 {
                delta_h -= 256;
            } else if delta_h < -127 {
                delta_h += 256;
            }
            let r = (self.random8() & 0x03) as i32;
            self.set(i, hsv_to_rgb(Hsv { h: add_h(p.hue, delta_h * r), s: p.sat, v: p.val }));
        }
    }

    fn random_pixel_hsv(&mut self, p: &Params) -> [u8; 3] {
        if self.random8() & 2 != 0 {
            [0, 0, 0]
        } else {
            let h = self.random8();
            let s = self.random8_min_max(127, 255);
            hsv_to_rgb(Hsv { h, s, v: p.val })
        }
    }

    fn pixel_interval(p: &Params, base: u32) -> u32 {
        base / scale16by8(qadd8(p.speed, 16) as u16, 16) as u32
    }

    fn pixel_rain(&mut self, p: &Params, iter: usize) -> bool {
        let (_, max) = Self::limits(iter);
        if self.g_timer > self.pixel_rain_wait {
            let i = self.random8_max(N as u8) as usize;
            if Self::flagged(i) {
                let rgb = self.random_pixel_hsv(p);
                self.set(i, rgb);
                self.pixel_rain_wait = self.g_timer + Self::pixel_interval(p, 500);
            }
        }
        max < N
    }

    fn pixel_flow(&mut self, p: &Params, iter: usize, init: bool) -> bool {
        if self.pixel_flow_wait > self.g_timer {
            return false;
        }
        if init {
            self.set_all([0; 3]);
            for j in 0..N {
                self.pixel_flow_led[j] = self.random_pixel_hsv(p);
            }
        }
        let (min, max) = Self::limits(iter);
        for i in min..max {
            if Self::flagged(i) {
                self.set(i, self.pixel_flow_led[i]);
            }
        }
        if max >= N {
            // Shift LED state forward and fill the last LED
            for j in 0..max - 1 {
                self.pixel_flow_led[j] = self.pixel_flow_led[j + 1];
            }
            self.pixel_flow_led[max - 1] = self.random_pixel_hsv(p);
            self.pixel_flow_wait = self.g_timer + Self::pixel_interval(p, 3000);
        }
        max < N
    }

    fn pixel_fractal(&mut self, p: &Params, iter: usize, init: bool) -> bool {
        if init {
            self.set_all([0; 3]);
        }
        let (_, max) = Self::limits(iter);
        if self.g_timer > self.fractal_wait {
            let rgb = hsv_to_rgb(cfg(p));
            for h in 0..ROWS {
                // Light and copy columns outward
                for l in 0..MID_COL - 1 {
                    let c = if self.fractal_led[h][l] { rgb } else { [0; 3] };
                    // Positions without an LED are skipped (the C reads flags[NO_LED], out of bounds).
                    self.set_matrix(h, l, c);
                    self.set_matrix(h, COLS - 1 - l, c);
                    self.fractal_led[h][l] = self.fractal_led[h][l + 1];
                }
                // Light both middle columns
                let c = if self.fractal_led[h][MID_COL - 1] { rgb } else { [0; 3] };
                self.set_matrix(h, MID_COL - 1, c);
                self.set_matrix(h, COLS - MID_COL, c);
                // Generate new random fractal column
                self.fractal_led[h][MID_COL - 1] = self.random8() & 3 == 0;
            }
            self.fractal_wait = self.g_timer + Self::pixel_interval(p, 3000);
        }
        max < N
    }

    fn set_matrix(&mut self, row: usize, col: usize, rgb: [u8; 3]) {
        let i = self.matrix_co[row][col];
        if i != NO_LED && Self::flagged(i as usize) {
            self.set(i as usize, rgb);
        }
    }

    fn typing_heatmap(&mut self, p: &Params, iter: usize, init: bool) -> bool {
        let (min, max) = Self::limits(iter);
        if init {
            self.set_all([0; 3]);
            self.frame_buffer = [[0; COLS]; ROWS];
        }
        // Only decide once per frame, at the start of the animation
        if iter == 0 {
            let elapsed = (self.g_timer as u16).wrapping_sub(self.heat_timer);
            self.heat_decrease = elapsed >= HEATMAP_DECREASE_DELAY_MS;
            if self.heat_decrease {
                self.heat_timer = self.g_timer as u16;
            }
        }
        let mut count = 0;
        let mut row = 0;
        while row < ROWS && count < PROCESS_LIMIT {
            for col in 0..COLS {
                let led = self.matrix_co[row][col];
                if led as usize >= min && (led as usize) < max {
                    count += 1;
                    let val = self.frame_buffer[row][col];
                    if !Self::flagged(led as usize) {
                        continue;
                    }
                    let hsv = Hsv {
                        h: (170 - qsub8(val, 85) as i32) as u8,
                        s: p.sat,
                        v: scale8(((qadd8(170, val) as i32 - 170) * 3) as u8, p.val),
                    };
                    self.set(led as usize, hsv_to_rgb(hsv));
                    if self.heat_decrease {
                        self.frame_buffer[row][col] = qsub8(val, 1);
                    }
                }
            }
            row += 1;
        }
        max < N
    }

    /// Runs once per frame and never asks for further chunks.
    fn digital_rain(&mut self, p: &Params, init: bool) -> bool {
        let v = p.val;
        if init {
            self.set_all([0; 3]);
            self.frame_buffer = [[0; COLS]; ROWS];
            self.rain_drop = 0;
        }
        if v == 0 {
            // The C divides by zero here (decay_ticks); the keyboard would be dark anyway.
            return false;
        }
        let pure_green = ((v as u16 * 3) >> 2) as u8;
        let boost_max = ((v as u16 * 3) >> 2) as u8;
        let max_intensity = v;
        let decay_ticks = 0xFFu8 / max_intensity;
        self.rain_decay = self.rain_decay.wrapping_add(1);
        for col in 0..COLS {
            for row in 0..ROWS {
                if row == 0 && self.rain_drop == 0 && self.crand() < 0x7FFF_FFFF / DIGITAL_RAIN_DROPS {
                    // top row, pixels have just fallen and we're making a new rain drop in this column
                    self.frame_buffer[row][col] = max_intensity;
                } else if self.frame_buffer[row][col] > 0 && self.frame_buffer[row][col] < max_intensity {
                    // neither fully bright nor dark, decay it
                    if self.rain_decay == decay_ticks {
                        self.frame_buffer[row][col] -= 1;
                    }
                }
                let led = self.matrix_co[row][col];
                if led != NO_LED {
                    let fb = self.frame_buffer[row][col];
                    let rgb = if fb > pure_green {
                        let boost = ((boost_max as u32 * (fb - pure_green) as u32) / (max_intensity - pure_green) as u32) as u8;
                        [boost, max_intensity, boost]
                    } else if pure_green == 0 {
                        [0, 0, 0]
                    } else {
                        [0, ((max_intensity as u32 * fb as u32) / pure_green as u32) as u8, 0]
                    };
                    self.set(led as usize, rgb);
                }
            }
        }
        if self.rain_decay == decay_ticks {
            self.rain_decay = 0;
        }
        self.rain_drop = self.rain_drop.wrapping_add(1);
        if self.rain_drop > 28 {
            // reset drop timer
            self.rain_drop = 0;
            for row in (1..ROWS).rev() {
                for col in 0..COLS {
                    // if this is on the bottom row and bright allow decay
                    if row == ROWS - 1 && self.frame_buffer[row][col] == max_intensity {
                        self.frame_buffer[row][col] -= 1;
                    }
                    // check if the pixel above is bright
                    if self.frame_buffer[row - 1][col] >= max_intensity {
                        // allow old bright pixel to decay
                        self.frame_buffer[row - 1][col] = max_intensity - 1;
                        // make this pixel bright
                        self.frame_buffer[row][col] = max_intensity;
                    }
                }
            }
        }
        false
    }
}

fn cfg(p: &Params) -> Hsv {
    Hsv { h: p.hue, s: p.sat, v: p.val }
}

/// 8-bit breathing curve: abs8(sin8(t) - 128) * 2, truncated to a byte.
fn breath(sin: u8) -> u8 {
    (abs8((sin as i32 - 128) as i8) as i32 * 2) as u8
}

fn wide_math(mut hsv: Hsv, _dx: i16, _dy: i16, dist: u8, tick: u16) -> Hsv {
    let effect = (tick as u32 + dist as u32 * 5) as u16;
    let effect = effect.min(255);
    hsv.v = qadd8(hsv.v, (255 - effect) as u8);
    hsv
}

fn cross_math(mut hsv: Hsv, dx: i16, dy: i16, dist: u8, tick: u16) -> Hsv {
    let mut effect = (tick as u32 + dist as u32) as u16;
    let dx = (dx as i32).abs();
    let dy = (dy as i32).abs();
    let dx = if dx * 16 > 255 { 255 } else { dx * 16 };
    let dy = if dy * 16 > 255 { 255 } else { dy * 16 };
    effect = effect.wrapping_add(if dx > dy { dy } else { dx } as u16);
    let effect = effect.min(255);
    hsv.v = qadd8(hsv.v, (255 - effect) as u8);
    hsv
}

fn nexus_math(mut hsv: Hsv, dx: i16, dy: i16, dist: u8, tick: u16, base_hue: u8) -> Hsv {
    let mut effect = (tick as i32 - dist as i32) as u16;
    if effect > 255 {
        effect = 255;
    }
    if dist > 72 {
        effect = 255;
    }
    if (dx > 8 || dx < -8) && (dy > 8 || dy < -8) {
        effect = 255;
    }
    hsv.h = add_h(base_hue, dy as i32 / 4);
    hsv.v = qadd8(hsv.v, (255 - effect) as u8);
    hsv
}

fn splash_math(mut hsv: Hsv, _dx: i16, _dy: i16, dist: u8, tick: u16) -> Hsv {
    let mut effect = (tick as i32 - dist as i32) as u16;
    if effect > 255 {
        effect = 255;
    }
    hsv.h = hsv.h.wrapping_add(effect as u8);
    hsv.v = qadd8(hsv.v, (255 - effect) as u8);
    hsv
}

fn solid_splash_math(mut hsv: Hsv, _dx: i16, _dy: i16, dist: u8, tick: u16) -> Hsv {
    let mut effect = (tick as i32 - dist as i32) as u16;
    if effect > 255 {
        effect = 255;
    }
    hsv.v = qadd8(hsv.v, (255 - effect) as u8);
    hsv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(effect: u8) -> Params {
        Params { effect, hue: 0, sat: 255, val: 255, speed: 128 }
    }

    fn lit(rgb: [u8; 3]) -> bool {
        rgb != [0, 0, 0]
    }

    #[test]
    fn effect_list_matches_enabled_animations() {
        assert_eq!(info(0).name, "Off");
        assert_eq!(info(1).name, "Solid Color");
        assert_eq!(info(12).name, "Cycle All");
        assert_eq!(info(31).name, "Typing Heatmap");
        assert_eq!(info(44).name, "Solid Multisplash");
        assert_eq!(info(45).name, "WASD and Arrows");
        assert_eq!(info(200).name, "WASD and Arrows");
    }

    #[test]
    fn solid_colour_is_pure_red() {
        let mut sim = Sim::new();
        let out = sim.frame(&params(1), 100);
        assert!(out.iter().all(|&c| c == [255, 0, 0]));
        assert_eq!(hsv_to_rgb(Hsv { h: 0, s: 255, v: 255 }), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(Hsv { h: 85, s: 255, v: 255 })[1], 255);
        assert_eq!(hsv_to_rgb(Hsv { h: 7, s: 0, v: 99 }), [99, 99, 99]);
    }

    #[test]
    fn off_is_black() {
        let mut sim = Sim::new();
        sim.frame(&params(1), 100);
        let out = sim.frame(&params(0), 300);
        assert!(out.iter().all(|&c| c == [0, 0, 0]));
    }

    #[test]
    fn wasd_and_arrows_lights_eight_keys() {
        let mut sim = Sim::new();
        let out = sim.frame(&params(45), 100);
        assert_eq!(out.iter().filter(|&&c| c != [0, 0, 0]).count(), 8);
    }

    #[test]
    fn cycle_all_moves_and_is_uniform() {
        let mut sim = Sim::new();
        let a = sim.frame(&params(12), 1000);
        assert!(a.iter().all(|&c| c == a[0]));
        let b = sim.frame(&params(12), 3000);
        assert!(b.iter().all(|&c| c == b[0]));
        assert_ne!(a[0], b[0]);
    }

    #[test]
    fn cycle_left_right_sweeps_across_the_keys() {
        let mut sim = Sim::new();
        let out = sim.frame(&params(13), 500);
        let led = |r: u8, c: u8| LEDS.iter().position(|l| (l.row, l.col) == (r, c)).unwrap();
        // Keys at the same x share a colour; along a row it changes (Esc vs Backspace).
        assert!(out.iter().zip(&LEDS).all(|(c, l)| LEDS.iter().zip(&out).filter(|(m, _)| m.x == l.x).all(|(_, d)| d == c)));
        assert_ne!(out[led(0, 0)], out[led(0, 13)]);
    }

    #[test]
    fn reactive_simple_lights_the_pressed_key_only() {
        let mut sim = Sim::new();
        let p = params(33);
        let before = sim.frame(&p, 100);
        assert!(before.iter().all(|&c| !lit(c)));
        // matrix (3, 0) is LED 3
        sim.press(3, 0);
        let after = sim.frame(&p, 140);
        assert!(lit(after[3]));
        assert!(after.iter().enumerate().all(|(i, &c)| i == 3 || !lit(c)));
        // and it fades
        let later = sim.frame(&p, 5000);
        assert!(!lit(later[3]));
        // a position without an LED is ignored
        sim.press(0, 14);
        sim.press(9, 9);
    }

    #[test]
    fn splash_spreads_to_neighbours() {
        let mut sim = Sim::new();
        let p = params(42);
        sim.frame(&p, 100);
        sim.press(3, 0);
        let out = sim.frame(&p, 200);
        assert!(lit(out[3]));
        assert!(lit(out[4]) || lit(out[2]));
    }

    #[test]
    fn heatmap_heats_then_decays() {
        let mut sim = Sim::new();
        let p = params(31);
        sim.frame(&p, 0);
        for _ in 0..4 {
            sim.press(3, 0);
        }
        let hot = sim.frame(&p, 50);
        assert!(lit(hot[3]));
        let neighbour = hot[4];
        assert!(lit(neighbour)); // heat spreads to the next key
        let max = |c: [u8; 3]| *c.iter().max().unwrap();
        let mid = sim.frame(&p, 1000)[3];
        assert!(max(mid) > 0 && max(mid) < max(hot[3]) || mid != hot[3]);
        // catch-up is capped at one second, so walk time forward
        let mut cold = mid;
        for t in (1100..=20_000).step_by(100) {
            cold = sim.frame(&p, t)[3];
        }
        assert_eq!(cold, [0, 0, 0]);
    }

    #[test]
    fn every_effect_runs_with_extreme_params() {
        for e in 0..=45u8 {
            for (val, speed, sat) in [(255u8, 255u8, 255u8), (0, 0, 0), (1, 1, 255), (128, 128, 128)] {
                let p = Params { effect: e, hue: 250, sat, val, speed };
                let mut sim = Sim::new();
                let mut t = 0;
                for k in 0..400u32 {
                    if k % 37 == 0 {
                        sim.press((k % 5) as u8, (k % 15) as u8);
                    }
                    sim.frame(&p, t);
                    t += 20;
                }
                sim.frame(&p, t + 100_000);
            }
        }
    }

    #[test]
    fn lib8tion_scale() {
        // Not the "fixed" variant: 255 * 255 >> 8
        assert_eq!(scale8(255, 255), 254);
        assert_eq!(scale8(255, 0), 0);
        assert_eq!(scale8(0, 255), 0);
        assert_eq!(scale8(128, 128), 64);
        assert_eq!(scale16by8(65535, 255), 65279);
        assert_eq!(scale16by8(1000, 0), 0);
        assert_eq!(qadd8(200, 100), 255);
        assert_eq!(qsub8(10, 20), 0);
        assert_eq!(abs8(-5), 5);
        assert_eq!(abs8(-128), -128);
    }

    #[test]
    fn lib8tion_sin8_cos8() {
        // by hand from sin8_C: b/m16 pairs {0,49} {49,41} {90,27} {117,10}
        assert_eq!(sin8(0), 128);
        assert_eq!(sin8(8), 152); // (49 * 8) >> 4 = 24
        assert_eq!(sin8(16), 177);
        assert_eq!(sin8(32), 218);
        assert_eq!(sin8(48), 245);
        assert_eq!(sin8(64), 255);
        assert_eq!(sin8(128), 128);
        assert_eq!(sin8(192), 1);
        assert_eq!(cos8(0), 255);
        assert_eq!(cos8(192), 128);
    }

    #[test]
    fn lib8tion_sqrt16() {
        assert_eq!(sqrt16(0), 0);
        assert_eq!(sqrt16(1), 1);
        assert_eq!(sqrt16(15), 3);
        assert_eq!(sqrt16(16), 4);
        assert_eq!(sqrt16(100), 10);
        assert_eq!(sqrt16(10000), 100);
        assert_eq!(sqrt16(65535), 255);
    }

    #[test]
    fn lib8tion_atan2_8_quadrants() {
        assert_eq!(atan2_8(0, 5), 0);
        assert_eq!(atan2_8(0, -5), 128);
        assert_eq!(atan2_8(10, 10), 32); // quadrant I
        assert_eq!(atan2_8(10, 0), 64);
        assert_eq!(atan2_8(10, -10), 96); // quadrant II
        assert_eq!(atan2_8(-10, -10), 160); // quadrant III: -96
        assert_eq!(atan2_8(-10, 10), 224); // quadrant IV: -32
        assert_eq!(atan2_8(-10, 0), 192);
        assert_eq!(atan2_8(1, 2), 22); // 32 - 32 * 1 / 3 truncates
    }

    #[test]
    fn random8_matches_fastled() {
        let mut sim = Sim::new();
        // seed 1337: 1337 * 2053 + 13849 = 2758710 -> mod 65536 = 6198 (0x1836); 0x36 + 0x18 = 0x4E
        assert_eq!(sim.random8(), 0x4E);
        assert!((0..1000).all(|_| sim.random8_max(66) < 66));
        assert!((0..1000).all(|_| sim.random8_min_max(127, 255) >= 127));
    }
}
