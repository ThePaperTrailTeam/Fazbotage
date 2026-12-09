//! The overlay renderer. It has no Win32 code, so it runs in tests on any OS.
//!
//! `render` draws the active layers into one BGRA frame with premultiplied
//! alpha. The Windows overlay window shows that frame over the game.

use std::sync::Arc;

/// One BGRA image with premultiplied alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Frame {
    /// Makes a fully transparent frame.
    pub fn transparent(w: u32, h: u32) -> Frame {
        Frame {
            w,
            h,
            bgra: vec![0; (w as usize) * (h as usize) * 4],
        }
    }

    /// Makes a frame from straight RGBA bytes, such as a decoded PNG.
    pub fn from_rgba(w: u32, h: u32, rgba: &[u8]) -> Frame {
        let mut bgra = Vec::with_capacity(rgba.len());
        for px in rgba.as_chunks::<4>().0 {
            let a = u16::from(px[3]);
            let pm = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
            bgra.extend_from_slice(&[pm(px[2]), pm(px[1]), pm(px[0]), px[3]]);
        }
        Frame { w, h, bgra }
    }
}

/// One thing that the overlay draws.
#[derive(Debug, Clone)]
pub enum Layer {
    /// TV static. `intensity` is from 1 to 3. A new seed gives new noise.
    Static { intensity: u8, seed: u64 },
    /// A dark flicker with a red battery icon. `t_ms` is the effect time.
    LowBattery { t_ms: u64 },
    /// A full-screen image that fades out. `t_ms` is the effect time.
    Jumpscare { image: Arc<Frame>, t_ms: u64 },
}

/// The length of a jumpscare, in milliseconds.
pub const JUMPSCARE_MS: u64 = 1200;
/// The time at which the jumpscare starts to fade.
pub const JUMPSCARE_HOLD_MS: u64 = 700;

/// Draws the layers in order, each over the one before.
pub fn render(w: u32, h: u32, layers: &[Layer]) -> Frame {
    let mut frame = Frame::transparent(w, h);
    for layer in layers {
        match layer {
            Layer::Static { intensity, seed } => draw_static(&mut frame, *intensity, *seed),
            Layer::LowBattery { t_ms } => draw_low_battery(&mut frame, *t_ms),
            Layer::Jumpscare { image, t_ms } => draw_jumpscare(&mut frame, image, *t_ms),
        }
    }
    frame
}

/// Returns the mean alpha of a frame, from 0 to 255.
pub fn mean_alpha(f: &Frame) -> f64 {
    let n = f.bgra.len() / 4;
    if n == 0 {
        return 0.0;
    }
    let sum: u64 = f
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| u64::from(p[3]))
        .sum();
    sum as f64 / n as f64
}

fn hash(mut x: u64) -> u64 {
    // SplitMix64.
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Draws one premultiplied pixel over the frame pixel.
fn over(dst: &mut [u8; 4], src: [u8; 4]) {
    let inv = 255 - u16::from(src[3]);
    for i in 0..4 {
        dst[i] = (u16::from(src[i]) + (u16::from(dst[i]) * inv + 127) / 255).min(255) as u8;
    }
}

fn gray(level: u8, alpha: u8) -> [u8; 4] {
    let c = ((u16::from(level) * u16::from(alpha) + 127) / 255) as u8;
    [c, c, c, alpha]
}

fn draw_static(f: &mut Frame, intensity: u8, seed: u64) {
    let alpha = match intensity.clamp(1, 3) {
        1 => 70u8,
        2 => 130,
        _ => 200,
    };
    let w = f.w as usize;
    // Blocks of 2x2 pixels look more like an old TV and cost less.
    for (i, px) in f.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w.max(1)) / 2, (i / w.max(1)) / 2);
        let r = hash(seed ^ ((y as u64) << 32 | x as u64));
        let level = (r & 0xFF) as u8;
        // A dark line on every fourth row.
        let a = if (i / w.max(1)).is_multiple_of(4) {
            alpha.saturating_add(30)
        } else {
            alpha
        };
        let l = if (i / w.max(1)).is_multiple_of(4) {
            level / 3
        } else {
            level
        };
        over(px, gray(l, a));
    }
}

fn draw_low_battery(f: &mut Frame, t_ms: u64) {
    // A square wave of 150 ms, with a short random dropout.
    let step = t_ms / 150;
    let mut dim: u8 = if step.is_multiple_of(2) { 150 } else { 40 };
    if hash(step).is_multiple_of(7) {
        dim = 220;
    }
    for px in f.bgra.as_chunks_mut::<4>().0 {
        over(px, [0, 0, 0, dim]);
    }
    draw_battery_icon(f, step.is_multiple_of(2));
}

fn draw_battery_icon(f: &mut Frame, lit: bool) {
    if f.w < 64 || f.h < 64 {
        return;
    }
    let red = if lit {
        [0, 0, 220, 255]
    } else {
        [0, 0, 90, 255]
    };
    let (bw, bh) = ((f.w / 12).max(24), (f.h / 20).max(12));
    let (x0, y0) = (f.w - bw - f.w / 30 - 6, f.h / 25);
    let w = f.w;
    let mut put = |x: u32, y: u32| {
        if x < f.w && y < f.h {
            let i = ((y * w + x) * 4) as usize;
            f.bgra[i..i + 4].copy_from_slice(&red);
        }
    };
    let t = 3;
    for x in x0..x0 + bw {
        for y in y0..y0 + bh {
            let edge = x < x0 + t || x >= x0 + bw - t || y < y0 + t || y >= y0 + bh - t;
            // One small charge bar at the left.
            let bar = x >= x0 + 2 * t
                && x < x0 + 2 * t + bw / 6
                && y >= y0 + 2 * t
                && y < y0 + bh - 2 * t;
            if edge || bar {
                put(x, y);
            }
        }
    }
    // The battery tip.
    for x in x0 + bw..x0 + bw + t + 2 {
        for y in y0 + bh / 3..y0 + bh - bh / 3 {
            put(x, y);
        }
    }
}

fn draw_jumpscare(f: &mut Frame, image: &Frame, t_ms: u64) {
    if t_ms >= JUMPSCARE_MS || image.w == 0 || image.h == 0 {
        return;
    }
    let fade = if t_ms <= JUMPSCARE_HOLD_MS {
        255
    } else {
        let left = JUMPSCARE_MS - t_ms;
        (left * 255 / (JUMPSCARE_MS - JUMPSCARE_HOLD_MS)) as u16
    };
    // A small zoom that grows over time.
    let zoom = 1.0 + (t_ms.min(JUMPSCARE_HOLD_MS) as f64) / 7000.0;
    let (fw, fh) = (f.w as f64, f.h as f64);
    let w = f.w as usize;
    for (i, px) in f.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        let u = ((x - fw / 2.0) / zoom + fw / 2.0) / fw;
        let v = ((y - fh / 2.0) / zoom + fh / 2.0) / fh;
        let sx = ((u * image.w as f64) as u32).min(image.w - 1);
        let sy = ((v * image.h as f64) as u32).min(image.h - 1);
        let si = ((sy * image.w + sx) * 4) as usize;
        let s = &image.bgra[si..si + 4];
        // A black back makes a transparent image still fill the screen.
        let mut src = [s[0], s[1], s[2], 255];
        for c in &mut src {
            *c = ((u16::from(*c) * fade + 127) / 255) as u8;
        }
        over(px, src);
    }
}
