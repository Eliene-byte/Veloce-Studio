//! `4K AI Ultra`: a pure-Rust reconstruction pipeline for luma planes. No neural network, no downloads.
//!
//! [`process_luma`] runs these stages on every core tile of [`ai_tiles::plan_tiles_with`] (256 × 256 by default,
//! 128 × 128 on the 2 GB profile):
//! 1. temporal fusion of up to five frames around the centre: block motion at quarter-pixel precision
//!    (exhaustive ±8 search, then refinement) and outlier rejection, so moving or occluded pixels do not
//!    smear into ghosts ([`fuse_temporal`]);
//! 2. frequency separation: a low band (illumination) that is de-blocked on the 8 × 8 grid, and a high band
//!    (micro-texture) that is kept as is ([`split_frequencies`], [`deblock_low`]);
//! 3. local contrast with a soft highlight shoulder, so highlights are compressed rather than clipped
//!    ([`apply_detail`]);
//! 4. edge-directed upscaling along the eight quantised edge directions of a structure tensor, computed
//!    only for the core output window ([`upscale_window`]);
//! 5. optional film grain at output resolution, with a pattern fixed by absolute pixel position
//!    ([`add_grain_at`]).
//!
//! Each tile reads [`HALO`] source pixels of context on every side. That covers the reach of every stage,
//! so the stitched result equals a whole-frame run and the tile seams are invisible.
//!
//! [`upscale_tiled`] is the spatial-only path, with the 16-pixel margin of `ai_tiles`. [`interpolate_at`]
//! produces intermediate frames (60/120/240 FPS) by bidirectional block matching with an occlusion test.
//! It works on whole frames and is not part of [`process_luma`].
//!
//! Limits: luma only (colour is not processed here), CPU only, and the code has not been benchmarked
//! against any other product. [`Settings::fps`] is carried for the caller, which drives [`interpolate_at`].

use std::f32::consts::{FRAC_PI_2, PI};

use crate::ai_tiles::{Rect, TileConfig, plan_tiles_with};

/// Source pixels of context read on each side of a core tile. A multiple of [`BLOCK`]. It covers the motion
/// search (8 + block 8 + bilinear 1), the frequency split (2), de-blocking (1), local contrast (2) and the
/// upscale kernel (about 5), with margin.
pub const HALO: usize = 48;
/// Edge of the square blocks used for motion search and for the de-blocking grid.
pub const BLOCK: usize = 8;
/// Largest integer upscale factor.
pub const MAX_SCALE: usize = 8;

const MAX_PIXELS: usize = 1 << 27;
const SEARCH: usize = 8;
const REJECT: f32 = 0.12;
const LOW_RADIUS: usize = 2;
const DETAIL_RADIUS: usize = 2;
const KNEE: f32 = 0.9;
const GRAIN_LEVEL: f32 = 0.04;
const GRAIN_SEED: u64 = 0x5EED_4B1D;
const BYTES_PER_F32: usize = std::mem::size_of::<f32>();

/// Why an operation was refused. Nothing in this module panics: bad input comes back as one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpscaleError {
    Empty,
    TooLarge,
    Mismatch,
    BadScale,
    BadParam,
}

impl std::fmt::Display for UpscaleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            UpscaleError::Empty => "imagem vazia",
            UpscaleError::TooLarge => "imagem grande demais",
            UpscaleError::Mismatch => "quadros com tamanhos ou quantidades incompatíveis",
            UpscaleError::BadScale => "escala fora de 1..=8",
            UpscaleError::BadParam => "parâmetro fora da faixa",
        };
        f.write_str(text)
    }
}

impl std::error::Error for UpscaleError {}

/// The result type of this module.
pub type Result<T> = std::result::Result<T, UpscaleError>;

/// A single-channel `f32` image, row-major. Values are nominally in `0..=1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

fn area(w: usize, h: usize) -> Result<usize> {
    if w == 0 || h == 0 {
        return Err(UpscaleError::Empty);
    }
    w.checked_mul(h).filter(|&n| n <= MAX_PIXELS).ok_or(UpscaleError::TooLarge)
}

fn check_scale(s: usize) -> Result<()> {
    if (1..=MAX_SCALE).contains(&s) { Ok(()) } else { Err(UpscaleError::BadScale) }
}

fn check_unit(v: f32) -> Result<()> {
    if (0.0..=1.0).contains(&v) { Ok(()) } else { Err(UpscaleError::BadParam) }
}

fn scaled(n: usize, s: usize) -> Result<usize> {
    n.checked_mul(s).ok_or(UpscaleError::TooLarge)
}

fn rect_of(r: Rect) -> (usize, usize, usize, usize) {
    (r.x as usize, r.y as usize, r.w as usize, r.h as usize)
}

impl Plane {
    /// A black plane of `w` × `h`.
    pub fn new(w: usize, h: usize) -> Result<Self> {
        let n = area(w, h)?;
        Ok(Self { w, h, data: vec![0.0; n] })
    }

    /// Wraps `data`, which must hold exactly `w * h` values.
    pub fn from_vec(w: usize, h: usize, data: Vec<f32>) -> Result<Self> {
        let n = area(w, h)?;
        if data.len() != n {
            return Err(UpscaleError::Mismatch);
        }
        Ok(Self { w, h, data })
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.data
    }

    fn index(&self, x: usize, y: usize) -> Option<usize> {
        if x < self.w && y < self.h { y.checked_mul(self.w)?.checked_add(x) } else { None }
    }

    /// The value at `(x, y)`, or `0.0` outside the plane.
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.index(x, y).and_then(|i| self.data.get(i).copied()).unwrap_or(0.0)
    }

    /// The value at `(x, y)` with the coordinates clamped to the plane's edges.
    pub fn sample(&self, x: isize, y: isize) -> f32 {
        let cx = x.clamp(0, self.w as isize - 1) as usize;
        let cy = y.clamp(0, self.h as isize - 1) as usize;
        self.at(cx, cy)
    }

    fn set(&mut self, x: usize, y: usize, v: f32) {
        if let Some(slot) = self.index(x, y).and_then(|i| self.data.get_mut(i)) {
            *slot = v;
        }
    }

    /// The same plane with every non-finite value replaced by `0.0`.
    pub fn sanitized(mut self) -> Self {
        for v in &mut self.data {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        self
    }

    fn zip_map(a: &Plane, b: &Plane, f: impl Fn(f32, f32) -> f32) -> Result<Plane> {
        if a.w != b.w || a.h != b.h {
            return Err(UpscaleError::Mismatch);
        }
        let data = a.data.iter().zip(&b.data).map(|(&x, &y)| f(x, y)).collect();
        Plane::from_vec(a.w, a.h, data)
    }

    /// Copies the `w` × `h` region at `(x0, y0)`. Pixels outside this plane read as `0.0`.
    fn crop(&self, x0: usize, y0: usize, w: usize, h: usize) -> Result<Plane> {
        let mut out = Plane::new(w, h)?;
        for y in 0..h {
            for x in 0..w {
                out.set(x, y, self.at(x0 + x, y0 + y));
            }
        }
        Ok(out)
    }

    /// Writes `src` into this plane with its top-left corner at `(x0, y0)`. Parts outside are dropped.
    fn paste(&mut self, src: &Plane, x0: usize, y0: usize) {
        for y in 0..src.h {
            for x in 0..src.w {
                self.set(x0 + x, y0 + y, src.at(x, y));
            }
        }
    }
}

/// Catmull-Rom cubic through four equally spaced values, at `t` in `0..1` between the middle two.
fn catmull(v: [f32; 4], t: f32) -> f32 {
    let a = -0.5 * v[0] + 1.5 * v[1] - 1.5 * v[2] + 0.5 * v[3];
    let b = v[0] - 2.5 * v[1] + 2.0 * v[2] - 0.5 * v[3];
    let c = -0.5 * v[0] + 0.5 * v[2];
    ((a * t + b) * t + c) * t + v[1]
}

/// Bicubic (Catmull-Rom) sample at a fractional position; reproduces linear ramps exactly.
pub fn bicubic(p: &Plane, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as isize, fy as isize);
    let (tx, ty) = (x - fx, y - fy);
    let mut col = [0.0f32; 4];
    for (j, c) in col.iter_mut().enumerate() {
        let yy = iy + j as isize - 1;
        let row = [p.sample(ix - 1, yy), p.sample(ix, yy), p.sample(ix + 1, yy), p.sample(ix + 2, yy)];
        *c = catmull(row, tx);
    }
    catmull(col, ty)
}

/// Bilinear sample at a fractional position.
fn bilinear(p: &Plane, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as isize, fy as isize);
    let (tx, ty) = (x - fx, y - fy);
    let top = p.sample(ix, iy) * (1.0 - tx) + p.sample(ix + 1, iy) * tx;
    let bottom = p.sample(ix, iy + 1) * (1.0 - tx) + p.sample(ix + 1, iy + 1) * tx;
    top * (1.0 - ty) + bottom * ty
}

/// Per-pixel edge field: the unit tangent of the dominant edge (one of eight directions) and its coherence.
struct Field {
    w: usize,
    dir: Vec<(f32, f32)>,
    coh: Vec<f32>,
}

impl Field {
    fn at(&self, x: usize, y: usize) -> ((f32, f32), f32) {
        let i = y * self.w + x;
        (self.dir.get(i).copied().unwrap_or((1.0, 0.0)), self.coh.get(i).copied().unwrap_or(0.0))
    }
}

/// Central-difference gradients of `p`.
fn gradients(p: &Plane) -> Result<(Plane, Plane)> {
    let mut gx = Plane::new(p.w, p.h)?;
    let mut gy = Plane::new(p.w, p.h)?;
    for y in 0..p.h {
        for x in 0..p.w {
            let (xi, yi) = (x as isize, y as isize);
            gx.set(x, y, 0.5 * (p.sample(xi + 1, yi) - p.sample(xi - 1, yi)));
            gy.set(x, y, 0.5 * (p.sample(xi, yi + 1) - p.sample(xi, yi - 1)));
        }
    }
    Ok((gx, gy))
}

/// Structure-tensor sums `(Σgx², Σgy², Σgx·gy)` over the 3 × 3 window at `(x, y)`.
fn window_tensor(gx: &Plane, gy: &Plane, x: usize, y: usize) -> (f32, f32, f32) {
    let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
    for dy in -1isize..=1 {
        for dx in -1isize..=1 {
            let (xi, yi) = (x as isize + dx, y as isize + dy);
            let (u, v) = (gx.sample(xi, yi), gy.sample(xi, yi));
            a += u * u;
            b += v * v;
            c += u * v;
        }
    }
    (a, b, c)
}

/// Quantised edge tangent (unit vector, one of eight directions) and coherence of one structure tensor.
fn edge_of(a: f32, b: f32, c: f32) -> ((f32, f32), f32) {
    let step = PI / 8.0;
    let gradient = 0.5 * (2.0 * c).atan2(a - b);
    let tangent = ((gradient + FRAC_PI_2) / step).round() * step;
    let trace = a + b;
    let disc = ((a - b) * (a - b) * 0.25 + c * c).sqrt();
    let coh = if trace > 1e-12 { (2.0 * disc / trace).powi(2).min(1.0) } else { 0.0 };
    ((tangent.cos(), tangent.sin()), coh)
}

/// Structure tensor of `p`, quantised to the eight edge directions.
fn structure(p: &Plane) -> Result<Field> {
    let (gx, gy) = gradients(p)?;
    let mut dir = Vec::with_capacity(p.w * p.h);
    let mut coh = Vec::with_capacity(p.w * p.h);
    for y in 0..p.h {
        for x in 0..p.w {
            let (a, b, c) = window_tensor(&gx, &gy, x, y);
            let (d, k) = edge_of(a, b, c);
            dir.push(d);
            coh.push(k);
        }
    }
    Ok(Field { w: p.w, dir, coh })
}

/// Clamped index of `v` (rounded to the nearest pixel) in `0..n`. `n` must be at least 1.
fn clamp_index(v: f32, n: usize) -> usize {
    (v.round() as isize).clamp(0, n as isize - 1) as usize
}

/// Edge-directed value of the output pixel `(ox, oy)` of an `s`-fold upscale of `src`.
///
/// The bicubic value is pulled towards the average of two bicubic samples one pixel either side along the
/// local edge. The pull is `coherence / 2`, so flat areas and noise stay isotropic, and along an edge the
/// average keeps linear ramps exact.
fn edge_sample(src: &Plane, field: &Field, s: usize, ox: usize, oy: usize) -> f32 {
    let inv = 1.0 / s as f32;
    let sx = (ox as f32 + 0.5) * inv - 0.5;
    let sy = (oy as f32 + 0.5) * inv - 0.5;
    let ix = clamp_index(sx, src.w);
    let iy = clamp_index(sy, src.h);
    let ((dx, dy), coh) = field.at(ix, iy);
    let iso = bicubic(src, sx, sy);
    let along = 0.5 * (bicubic(src, sx + dx, sy + dy) + bicubic(src, sx - dx, sy - dy));
    iso + 0.5 * coh * (along - iso)
}

/// Computes only the output window `win` = `(x, y, w, h)` of an `s`-fold upscale of `src`. Window coordinates
/// are relative to the output of `src` (its top-left is `(0, 0)`).
fn upscale_window(src: &Plane, field: &Field, s: usize, win: (usize, usize, usize, usize)) -> Result<Plane> {
    let (x0, y0, w, h) = win;
    let mut out = Plane::new(w, h)?;
    for oy in 0..h {
        for ox in 0..w {
            out.set(ox, oy, edge_sample(src, field, s, x0 + ox, y0 + oy));
        }
    }
    Ok(out)
}

/// Edge-directed upscale of a whole plane by an integer factor `s` (`1..=8`), computed per 256 × 256 tile.
///
/// Each core tile is upscaled from a crop with a 16-pixel margin on every side that is not the frame's edge.
/// The margin is wider than the operator's reach, so the tiles equal a whole-frame run and the seams are
/// invisible.
pub fn upscale_tiled(src: &Plane, s: usize) -> Result<Plane> {
    upscale_tiled_with(src, s, TileConfig::STANDARD)
}

/// [`upscale_tiled`] with the tile geometry `cfg` of a memory profile. The margin must exceed the upscale kernel's
/// reach (about 5 source pixels), which holds for both profiles.
pub fn upscale_tiled_with(src: &Plane, s: usize, cfg: TileConfig) -> Result<Plane> {
    check_scale(s)?;
    let mut out = Plane::new(scaled(src.w, s)?, scaled(src.h, s)?)?;
    for tile in plan_tiles_with(src.w as u32, src.h as u32, cfg) {
        let (px, py, pw, ph) = rect_of(tile.padded);
        let (cx, cy, cw, ch) = rect_of(tile.core);
        let pad = src.crop(px, py, pw, ph)?;
        let field = structure(&pad)?;
        let win = (cx.saturating_sub(px) * s, cy.saturating_sub(py) * s, cw * s, ch * s);
        let core = upscale_window(&pad, &field, s, win)?;
        out.paste(&core, cx * s, cy * s);
    }
    Ok(out)
}

/// Motion of one block: a displacement in quarter-pixel steps and the block's residual.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motion {
    dx: f32,
    dy: f32,
    cost: f32,
}

fn blocks_across(n: usize) -> usize {
    n.div_ceil(BLOCK)
}

fn motion_at(list: &[Motion], bw: usize, x: usize, y: usize) -> Motion {
    list.get((y / BLOCK) * bw + x / BLOCK).copied().unwrap_or_default()
}

/// Sum of squared differences of the block at `(x0, y0)` in `c` against `f` displaced by `(mx, my)`.
fn block_cost(c: &Plane, f: &Plane, x0: usize, y0: usize, mx: f32, my: f32) -> f32 {
    let mut sum = 0.0f32;
    for y in y0..(y0 + BLOCK).min(c.h) {
        for x in x0..(x0 + BLOCK).min(c.w) {
            let d = c.at(x, y) - bilinear(f, x as f32 + mx, y as f32 + my);
            sum += d * d;
        }
    }
    sum
}

/// Best integer displacement of the block at `(x0, y0)` within `±s`, as `(dx, dy, cost)`. Ties keep the
/// earlier candidate, and the zero displacement is tried first.
fn best_integer(c: &Plane, f: &Plane, x0: usize, y0: usize, s: isize) -> (f32, f32, f32) {
    let mut best = (0.0f32, 0.0f32);
    let mut cost = block_cost(c, f, x0, y0, 0.0, 0.0);
    for dy in -s..=s {
        for dx in -s..=s {
            let k = block_cost(c, f, x0, y0, dx as f32, dy as f32);
            if k < cost {
                cost = k;
                best = (dx as f32, dy as f32);
            }
        }
    }
    (best.0, best.1, cost)
}

/// Quarter-pixel refinement around an integer displacement `start` = `(dx, dy, cost)`.
fn refine(c: &Plane, f: &Plane, x0: usize, y0: usize, start: (f32, f32, f32)) -> (f32, f32, f32) {
    let (cx, cy, mut cost) = start;
    let (mut bx, mut by) = (cx, cy);
    for qy in -2..=2 {
        for qx in -2..=2 {
            let (mx, my) = (cx + qx as f32 * 0.25, cy + qy as f32 * 0.25);
            let k = block_cost(c, f, x0, y0, mx, my);
            if k < cost {
                cost = k;
                bx = mx;
                by = my;
            }
        }
    }
    (bx, by, cost)
}

/// Motion of every block of `c` towards `f`: exhaustive integer search within `±search`, then a quarter-pixel
/// refinement.
fn block_motion(c: &Plane, f: &Plane, search: usize) -> Vec<Motion> {
    let (bw, bh) = (blocks_across(c.w), blocks_across(c.h));
    let s = search as isize;
    let mut out = Vec::with_capacity(bw * bh);
    for by in 0..bh {
        for bx in 0..bw {
            let (x0, y0) = (bx * BLOCK, by * BLOCK);
            let (dx, dy, cost) = refine(c, f, x0, y0, best_integer(c, f, x0, y0, s));
            out.push(Motion { dx, dy, cost });
        }
    }
    out
}

/// Adds to `acc` and `count` the samples of `f` that agree with the reference `c` within `reject`.
fn accumulate(c: &Plane, f: &Plane, search: usize, reject: f32, acc: &mut [f32], count: &mut [f32]) {
    let motion = block_motion(c, f, search);
    let bw = blocks_across(c.w);
    for y in 0..c.h {
        for x in 0..c.w {
            let m = motion_at(&motion, bw, x, y);
            let i = y * c.w + x;
            let v = bilinear(f, x as f32 + m.dx, y as f32 + m.dy);
            let reference = c.data.get(i).copied().unwrap_or(0.0);
            if (v - reference).abs() <= reject {
                if let Some(a) = acc.get_mut(i) {
                    *a += v;
                }
                if let Some(w) = count.get_mut(i) {
                    *w += 1.0;
                }
            }
        }
    }
}

/// Fuses `frames` around `center`, `frames[center]` being the reference.
///
/// Every other frame is aligned to the reference block by block (sub-pixel, bilinear). A sample joins the
/// average only if it lies within `reject` of the reference, which drops occluded and moving pixels instead
/// of smearing them into ghosts. Independent noise averages out, and detail that survives the alignment is
/// kept.
pub fn fuse_temporal(frames: &[Plane], center: usize, search: usize, reject: f32) -> Result<Plane> {
    let c = frames.get(center).ok_or(UpscaleError::Mismatch)?;
    if !reject.is_finite() || reject < 0.0 {
        return Err(UpscaleError::BadParam);
    }
    let mut acc = c.data.clone();
    let mut count = vec![1.0f32; c.w * c.h];
    for (k, f) in frames.iter().enumerate() {
        if k == center {
            continue;
        }
        if f.w != c.w || f.h != c.h {
            return Err(UpscaleError::Mismatch);
        }
        accumulate(c, f, search, reject, &mut acc, &mut count);
    }
    let data = acc.iter().zip(&count).map(|(&a, &w)| a / w).collect();
    Plane::from_vec(c.w, c.h, data)
}

/// Separable box blur of radius `r`, edges clamped.
fn box_blur(p: &Plane, r: usize) -> Result<Plane> {
    let r = r as isize;
    let norm = 1.0 / (2 * r + 1) as f32;
    let mut tmp = Plane::new(p.w, p.h)?;
    let mut out = Plane::new(p.w, p.h)?;
    for y in 0..p.h {
        for x in 0..p.w {
            let mut s = 0.0f32;
            for k in -r..=r {
                s += p.sample(x as isize + k, y as isize);
            }
            tmp.set(x, y, s * norm);
        }
    }
    for y in 0..p.h {
        for x in 0..p.w {
            let mut s = 0.0f32;
            for k in -r..=r {
                s += tmp.sample(x as isize, y as isize + k);
            }
            out.set(x, y, s * norm);
        }
    }
    Ok(out)
}

/// Splits `p` into a low band (box blur) and a high band (`p - low`), so `low + high == p`.
pub fn split_frequencies(p: &Plane, radius: usize) -> Result<(Plane, Plane)> {
    let low = box_blur(p, radius)?;
    let high = Plane::zip_map(p, &low, |v, l| v - l)?;
    Ok((low, high))
}

/// Smooths the low band across the 8 × 8 block grid: pixels on each side of a block edge move towards their
/// 3 × 3 mean; interiors are untouched. `strength` 0 is no change, 1 is the full mean.
pub fn deblock_low(low: &Plane, strength: f32) -> Result<Plane> {
    check_unit(strength)?;
    let mut out = Plane::new(low.w, low.h)?;
    for y in 0..low.h {
        for x in 0..low.w {
            let v = low.at(x, y);
            let on_edge = x % BLOCK == 0 || x % BLOCK == BLOCK - 1 || y % BLOCK == 0 || y % BLOCK == BLOCK - 1;
            let result = if on_edge && strength > 0.0 {
                let (xi, yi) = (x as isize, y as isize);
                let mut s = 0.0f32;
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        s += low.sample(xi + dx, yi + dy);
                    }
                }
                v + strength * (s / 9.0 - v)
            } else {
                v
            };
            out.set(x, y, result);
        }
    }
    Ok(out)
}

/// Soft highlight shoulder: identity up to `KNEE`, then approaches `1.0` without reaching it.
fn shoulder(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= KNEE { v } else { KNEE + (1.0 - KNEE) * ((v - KNEE) / (1.0 - KNEE)).tanh() }
}

/// Local contrast: `low + (1 + amount) · (p - low)` with a soft highlight shoulder, so whites are compressed
/// rather than clipped. `amount` is `0..=1`; `0` returns the plane unchanged.
pub fn apply_detail(p: &Plane, amount: f32) -> Result<Plane> {
    check_unit(amount)?;
    let low = box_blur(p, DETAIL_RADIUS)?;
    Plane::zip_map(p, &low, |v, l| shoulder(l + (1.0 + amount) * (v - l)))
}

/// Deterministic hash of a pixel and a seed, in `0..1`.
fn hash01(x: u64, y: u64, seed: u64) -> f32 {
    let mut h = seed ^ x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ y.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Adds film grain to a whole plane. See [`add_grain_at`].
pub fn add_grain(p: &Plane, amount: f32, seed: u64) -> Result<Plane> {
    add_grain_at(p, 0, 0, amount, seed)
}

/// Adds film grain to a plane whose top-left pixel is `(ox, oy)` in the full output, so a tile gets the same
/// pattern as the whole frame. The amplitude is `amount · 0.04`, and values are clamped to `0..=1`.
pub fn add_grain_at(p: &Plane, ox: usize, oy: usize, amount: f32, seed: u64) -> Result<Plane> {
    check_unit(amount)?;
    let mut out = Plane::new(p.w, p.h)?;
    for y in 0..p.h {
        for x in 0..p.w {
            let n = 2.0 * hash01((ox + x) as u64, (oy + y) as u64, seed) - 1.0;
            out.set(x, y, (p.at(x, y) + amount * GRAIN_LEVEL * n).clamp(0.0, 1.0));
        }
    }
    Ok(out)
}

/// Output value at `p` for time `t`, from the forward motion `f` of `p`'s block in `a` and the backward motion
/// `g` of the block that `p` reaches in `b`.
fn mid_sample(a: &Plane, b: &Plane, f: Motion, g: Motion, t: f32, p: (f32, f32)) -> f32 {
    let pa = (p.0 - t * f.dx, p.1 - t * f.dy);
    let pb = (p.0 + (1.0 - t) * f.dx, p.1 + (1.0 - t) * f.dy);
    let consistent = (f.dx + g.dx).abs() <= 1.0 && (f.dy + g.dy).abs() <= 1.0;
    let va = bilinear(a, pa.0, pa.1);
    let vb = bilinear(b, pb.0, pb.1);
    if consistent {
        (1.0 - t) * va + t * vb
    } else if f.cost <= g.cost {
        va
    } else {
        vb
    }
}

/// Intermediate frame at time `t` (`0` = `a`, `1` = `b`) from two frames.
///
/// Blocks of `a` and of `b` are matched to the other frame. A pixel of the output is sampled from `a` at
/// `p − t·v` and from `b` at `p + (1 − t)·v`, where `v` is the forward motion of its block. If the backward
/// motion agrees with `−v`, the two samples are blended. If it does not (occlusion), only the side whose
/// block matched better is used, so a region visible in one frame alone is not blended with the other.
/// `t = 0` and `t = 1` return `a` and `b` unchanged.
pub fn interpolate_at(a: &Plane, b: &Plane, t: f32) -> Result<Plane> {
    if a.w != b.w || a.h != b.h {
        return Err(UpscaleError::Mismatch);
    }
    check_unit(t)?;
    if t <= 0.0 {
        return Ok(a.clone());
    }
    if t >= 1.0 {
        return Ok(b.clone());
    }
    let fwd = block_motion(a, b, SEARCH);
    let bwd = block_motion(b, a, SEARCH);
    let bw = blocks_across(a.w);
    let mut out = Plane::new(a.w, a.h)?;
    for y in 0..a.h {
        for x in 0..a.w {
            let f = motion_at(&fwd, bw, x, y);
            let p = (x as f32, y as f32);
            let pb = (p.0 + (1.0 - t) * f.dx, p.1 + (1.0 - t) * f.dy);
            let g = motion_at(&bwd, bw, clamp_index(pb.0, b.w), clamp_index(pb.1, b.h));
            out.set(x, y, mid_sample(a, b, f, g, t, p));
        }
    }
    Ok(out)
}

/// Settings of one `4K AI Ultra` run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Frames fused around the centre (`1` disables temporal fusion).
    pub frames: usize,
    /// Integer upscale factor, `1..=8`.
    pub scale: usize,
    /// De-blocking strength on the low band, `0..=1`.
    pub deblock: f32,
    /// Local contrast amount, `0..=1`.
    pub detail: f32,
    /// Film grain amount, `0..=1`.
    pub grain: f32,
    /// Target frame rate for intermediate frames from [`interpolate_at`] (`0` keeps the source rate).
    pub fps: u32,
}

/// The six ready-made `4K AI Ultra` presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset4k {
    UltraCrisp,
    RestauracaoCinema,
    ResgateComprimido,
    AnimeTraco,
    Fluido120,
    Master8k,
}

impl Preset4k {
    pub const ALL: [Preset4k; 6] = [
        Preset4k::UltraCrisp,
        Preset4k::RestauracaoCinema,
        Preset4k::ResgateComprimido,
        Preset4k::AnimeTraco,
        Preset4k::Fluido120,
        Preset4k::Master8k,
    ];

    /// Display name (PT-BR).
    pub const fn label(self) -> &'static str {
        match self {
            Preset4k::UltraCrisp => "4K Ultra Crisp (Esportes & Ação)",
            Preset4k::RestauracaoCinema => "Restauração Cinema & Retrato Natural",
            Preset4k::ResgateComprimido => "Resgate de Vídeo Comprimido (TikTok/WhatsApp)",
            Preset4k::AnimeTraco => "Anime & Traço 2D Cirúrgico",
            Preset4k::Fluido120 => "120 FPS Fluid Slow-Mo",
            Preset4k::Master8k => "8K Master Remaster",
        }
    }

    pub const fn settings(self) -> Settings {
        match self {
            Preset4k::UltraCrisp => Settings { frames: 5, scale: 4, deblock: 0.0, detail: 0.6, grain: 0.0, fps: 0 },
            Preset4k::RestauracaoCinema => Settings { frames: 3, scale: 2, deblock: 0.5, detail: 0.2, grain: 0.1, fps: 0 },
            Preset4k::ResgateComprimido => Settings { frames: 3, scale: 4, deblock: 1.0, detail: 0.3, grain: 0.0, fps: 0 },
            Preset4k::AnimeTraco => Settings { frames: 1, scale: 4, deblock: 0.7, detail: 0.4, grain: 0.0, fps: 0 },
            Preset4k::Fluido120 => Settings { frames: 1, scale: 1, deblock: 0.2, detail: 0.0, grain: 0.0, fps: 120 },
            Preset4k::Master8k => Settings { frames: 5, scale: 8, deblock: 0.4, detail: 0.5, grain: 0.15, fps: 0 },
        }
    }
}

/// The per-tile stages on a crop of the source. `core` is the window to keep, in crop coordinates; `origin` is
/// its top-left in the full output, which is where the grain pattern is anchored.
fn run_window(frames: &[Plane], st: &Settings, core: (usize, usize, usize, usize), origin: (usize, usize)) -> Result<Plane> {
    let center = frames.len() / 2;
    let merged = if frames.len() > 1 {
        fuse_temporal(frames, center, SEARCH, REJECT)?
    } else {
        frames.first().ok_or(UpscaleError::Empty)?.clone()
    };
    let merged = merged.sanitized();
    let (low, high) = split_frequencies(&merged, LOW_RADIUS)?;
    let low = deblock_low(&low, st.deblock)?;
    let base = Plane::zip_map(&low, &high, |l, h| l + h)?;
    let base = apply_detail(&base, st.detail)?;
    let field = structure(&base)?;
    let s = st.scale;
    let (cx, cy, cw, ch) = core;
    let win = upscale_window(&base, &field, s, (cx * s, cy * s, cw * s, ch * s))?;
    add_grain_at(&win, origin.0, origin.1, st.grain, GRAIN_SEED)
}

/// Runs the `4K AI Ultra` luma pipeline over `frames` (exactly `settings.frames` planes of equal size; the
/// centre one is the reference). Each 256 × 256 core tile is computed from a window with [`HALO`] pixels of
/// context, and the core is pasted into the output.
pub fn process_luma(frames: &[Plane], st: &Settings) -> Result<Plane> {
    process_luma_with(frames, st, TileConfig::STANDARD)
}

/// [`process_luma`] with the core tile geometry `cfg`. Each core is computed from a window with [`HALO`] pixels of
/// context whatever the geometry, so the stitched result does not depend on the tile size.
pub fn process_luma_with(frames: &[Plane], st: &Settings, cfg: TileConfig) -> Result<Plane> {
    let first = frames.first().ok_or(UpscaleError::Empty)?;
    if frames.len() != st.frames {
        return Err(UpscaleError::Mismatch);
    }
    if frames.iter().any(|f| f.w != first.w || f.h != first.h) {
        return Err(UpscaleError::Mismatch);
    }
    check_scale(st.scale)?;
    check_unit(st.deblock)?;
    check_unit(st.detail)?;
    check_unit(st.grain)?;
    let (w, h, s) = (first.w, first.h, st.scale);
    let mut out = Plane::new(scaled(w, s)?, scaled(h, s)?)?;
    for tile in plan_tiles_with(w as u32, h as u32, cfg) {
        let (cx, cy, cw, ch) = rect_of(tile.core);
        let x0 = cx.saturating_sub(HALO);
        let y0 = cy.saturating_sub(HALO);
        let x1 = cx.saturating_add(cw).saturating_add(HALO).min(w);
        let y1 = cy.saturating_add(ch).saturating_add(HALO).min(h);
        let crops = frames
            .iter()
            .map(|f| f.crop(x0, y0, x1 - x0, y1 - y0))
            .collect::<Result<Vec<Plane>>>()?;
        let core = (cx.saturating_sub(x0), cy.saturating_sub(y0), cw, ch);
        let block = run_window(&crops, st, core, (cx * s, cy * s))?;
        out.paste(&block, cx * s, cy * s);
    }
    Ok(out)
}

/// Estimated working memory of one tile, in bytes: the source window (`frames` planes plus about twelve
/// planes of intermediates, including the structure tensor) and the upscaled core. `None` for an out-of-range
/// scale or zero frames.
pub fn tile_working_bytes(scale: usize, frames: usize) -> Option<usize> {
    tile_working_bytes_with(TileConfig::STANDARD, scale, frames)
}

/// [`tile_working_bytes`] for the core geometry `cfg`: the window is the core plus [`HALO`] on each side.
pub fn tile_working_bytes_with(cfg: TileConfig, scale: usize, frames: usize) -> Option<usize> {
    if check_scale(scale).is_err() || frames == 0 {
        return None;
    }
    let tile = cfg.core as usize;
    let side = tile.checked_add(HALO.checked_mul(2)?)?;
    let window_floats = frames.checked_add(12)?.checked_mul(side.checked_mul(side)?)?;
    let out_side = tile.checked_mul(scale)?;
    let core_floats = out_side.checked_mul(out_side)?;
    window_floats.checked_add(core_floats)?.checked_mul(BYTES_PER_F32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1024 * 1024;

    fn hash_plane(w: usize, h: usize, seed: u64) -> Plane {
        let data = (0..w * h).map(|i| hash01((i % w) as u64, (i / w) as u64, seed)).collect();
        Plane::from_vec(w, h, data).expect("plane")
    }

    fn max_abs_diff(a: &Plane, b: &Plane) -> f32 {
        a.as_slice().iter().zip(b.as_slice()).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn plane_rejects_empty_and_mismatched_input() {
        assert_eq!(Plane::new(0, 4), Err(UpscaleError::Empty));
        assert_eq!(Plane::from_vec(2, 2, vec![0.0; 3]), Err(UpscaleError::Mismatch));
    }

    #[test]
    fn halo_is_a_block_multiple_and_covers_the_tile_margin() {
        assert_eq!(HALO % BLOCK, 0);
        assert!(HALO >= crate::ai_tiles::TILE_OVERLAP as usize);
    }

    #[test]
    fn upscale_2x_and_4x_dimensions() {
        let src = Plane::new(10, 7).expect("src");
        assert_eq!(upscale_tiled(&src, 2).expect("2x").width(), 20);
        let up4 = upscale_tiled(&src, 4).expect("4x");
        assert_eq!((up4.width(), up4.height()), (40, 28));
        assert_eq!(upscale_tiled(&src, 9), Err(UpscaleError::BadScale));
    }

    #[test]
    fn constant_image_stays_constant_at_every_scale() {
        let src = Plane::from_vec(9, 9, vec![0.37; 81]).expect("src");
        for s in [1usize, 2, 4] {
            let up = upscale_tiled(&src, s).expect("upscale");
            assert!(up.as_slice().iter().all(|v| (v - 0.37).abs() < 1e-5), "scale {s}");
        }
    }

    #[test]
    fn linear_ramp_is_reproduced_away_from_the_border() {
        let (w, h) = (24usize, 24usize);
        let data = (0..w * h).map(|i| 0.1 * (i % w) as f32 + 0.05 * (i / w) as f32).collect();
        let src = Plane::from_vec(w, h, data).expect("src");
        let up = upscale_tiled(&src, 2).expect("upscale");
        for oy in 6..(h * 2 - 6) {
            for ox in 6..(w * 2 - 6) {
                let sx = (ox as f32 + 0.5) * 0.5 - 0.5;
                let sy = (oy as f32 + 0.5) * 0.5 - 0.5;
                let want = 0.1 * sx + 0.05 * sy;
                assert!((up.at(ox, oy) - want).abs() < 1e-4, "({ox},{oy})");
            }
        }
    }

    #[test]
    fn tiled_upscale_matches_the_whole_frame_across_tile_seams() {
        // 520 × 260 spans three tiles across and two down, so seams cross the frame.
        let src = hash_plane(520, 260, 7);
        let whole = edge_upscale_whole(&src, 2);
        let tiled = upscale_tiled(&src, 2).expect("tiled");
        assert_eq!((whole.width(), whole.height()), (tiled.width(), tiled.height()));
        assert!(max_abs_diff(&whole, &tiled) < 1e-5, "seam difference {}", max_abs_diff(&whole, &tiled));
    }

    /// Reference: the whole frame in one window, no tiling.
    fn edge_upscale_whole(src: &Plane, s: usize) -> Plane {
        let field = structure(src).expect("field");
        let (ow, oh) = (src.width() * s, src.height() * s);
        upscale_window(src, &field, s, (0, 0, ow, oh)).expect("whole")
    }

    #[test]
    fn process_luma_tiles_match_the_whole_frame() {
        // 280 × 64 spans two core tiles across (256 + 24), so one seam crosses the frame.
        let st = Preset4k::RestauracaoCinema.settings();
        let frames: Vec<Plane> = (0..st.frames).map(|k| hash_plane(280, 64, 20 + k as u64)).collect();
        let tiled = process_luma(&frames, &st).expect("tiled");
        let whole = run_window(&frames, &st, (0, 0, 280, 64), (0, 0)).expect("whole");
        assert_eq!((tiled.width(), tiled.height()), (560, 128));
        assert!(max_abs_diff(&whole, &tiled) < 1e-5, "tile difference {}", max_abs_diff(&whole, &tiled));
    }

    #[test]
    fn temporal_fusion_of_exact_shifts_recovers_the_reference() {
        let (w, h) = (64usize, 24usize);
        let g = |x: f32| 0.5 + 0.4 * (0.4 * x).sin();
        let frame = |k: i32| {
            let data = (0..w * h).map(|i| g((i % w) as f32 - k as f32)).collect();
            Plane::from_vec(w, h, data).expect("frame")
        };
        let frames: Vec<Plane> = (0..5).map(frame).collect();
        let fused = fuse_temporal(&frames, 2, SEARCH, REJECT).expect("fuse");
        let reference = &frames[2];
        for y in 0..h {
            for x in 16..w - 16 {
                assert!((fused.at(x, y) - reference.at(x, y)).abs() < 1e-5, "({x},{y})");
            }
        }
    }

    #[test]
    fn temporal_fusion_reduces_independent_noise() {
        let (w, h) = (64usize, 32usize);
        let pattern = |x: usize| 0.5 + 0.2 * (0.1 * x as f32).sin();
        let noisy = |k: u64| {
            let data = (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    pattern(x) + 0.05 * (2.0 * hash01(x as u64, y as u64, 100 + k) - 1.0)
                })
                .collect();
            Plane::from_vec(w, h, data).expect("noisy")
        };
        let frames: Vec<Plane> = (0..5).map(noisy).collect();
        // Search 0: the frames share the same geometry, so only the noise differs.
        let fused = fuse_temporal(&frames, 2, 0, 1.0).expect("fuse");
        let (mut err_centre, mut err_fused, mut n) = (0.0f32, 0.0f32, 0usize);
        for y in 0..h {
            for x in 16..w - 16 {
                let p = pattern(x);
                err_centre += (frames[2].at(x, y) - p).abs();
                err_fused += (fused.at(x, y) - p).abs();
                n += 1;
            }
        }
        assert!(err_fused / (n as f32) < err_centre / (n as f32));
    }

    #[test]
    fn low_and_high_bands_add_back_to_the_source() {
        let src = hash_plane(16, 12, 3);
        let (low, high) = split_frequencies(&src, LOW_RADIUS).expect("split");
        let back = Plane::zip_map(&low, &high, |l, h| l + h).expect("sum");
        assert!(max_abs_diff(&back, &src) < 1e-6);
    }

    #[test]
    fn deblocking_narrows_a_block_edge_and_leaves_flat_areas_alone() {
        let (w, h) = (32usize, 8usize);
        let step = Plane::from_vec(w, h, (0..w * h).map(|i| if ((i % w) / BLOCK) % 2 == 0 { 0.4 } else { 0.6 }).collect()).expect("step");
        let out = deblock_low(&step, 1.0).expect("deblock");
        let before = (step.at(8, 3) - step.at(7, 3)).abs();
        let after = (out.at(8, 3) - out.at(7, 3)).abs();
        assert!(after < before, "{after} !< {before}");
        let flat = Plane::from_vec(w, h, vec![0.5; w * h]).expect("flat");
        assert!(max_abs_diff(&deblock_low(&flat, 1.0).expect("flat"), &flat) < 1e-6);
    }

    #[test]
    fn detail_and_grain_keep_values_in_range() {
        let src = hash_plane(12, 12, 9);
        assert!(max_abs_diff(&apply_detail(&src, 0.0).expect("detail"), &src) < 1e-5);
        let bright = Plane::from_vec(4, 4, vec![1.0; 16]).expect("bright");
        assert!(apply_detail(&bright, 1.0).expect("bright").as_slice().iter().all(|&v| v < 1.0));
        let grained = add_grain(&src, 1.0, 42).expect("grain");
        assert!(grained.as_slice().iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert_eq!(add_grain(&src, 0.5, 42).expect("a"), add_grain(&src, 0.5, 42).expect("b"));
        assert!(max_abs_diff(&add_grain(&src, 0.0, 42).expect("zero"), &src) < 1e-6);
        assert_eq!(add_grain(&src, 1.5, 42), Err(UpscaleError::BadParam));
    }

    #[test]
    fn grain_pattern_depends_on_absolute_position() {
        let zero = Plane::new(10, 10).expect("zero");
        let whole = add_grain(&zero, 1.0, 5).expect("whole");
        let part = add_grain_at(&Plane::new(4, 4).expect("part"), 3, 2, 1.0, 5).expect("part");
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(part.at(x, y), whole.at(3 + x, 2 + y));
            }
        }
    }

    #[test]
    fn midframe_of_a_moving_square_sits_between_its_positions() {
        // A bright 8-pixel square moves 4 pixels to the right between the two frames.
        let (w, h) = (48usize, 16usize);
        let square = |x0: usize| {
            Plane::from_vec(w, h, (0..w * h).map(|i| if (i % w) >= x0 && (i % w) < x0 + 8 { 1.0 } else { 0.0 }).collect()).expect("square")
        };
        let (a, b) = (square(8), square(12));
        let mid = interpolate_at(&a, &b, 0.5).expect("mid");
        assert!(mid.at(14, 8) > 0.9, "centre of the midframe square is {}", mid.at(14, 8));
        assert!(mid.at(2, 8) < 0.1, "background is {}", mid.at(2, 8));
        assert_eq!(interpolate_at(&a, &b, 1.5), Err(UpscaleError::BadParam));
    }

    #[test]
    fn interpolation_at_the_ends_returns_the_source_frames() {
        let a = hash_plane(16, 16, 1);
        let b = hash_plane(16, 16, 2);
        assert_eq!(interpolate_at(&a, &b, 0.0).expect("t0"), a);
        assert_eq!(interpolate_at(&a, &b, 1.0).expect("t1"), b);
    }

    #[test]
    fn pipeline_runs_every_preset_and_stays_in_range() {
        for preset in Preset4k::ALL {
            let st = preset.settings();
            let frames: Vec<Plane> = (0..st.frames).map(|k| hash_plane(40, 24, k as u64)).collect();
            let out = process_luma(&frames, &st).expect("pipeline");
            assert_eq!((out.width(), out.height()), (40 * st.scale, 24 * st.scale), "{}", preset.label());
            assert!(out.as_slice().iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        }
        let st = Preset4k::RestauracaoCinema.settings();
        let frames: Vec<Plane> = (0..st.frames).map(|k| hash_plane(40, 24, k as u64)).collect();
        assert_eq!(process_luma(&frames[..1], &st), Err(UpscaleError::Mismatch));
    }

    #[test]
    fn survival_tiles_match_the_whole_frame() {
        // 300 × 140 with 128-pixel cores: seams cross the frame in both directions.
        let src = hash_plane(300, 140, 11);
        let whole = edge_upscale_whole(&src, 2);
        let tiled = upscale_tiled_with(&src, 2, TileConfig::SURVIVAL).expect("tiled");
        assert!(max_abs_diff(&whole, &tiled) < 1e-5, "seam difference {}", max_abs_diff(&whole, &tiled));
    }

    #[test]
    fn survival_pipeline_matches_the_standard_tiling() {
        let st = Preset4k::RestauracaoCinema.settings();
        let frames: Vec<Plane> = (0..st.frames).map(|k| hash_plane(300, 64, 30 + k as u64)).collect();
        let small = process_luma_with(&frames, &st, TileConfig::SURVIVAL).expect("survival");
        let standard = process_luma_with(&frames, &st, TileConfig::STANDARD).expect("standard");
        assert!(max_abs_diff(&small, &standard) < 1e-5, "tiling difference {}", max_abs_diff(&small, &standard));
    }

    #[test]
    fn survival_tile_working_set_is_under_6_mb_up_to_factor_four() {
        let bytes = tile_working_bytes_with(TileConfig::SURVIVAL, 4, 5).unwrap_or(usize::MAX);
        assert!(bytes < 6_000_000, "{bytes} bytes");
    }

    #[test]
    fn tile_working_set_stays_under_32_mib() {
        for s in [2usize, 4, 8] {
            let bytes = tile_working_bytes(s, 5).unwrap_or(usize::MAX);
            assert!(bytes < 32 * MIB, "scale {s}: {bytes} bytes");
        }
        assert!(tile_working_bytes(4, 5).unwrap_or(usize::MAX) < 16 * MIB);
        assert_eq!(tile_working_bytes(9, 1), None);
        assert_eq!(tile_working_bytes(2, 0), None);
    }

    #[test]
    fn preset_names_are_unique_and_settings_are_in_range() {
        let names: std::collections::BTreeSet<&str> = Preset4k::ALL.iter().map(|p| p.label()).collect();
        assert_eq!(names.len(), Preset4k::ALL.len());
        for p in Preset4k::ALL {
            let s = p.settings();
            assert!((1..=MAX_SCALE).contains(&s.scale) && s.frames >= 1);
            for v in [s.deblock, s.detail, s.grain] {
                assert!((0.0..=1.0).contains(&v), "{}", p.label());
            }
        }
    }
}
