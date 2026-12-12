//! After Effects vault: parametric effect presets in six library categories.
//!
//! The vault stores **families** (a look: its tracks and tags) and their **variants** (a duration in
//! frames and an intensity). A preset is built from one family and one variant on demand, so the
//! whole library lives in the binary as constant data (no heap until a preset is listed).
//!
//! Track shapes:
//! * [`Shape::Keys`] — keyframes `(fraction of the duration, value)`; the variant scales every value's
//!   distance from `base` by its intensity, so `base` is the neutral value of the parameter.
//! * [`Shape::Wave`] — a damped sine around `base` (wiggle, shake, heartbeat), sampled as keyframes.
//! * [`Shape::Hold`] — a constant `base`.
//! * Position tracks (`motion` / `position`) move the frame centre along `dir` (a unit vector) by the
//!   displacement the shape produces, in pixels.
//! * Colour tracks carry a constant RGBA colour.
//!
//! Everything here is pure data and arithmetic: no engine types, no allocation for the tables.

/// Frames per second the variant durations are written for.
pub const FPS: f32 = 24.0;
/// Centre of a 1920 × 1080 frame: the origin of position displacements.
pub const FRAME_CENTER: (f32, f32) = (960.0, 540.0);

/// The six library categories, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Transicoes,
    Shakes,
    Velocity,
    GlowLuz,
    CorLuts,
    TextoAnimacao,
    Audio,
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Category; 7] = [Category::Transicoes, Category::Shakes, Category::Velocity, Category::GlowLuz, Category::CorLuts, Category::TextoAnimacao, Category::Audio];

    /// Display name (the second level of a preset's `▸` path).
    pub const fn label(self) -> &'static str {
        match self {
            Category::Transicoes => "Transições",
            Category::Shakes => "Shakes & Wiggle",
            Category::Velocity => "Velocity",
            Category::GlowLuz => "Glow & Luz",
            Category::CorLuts => "Cor & LUTs",
            Category::TextoAnimacao => "Texto & Animação",
            Category::Audio => "Áudio & Mixagem",
        }
    }

    /// The number of presets this category ships with.
    pub const fn target(self) -> usize {
        match self {
            Category::Transicoes => 180,
            Category::Shakes => 150,
            Category::Velocity => 100,
            Category::GlowLuz => 90,
            Category::CorLuts => 70,
            Category::TextoAnimacao => 60,
            Category::Audio => 120,
        }
    }
}

/// Where a preset's keyframes sit on the clip it is applied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Stretched over the clip.
    Scale,
    /// Kept at the clip's in point.
    In,
    /// Kept at the clip's out point.
    Out,
}

/// An intensity and duration variant of a family.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Var {
    pub label: &'static str,
    pub frames: u16,
    pub amp: f32,
}

/// A damped oscillation: `amp · e^(-decay·t) · sin(2π·hz·t)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub hz: f32,
    pub amp: f32,
    pub decay: f32,
}

/// How a track's value evolves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Keys(&'static [(f32, f32)]),
    Wave(Wave),
    Hold,
}

/// One animated (or constant) parameter of one effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub effect: &'static str,
    pub param: &'static str,
    pub base: f32,
    pub shape: Shape,
    /// Unit direction of a position track (ignored otherwise).
    pub dir: (f32, f32),
    /// Constant colour of a colour track (overrides `base` and `shape`).
    pub color: Option<[f32; 4]>,
}

/// A look: its category, name, search tags, anchor, variants and tracks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Family {
    pub category: Category,
    pub name: &'static str,
    pub tags: &'static str,
    pub anchor: Anchor,
    pub vars: &'static [Var],
    pub tracks: &'static [Track],
}

/// One resolved parameter of a built preset.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Points `(seconds, value)`; a single point is a constant.
    Scalar(Vec<(f32, f32)>),
    /// Displacement points `(seconds, px)` along `dir` from [`FRAME_CENTER`].
    Along { dir: (f32, f32), points: Vec<(f32, f32)> },
    /// A constant RGBA colour.
    Colour([f32; 4]),
}

/// One effect parameter of a built preset.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub effect: &'static str,
    pub param: &'static str,
    pub value: Value,
}

/// A ready preset: a family at one variant.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub category: Category,
    pub name: String,
    pub description: String,
    pub anchor: Anchor,
    pub seconds: f32,
    pub lanes: Vec<Lane>,
}

// ---------------------------------------------------------------- table helpers (const)

const fn key(effect: &'static str, param: &'static str, base: f32, keys: &'static [(f32, f32)]) -> Track {
    Track { effect, param, base, shape: Shape::Keys(keys), dir: (0.0, 0.0), color: None }
}

const fn wave(effect: &'static str, param: &'static str, base: f32, hz: f32, amp: f32, decay: f32) -> Track {
    Track { effect, param, base, shape: Shape::Wave(Wave { hz, amp, decay }), dir: (0.0, 0.0), color: None }
}

const fn hold(effect: &'static str, param: &'static str, base: f32) -> Track {
    Track { effect, param, base, shape: Shape::Hold, dir: (0.0, 0.0), color: None }
}

const fn colour(effect: &'static str, param: &'static str, c: [f32; 4]) -> Track {
    Track { effect, param, base: 0.0, shape: Shape::Hold, dir: (0.0, 0.0), color: Some(c) }
}

const fn along(dir: (f32, f32), keys: &'static [(f32, f32)]) -> Track {
    Track { effect: "motion", param: "position", base: 0.0, shape: Shape::Keys(keys), dir, color: None }
}

const fn along_wave(dir: (f32, f32), hz: f32, amp: f32, decay: f32) -> Track {
    Track { effect: "motion", param: "position", base: 0.0, shape: Shape::Wave(Wave { hz, amp, decay }), dir, color: None }
}

const fn fam(category: Category, name: &'static str, tags: &'static str, anchor: Anchor, vars: &'static [Var], tracks: &'static [Track]) -> Family {
    Family { category, name, tags, anchor, vars, tracks }
}

const fn var(label: &'static str, frames: u16, amp: f32) -> Var {
    Var { label, frames, amp }
}

const TR: Category = Category::Transicoes;
const SH: Category = Category::Shakes;
const VE: Category = Category::Velocity;
const GL: Category = Category::GlowLuz;
const CO: Category = Category::CorLuts;
const TX: Category = Category::TextoAnimacao;
const IN: Anchor = Anchor::In;
const OUT: Anchor = Anchor::Out;
const SC: Anchor = Anchor::Scale;

const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
const DIAG_NE: (f32, f32) = (D, -D);
const DIAG_NW: (f32, f32) = (-D, -D);
const DIAG_SE: (f32, f32) = (D, D);
const DIAG_SW: (f32, f32) = (-D, D);
const HORIZ: (f32, f32) = (1.0, 0.0);
const VERT: (f32, f32) = (0.0, 1.0);

// Variant sets. Frames at 24 fps; `amp` scales each track's deviation from its base.
const V3Z: &[Var] = &[var("Rápido 6f", 6, 1.0), var("Médio 12f", 12, 0.85), var("Suave 20f", 20, 0.7)];
const V5: &[Var] = &[var("Ultra 4f", 4, 1.0), var("Rápido 6f", 6, 0.9), var("Médio 12f", 12, 0.8), var("Suave 20f", 20, 0.7), var("Lento 30f", 30, 0.6)];
const V4: &[Var] = &[var("Ultra 4f", 4, 1.0), var("Rápido 6f", 6, 0.9), var("Médio 12f", 12, 0.8), var("Suave 20f", 20, 0.7)];
const V3: &[Var] = &[var("Rápido 6f", 6, 0.9), var("Médio 12f", 12, 0.8), var("Suave 20f", 20, 0.7)];
const V5K: &[Var] = &[var("Pulso 2f", 2, 1.0), var("Pulso 3f", 3, 0.9), var("Pulso 4f", 4, 0.8), var("Pulso 5f", 5, 0.7), var("Duplo 5f", 5, 1.0)];
const V5W: &[Var] = &[var("Leve", 96, 0.5), var("Médio", 96, 1.0), var("Forte", 96, 1.5), var("Extremo", 96, 2.0), var("Lento", 192, 0.8)];
const V5S: &[Var] = &[var("Suave 48f", 48, 0.5), var("Leve 36f", 36, 0.75), var("Médio 24f", 24, 1.0), var("Forte 18f", 18, 1.25), var("Extremo 12f", 12, 1.5)];
const V5L: &[Var] = &[var("Fino 24f", 24, 0.6), var("Sutil 24f", 24, 0.8), var("Médio 24f", 24, 1.0), var("Largo 24f", 24, 1.3), var("Pulsante 48f", 48, 1.0)];
const V4B: &[Var] = &[var("Sutil 48f", 48, 0.5), var("Médio 48f", 48, 1.0), var("Intenso 48f", 48, 1.5), var("Pulsante 96f", 96, 1.0)];
const V5C: &[Var] = &[var("Suave", 48, 0.3), var("Sutil", 48, 0.5), var("Médio", 48, 1.0), var("Intenso", 48, 1.4), var("Extremo", 48, 1.8)];
const V4C: &[Var] = &[var("Sutil", 48, 0.5), var("Médio", 48, 1.0), var("Intenso", 48, 1.4), var("Extremo", 48, 1.8)];
const V3G: &[Var] = &[var("Sutil", 48, 0.5), var("Médio", 48, 1.0), var("Intenso", 48, 1.6)];
const V5T: &[Var] = &[var("Suave 48f", 48, 0.5), var("Leve 36f", 36, 0.75), var("Médio 24f", 24, 1.0), var("Forte 18f", 18, 1.25), var("Extremo 12f", 12, 1.5)];

/// Every family of the vault, in category order (144 families, 650 presets).
pub const FAMILIES: &[Family] = &[
    // ---------------------------------------------------------------- Transições · Zoom & Warp (45)
    fam(TR, "Crash Zoom 400%", "zoom, crash, impacto, transicao, 400%", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.15, 400.0), (1.0, 100.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.2, 60.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Elastic Rubber Zoom", "zoom, elastico, borracha, mola", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.2, 165.0), (0.4, 92.0), (0.6, 108.0), (0.8, 98.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Reverse Pull-Back Zoom", "zoom, reverso, pull back, recuo", OUT, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 220.0), (0.6, 100.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Hyper-Tunnel Warp", "warp, tunel, hiper, velocidade", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 300.0), (1.0, 100.0)]),
        key("motion", "rotation", 0.0, &[(0.0, 0.0), (0.5, 6.0), (1.0, 0.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Fish-Eye Pop", "lente, fisheye, pop, olho de peixe", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.3, 130.0), (1.0, 100.0)]),
        key("lens_distortion", "curvature", 0.0, &[(0.0, 0.0), (0.3, -60.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Dolly Vertigo Slide", "dolly, vertigo, slide, vinheta", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 140.0), (1.0, 100.0)]),
        key("vignette", "amount", 0.0, &[(0.0, 60.0), (0.5, 0.0), (1.0, 60.0)]),
    ]),
    fam(TR, "Multi-Pulse Beat Zoom", "beat, batida, pulso, zoom", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.15, 118.0), (0.3, 100.0), (0.45, 118.0), (0.6, 100.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Radial Zoom Blur", "radial, blur, zoom, desfoque radial", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 130.0), (1.0, 100.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.5, 80.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Zoom Spin Swirl", "giro, swirl, spin, zoom", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 160.0), (1.0, 100.0)]),
        key("motion", "rotation", 0.0, &[(0.0, 0.0), (1.0, 180.0)]),
    ]),
    fam(TR, "Mirror Tile Punch", "mirror tile, sem bordas, punch, zoom", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.2, 112.0), (1.0, 100.0)]),
        key("motion", "rotation", 0.0, &[(0.0, 0.0), (0.2, 2.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Warp Stretch Snap", "warp, stretch, elastico, snap", IN, V3Z, &[
        key("motion", "scale_width", 100.0, &[(0.0, 100.0), (0.2, 140.0), (1.0, 100.0)]),
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.2, 80.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Bounce Zoom Out", "bounce, quique, zoom out, saida", OUT, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 160.0), (0.4, 90.0), (0.7, 104.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Lens Breathe Zoom", "lente, respiracao, distorcao, zoom", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 106.0), (1.0, 100.0)]),
        key("lens_distortion", "curvature", 0.0, &[(0.0, 0.0), (0.5, -25.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Tunnel Spiral Zoom", "espiral, tunel, zoom, giro", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 260.0), (1.0, 100.0)]),
        key("motion", "rotation", 0.0, &[(0.0, 0.0), (1.0, 90.0)]),
    ]),
    fam(TR, "Zoom Through Flash", "flash, zoom, luz, brilho", IN, V3Z, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.5, 300.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.1, 80.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Transições · Whip, Roll & Spin 3D (45)
    fam(TR, "Whip Pan Diagonal 45°", "whip pan, diagonal, 45, chicote", IN, V5, &[
        along(DIAG_NE, &[(0.0, 900.0), (0.4, 0.0), (1.0, 0.0)]),
        key("directional_blur", "length", 0.0, &[(0.0, 60.0), (0.4, 0.0), (1.0, 0.0)]),
        hold("directional_blur", "direction", 45.0),
    ]),
    fam(TR, "Whip Pan Diagonal 135°", "whip pan, diagonal, 135, chicote", IN, V5, &[
        along(DIAG_NW, &[(0.0, 900.0), (0.4, 0.0), (1.0, 0.0)]),
        key("directional_blur", "length", 0.0, &[(0.0, 60.0), (0.4, 0.0), (1.0, 0.0)]),
        hold("directional_blur", "direction", 135.0),
    ]),
    fam(TR, "Whip Pan Diagonal 225°", "whip pan, diagonal, 225, chicote", IN, V5, &[
        along(DIAG_SW, &[(0.0, 900.0), (0.4, 0.0), (1.0, 0.0)]),
        key("directional_blur", "length", 0.0, &[(0.0, 60.0), (0.4, 0.0), (1.0, 0.0)]),
        hold("directional_blur", "direction", 225.0),
    ]),
    fam(TR, "Whip Pan Diagonal 315°", "whip pan, diagonal, 315, chicote", IN, V5, &[
        along(DIAG_SE, &[(0.0, 900.0), (0.4, 0.0), (1.0, 0.0)]),
        key("directional_blur", "length", 0.0, &[(0.0, 60.0), (0.4, 0.0), (1.0, 0.0)]),
        hold("directional_blur", "direction", 315.0),
    ]),
    fam(TR, "Double Whip Bounce", "whip, bounce, duplo, quique", IN, V5, &[
        along(HORIZ, &[(0.0, 900.0), (0.3, -120.0), (0.6, 40.0), (1.0, 0.0)]),
    ]),
    fam(TR, "3D Cube Flip Horizontal", "cubo, 3d, flip, horizontal", IN, V5, &[
        key("rotate_3d", "rot_y", 0.0, &[(0.0, 0.0), (0.5, 90.0), (1.0, 0.0)]),
    ]),
    fam(TR, "3D Cube Flip Vertical", "cubo, 3d, flip, vertical", IN, V4, &[
        key("rotate_3d", "rot_x", 0.0, &[(0.0, 0.0), (0.5, 90.0), (1.0, 0.0)]),
    ]),
    fam(TR, "3D Page Turn", "pagina, 3d, virar, page turn", IN, V4, &[
        key("rotate_3d", "rot_y", 0.0, &[(0.0, 0.0), (0.6, 70.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Barrel Roll 720°", "barrel roll, 720, giro, roll", IN, V4, &[
        key("motion", "rotation", 0.0, &[(0.0, 0.0), (1.0, 720.0)]),
    ]),
    fam(TR, "Pendulum Swing Cut", "pendulo, swing, corte, balanco", IN, V3, &[
        key("motion", "rotation", 0.0, &[(0.0, -35.0), (0.3, 25.0), (0.6, -12.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Transições · Twitch, Glitch & Displacement (45)
    fam(TR, "Extreme RGB Tear", "rgb, tear, glitch, separacao", IN, V5, &[
        key("rgb_split", "amount", 0.0, &[(0.0, 0.0), (0.1, 40.0), (1.0, 0.0)]),
    ]),
    fam(TR, "VHS Tracking Glitch", "vhs, glitch, tracking, fita", IN, V5, &[
        key("vr_digital_glitch", "amplitude", 0.0, &[(0.0, 0.0), (0.2, 25.0), (0.6, 8.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Digital Datamosh Block", "datamosh, bloco, pixel, digital", IN, V5, &[
        key("block_dissolve", "completion", 0.0, &[(0.0, 0.0), (0.7, 100.0), (1.0, 100.0)]),
    ]),
    fam(TR, "Scanline Wipe", "scanline, wipe, linhas, varredura", IN, V5, &[
        key("linear_wipe_legacy", "completion", 0.0, &[(0.0, 0.0), (1.0, 100.0)]),
        hold("linear_wipe_legacy", "angle", 0.0),
    ]),
    fam(TR, "Earthquake Cut Shake", "terremoto, shake, corte, impacto", IN, V5, &[
        along_wave(VERT, 18.0, 40.0, 6.0),
    ]),
    fam(TR, "Prism Split Slide", "prisma, rgb, slide, separacao", IN, V5, &[
        along(HORIZ, &[(0.0, 300.0), (1.0, 0.0)]),
        key("rgb_split", "amount", 0.0, &[(0.0, 60.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Glitch Zoom Jitter", "glitch, zoom, jitter, tremor", IN, V5, &[
        wave("motion", "scale", 100.0, 20.0, 6.0, 4.0),
    ]),
    fam(TR, "Chromatic Pulse", "cromatica, rgb, pulso, aberracao", IN, V5, &[
        key("rgb_split", "amount", 0.0, &[(0.0, 30.0), (0.3, 0.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Noise Dissolve", "ruido, noise, dissolve, granulado", IN, V5, &[
        key("noise", "amount", 0.0, &[(0.0, 80.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Transições · Luz, Flash & Máscaras (45)
    fam(TR, "Anamorphic Streak Wipe", "anamorfico, streak, wipe, luz", IN, V5, &[
        key("lens_flare", "brightness", 0.0, &[(0.0, 0.0), (0.3, 180.0), (1.0, 0.0)]),
        key("linear_wipe_legacy", "completion", 0.0, &[(0.0, 0.0), (1.0, 100.0)]),
        hold("linear_wipe_legacy", "angle", 0.0),
    ]),
    fam(TR, "Sunburst Flare Transition", "sunburst, flare, luz, raios", IN, V5, &[
        key("lens_flare", "brightness", 0.0, &[(0.0, 0.0), (0.5, 220.0), (1.0, 0.0)]),
        key("volumetric_rays", "intensity", 0.0, &[(0.0, 0.0), (0.5, 80.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Strobe Beat Flash 3 Hits", "strobe, flash, beat, 3 batidas", IN, V5, &[
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.02, 90.0), (0.1, 0.0), (0.33, 90.0), (0.38, 0.0), (0.66, 90.0), (0.71, 0.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Diagonal Razor Slice", "razor, corte, diagonal, slice", IN, V5, &[
        key("linear_wipe_legacy", "completion", 0.0, &[(0.0, 0.0), (0.5, 100.0), (1.0, 100.0)]),
        hold("linear_wipe_legacy", "angle", 45.0),
    ]),
    fam(TR, "Diamond Iris Feather", "iris, diamante, mascara, feather", IN, V5, &[
        key("vignette", "amount", 0.0, &[(0.0, 100.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Star Iris Feather", "iris, estrela, mascara, feather", IN, V5, &[
        key("vignette", "midpoint", 0.0, &[(0.0, 20.0), (1.0, 80.0)]),
        key("vignette", "amount", 0.0, &[(0.0, 100.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Heart Iris Feather", "iris, coracao, mascara, feather", IN, V5, &[
        key("vignette", "feather", 0.0, &[(0.0, 100.0), (1.0, 0.0)]),
        key("vignette", "amount", 0.0, &[(0.0, 100.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Luma Burn Dissolve", "luma, burn, dissolve, queima", IN, V5, &[
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 0.0), (0.5, 60.0), (1.0, 0.0)]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 60.0), (1.0, 0.0)]),
    ]),
    fam(TR, "Light Leak Sweep", "light leak, vazamento de luz, sweep", IN, V5, &[
        key("light_leaks", "intensity", 0.0, &[(0.0, 0.0), (0.5, 100.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Shakes & Wiggle · Sub-Bass Kick (30)
    fam(SH, "Funk Kick", "funk, kick, sub-bass, batida", SC, V5K, &[along_wave(VERT, 30.0, 12.0, 20.0)]),
    fam(SH, "Phonk Kick", "phonk, kick, 808, batida", SC, V5K, &[along_wave(HORIZ, 45.0, 18.0, 25.0)]),
    fam(SH, "Trap 808 Kick", "trap, 808, kick, sub", SC, V5K, &[along_wave(VERT, 25.0, 28.0, 15.0)]),
    fam(SH, "Eletrônico Kick", "eletronica, edm, kick, batida", SC, V5K, &[along_wave(VERT, 35.0, 14.0, 22.0)]),
    fam(SH, "Drill Kick", "drill, kick, diagonal, batida", SC, V5K, &[along_wave(DIAG_SE, 40.0, 22.0, 18.0)]),
    fam(SH, "Hardstyle Kick", "hardstyle, kick, impacto, forte", SC, V5K, &[along_wave(VERT, 50.0, 30.0, 14.0)]),
    // ---------------------------------------------------------------- Shakes & Wiggle · Wiggle Expressions (40)
    fam(SH, "Câmera Flutuante", "camera, flutuante, wiggle, suave", SC, V5W, &[
        along_wave(HORIZ, 0.8, 14.0, 0.0),
        wave("motion", "rotation", 0.0, 0.6, 0.8, 0.0),
    ]),
    fam(SH, "Drone Wind", "drone, vento, wiggle, diagonal", SC, V5W, &[along_wave(DIAG_NE, 1.2, 10.0, 0.0)]),
    fam(SH, "Tensão Dramática", "tensao, drama, wiggle, zoom", SC, V5W, &[
        along_wave(VERT, 3.5, 6.0, 0.0),
        wave("motion", "scale", 100.0, 2.0, 1.5, 0.0),
    ]),
    fam(SH, "Tremor de Motor", "motor, tremor, vibracao, wiggle", SC, V5W, &[
        along_wave(HORIZ, 6.0, 3.0, 0.0),
        wave("motion", "rotation", 0.0, 6.0, 0.3, 0.0),
    ]),
    fam(SH, "Batimento Cardíaco", "batimento, coracao, pulso, wiggle", SC, V5W, &[
        wave("motion", "scale", 100.0, 1.2, 3.0, 0.0),
    ]),
    fam(SH, "Giro 3D Suave", "giro, 3d, suave, rotacao, wiggle", SC, V5W, &[
        wave("motion", "rotation", 0.0, 0.5, 6.0, 0.0),
    ]),
    fam(SH, "Câmera na Mão", "mao, handheld, wiggle, natural", SC, V5W, &[along_wave(DIAG_SE, 2.2, 5.0, 0.0)]),
    fam(SH, "Vento Forte", "vento, forte, wind, wiggle", SC, V5W, &[
        along_wave(HORIZ, 0.4, 22.0, 0.0),
        wave("motion", "rotation", 0.0, 0.4, 2.0, 0.0),
    ]),
    // ---------------------------------------------------------------- Shakes & Wiggle · Combo Hit + Flash + Zoom (40)
    fam(SH, "Hit Clássico", "hit, impacto, flash, zoom, classico", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 108.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.05, 70.0), (1.0, 0.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.1, 25.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Dourado", "hit, dourado, flash, zoom, tint", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 110.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.05, 60.0), (1.0, 0.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.1, 20.0), (1.0, 0.0)]),
        colour("tint", "black", [0.1, 0.05, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.8, 0.3, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.1, 35.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Neon", "hit, neon, glow, zoom", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 110.0), (1.0, 100.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.1, 2.2), (1.0, 1.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.1, 20.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Branco", "hit, branco, flash, impacto", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 106.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.04, 95.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Vermelho", "hit, vermelho, tint, impacto", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 110.0), (1.0, 100.0)]),
        colour("tint", "black", [0.08, 0.0, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.2, 0.15, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.1, 40.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Ciano", "hit, ciano, tint, impacto", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 110.0), (1.0, 100.0)]),
        colour("tint", "black", [0.0, 0.05, 0.08, 1.0]),
        colour("tint", "white", [0.0, 0.9, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.1, 40.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Duplo", "hit, duplo, dois impactos, zoom", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.08, 110.0), (0.2, 100.0), (0.3, 110.0), (0.45, 100.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.04, 60.0), (0.3, 60.0), (0.34, 0.0), (1.0, 0.0)]),
    ]),
    fam(SH, "Hit Final", "hit, final, zoom longo, impacto", SC, V5, &[
        key("motion", "scale", 100.0, &[(0.0, 100.0), (0.1, 120.0), (0.6, 104.0), (1.0, 100.0)]),
        key("camera_blur", "percent", 0.0, &[(0.0, 0.0), (0.1, 30.0), (1.0, 0.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.05, 50.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Shakes & Wiggle · Directional & Rotational (40)
    fam(SH, "Horizontal Puro", "horizontal, shake, puro", SC, V5, &[along_wave(HORIZ, 16.0, 18.0, 8.0)]),
    fam(SH, "Vertical Puro", "vertical, shake, puro", SC, V5, &[along_wave(VERT, 16.0, 18.0, 8.0)]),
    fam(SH, "Diagonal 45°", "diagonal, 45, shake", SC, V5, &[along_wave(DIAG_NE, 16.0, 16.0, 8.0)]),
    fam(SH, "Diagonal 135°", "diagonal, 135, shake", SC, V5, &[along_wave(DIAG_NW, 16.0, 16.0, 8.0)]),
    fam(SH, "Angular Horário", "angular, rotacao, horario, shake", SC, V5, &[wave("motion", "rotation", 0.0, 12.0, 3.0, 5.0)]),
    fam(SH, "Angular Anti-horário", "angular, rotacao, anti-horario, shake", SC, V5, &[wave("motion", "rotation", 0.0, 12.0, -3.0, 5.0)]),
    fam(SH, "Horizontal Elástico", "elastico, horizontal, mola, shake", SC, V5, &[along_wave(HORIZ, 6.0, 20.0, 4.0)]),
    fam(SH, "Vertical Elástico", "elastico, vertical, mola, shake", SC, V5, &[along_wave(VERT, 6.0, 20.0, 4.0)]),
    // ---------------------------------------------------------------- Velocity · Futebol, Carros & Gaming (50)
    fam(VE, "Ramp 350-25-180", "speed ramp, futebol, carro, curva", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 350.0), (0.4, 25.0), (1.0, 180.0)]),
    ]),
    fam(VE, "Double Beat Sync", "beat, sync, velocidade, batida", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.25, 250.0), (0.5, 100.0), (0.75, 250.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Slow-Mo Heroico 20%", "slow motion, heroico, 20%, gol", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.3, 20.0), (0.8, 20.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Bullet Time Ramp", "bullet time, rampa, gaming, lento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.4, 10.0), (0.6, 10.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Reverse Snap Back", "snap back, retorno, gaming, rapido", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 300.0), (0.3, 50.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Replay de Gol", "gol, replay, futebol, rampa", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.5, 40.0), (0.75, 100.0), (1.0, 160.0)]),
    ]),
    fam(VE, "Drift Speed Pulse", "drift, carro, pulso, velocidade", SC, V5S, &[
        key("time_remap", "speed", 120.0, &[(0.0, 120.0), (0.5, 300.0), (1.0, 120.0)]),
    ]),
    fam(VE, "Turbo Boost Ramp", "turbo, carro, rampa, boost", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.2, 400.0), (0.6, 200.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Headshot Slow", "gaming, headshot, slow, lento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.1, 15.0), (0.5, 15.0), (0.9, 100.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Sprint Burst", "sprint, futebol, arranque, velocidade", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 60.0), (0.3, 260.0), (1.0, 100.0)]),
    ]),
    // ---------------------------------------------------------------- Velocity · Freeze Frame & Echo (50)
    fam(VE, "Freeze Zoom In Lento", "freeze, zoom, congelamento, lento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.1, 1.0), (0.9, 1.0), (1.0, 100.0)]),
        key("motion", "scale", 100.0, &[(0.0, 100.0), (1.0, 120.0)]),
    ]),
    fam(VE, "Freeze Flash Branco", "freeze, flash, branco, congelamento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.1, 1.0), (0.9, 1.0), (1.0, 100.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 0.0), (0.1, 90.0), (1.0, 0.0)]),
    ]),
    fam(VE, "Echo Trail", "echo, rastro, trail, eco", SC, V5S, &[
        key("echo_glow", "intensity", 0.0, &[(0.0, 0.0), (0.5, 60.0), (1.0, 0.0)]),
    ]),
    fam(VE, "Stutter 12fps Cinema", "stutter, 12fps, cinema, quadros", SC, V5S, &[
        hold("posterize_time", "rate", 12.0),
    ]),
    fam(VE, "Freeze Dramático", "freeze, dramatico, congelamento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.2, 1.0), (0.8, 1.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Echo Dourado", "echo, dourado, glow, eco", SC, V5S, &[
        key("echo_glow", "intensity", 0.0, &[(0.0, 0.0), (0.5, 60.0), (1.0, 0.0)]),
        colour("tint", "black", [0.1, 0.06, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.85, 0.4, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 40.0), (1.0, 0.0)]),
    ]),
    fam(VE, "Stutter 8fps", "stutter, 8fps, retro, quadros", SC, V5S, &[
        hold("posterize_time", "rate", 8.0),
    ]),
    fam(VE, "Freeze Pulse", "freeze, pulso, congelamento, ritmo", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.3, 1.0), (0.6, 100.0), (0.8, 1.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Echo Ghost", "echo, fantasma, opacidade, eco", SC, V5S, &[
        key("echo_glow", "intensity", 0.0, &[(0.0, 0.0), (0.5, 50.0), (1.0, 0.0)]),
        key("opacity", "opacity", 100.0, &[(0.0, 40.0), (1.0, 100.0)]),
    ]),
    fam(VE, "Freeze Blur Out", "freeze, blur, saida, congelamento", SC, V5S, &[
        key("time_remap", "speed", 100.0, &[(0.0, 100.0), (0.1, 1.0), (0.9, 1.0), (1.0, 100.0)]),
        key("gaussian_blur", "blurriness", 0.0, &[(0.0, 30.0), (1.0, 0.0)]),
    ]),
    // ---------------------------------------------------------------- Glow & Luz · Deep Glow Spectrum (36)
    fam(GL, "Deep Glow Ciano", "glow, ciano, brilho, profundo", SC, V3G, &[
        colour("tint", "black", [0.0, 0.05, 0.08, 1.0]),
        colour("tint", "white", [0.0, 0.9, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Azul Royal", "glow, azul royal, brilho, profundo", SC, V3G, &[
        colour("tint", "black", [0.0, 0.02, 0.12, 1.0]),
        colour("tint", "white", [0.25, 0.41, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Magenta", "glow, magenta, brilho, profundo", SC, V3G, &[
        colour("tint", "black", [0.08, 0.0, 0.06, 1.0]),
        colour("tint", "white", [1.0, 0.2, 0.8, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Roxo Neon", "glow, roxo, neon, brilho", SC, V3G, &[
        colour("tint", "black", [0.05, 0.0, 0.1, 1.0]),
        colour("tint", "white", [0.7, 0.3, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Verde Esmeralda", "glow, verde, esmeralda, brilho", SC, V3G, &[
        colour("tint", "black", [0.0, 0.08, 0.04, 1.0]),
        colour("tint", "white", [0.2, 1.0, 0.6, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Dourado", "glow, dourado, brilho, ouro", SC, V3G, &[
        colour("tint", "black", [0.1, 0.05, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.8, 0.3, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Laranja Fogo", "glow, laranja, fogo, brilho", SC, V3G, &[
        colour("tint", "black", [0.12, 0.02, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.45, 0.1, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Branco Puro", "glow, branco, puro, brilho", SC, V3G, &[
        colour("tint", "black", [0.02, 0.02, 0.02, 1.0]),
        colour("tint", "white", [1.0, 1.0, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Vermelho Rubi", "glow, vermelho, rubi, brilho", SC, V3G, &[
        colour("tint", "black", [0.08, 0.0, 0.02, 1.0]),
        colour("tint", "white", [1.0, 0.1, 0.25, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Rosa Pink", "glow, rosa, pink, brilho", SC, V3G, &[
        colour("tint", "black", [0.08, 0.02, 0.05, 1.0]),
        colour("tint", "white", [1.0, 0.5, 0.75, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Azul Gelo", "glow, azul gelo, frio, brilho", SC, V3G, &[
        colour("tint", "black", [0.02, 0.05, 0.1, 1.0]),
        colour("tint", "white", [0.7, 0.9, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    fam(GL, "Deep Glow Amarelo Solar", "glow, amarelo, solar, brilho", SC, V3G, &[
        colour("tint", "black", [0.1, 0.08, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.95, 0.2, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 0.0), (0.5, 45.0), (1.0, 0.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.5, 90.0), (1.0, 40.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.8), (1.0, 1.0)]),
    ]),
    // ---------------------------------------------------------------- Glow & Luz · Saber Edge & Rim Light (30)
    fam(GL, "Saber Jogador Ciano", "saber, rim light, jogador, ciano, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [0.0, 0.9, 1.0, 1.0]),
    ]),
    fam(GL, "Saber Carro Laranja", "saber, rim light, carro, laranja, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [1.0, 0.45, 0.1, 1.0]),
    ]),
    fam(GL, "Saber Personagem Roxo", "saber, rim light, personagem, roxo, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [0.7, 0.3, 1.0, 1.0]),
    ]),
    fam(GL, "Saber Bola Amarela", "saber, rim light, bola, amarelo, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [1.0, 0.95, 0.2, 1.0]),
    ]),
    fam(GL, "Saber Silhueta Branca", "saber, rim light, silhueta, branco, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [1.0, 1.0, 1.0, 1.0]),
    ]),
    fam(GL, "Saber Logo Verde", "saber, rim light, logo, verde, contorno", SC, V5L, &[
        key("edge_glow", "intensity", 0.0, &[(0.0, 0.0), (0.25, 80.0), (1.0, 60.0)]),
        hold("edge_glow", "width", 3.0),
        hold("edge_glow", "radius", 4.0),
        colour("edge_glow", "color", [0.2, 1.0, 0.6, 1.0]),
    ]),
    // ---------------------------------------------------------------- Glow & Luz · Volumetric Rays & Bokeh (24)
    fam(GL, "God Rays Diagonal", "god rays, raios, diagonal, volumetrico", SC, V4B, &[
        key("volumetric_rays", "intensity", 0.0, &[(0.0, 0.0), (0.4, 70.0), (1.0, 30.0)]),
        hold("volumetric_rays", "threshold", 60.0),
    ]),
    fam(GL, "God Rays Vertical", "god rays, raios, vertical, volumetrico", SC, V4B, &[
        key("volumetric_rays", "intensity", 0.0, &[(0.0, 0.0), (0.4, 60.0), (1.0, 20.0)]),
        hold("volumetric_rays", "threshold", 55.0),
    ]),
    fam(GL, "Anamorphic Flare Horizontal", "anamorfico, flare, horizontal, lente", SC, V4B, &[
        key("lens_flare", "brightness", 0.0, &[(0.0, 0.0), (0.5, 160.0), (1.0, 0.0)]),
    ]),
    fam(GL, "Anamorphic Flare Diagonal", "anamorfico, flare, diagonal, lente", SC, V4B, &[
        key("lens_flare", "brightness", 0.0, &[(0.0, 0.0), (0.5, 140.0), (1.0, 0.0)]),
    ]),
    fam(GL, "Dreamy Soft Focus", "soft focus, sonho, desfoque, glow", SC, V4B, &[
        key("gaussian_blur", "blurriness", 0.0, &[(0.0, 0.0), (0.5, 12.0), (1.0, 0.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.5, 1.4), (1.0, 1.0)]),
    ]),
    fam(GL, "Sparkle Highlights", "sparkle, brilho, realces, bokeh", SC, V4B, &[
        key("bokeh_blur", "amount", 0.0, &[(0.0, 0.0), (0.5, 25.0), (1.0, 0.0)]),
        hold("vr_glow", "threshold", 80.0),
    ]),
    // ---------------------------------------------------------------- Cor & LUTs · Sports & Action HDR (25)
    fam(CO, "Gramado Vívido", "gramado, futebol, verde, hdr, vivido", SC, V5C, &[
        key("proc_amp", "saturation", 100.0, &[(0.0, 118.0)]),
        colour("tint", "black", [0.0, 0.06, 0.0, 1.0]),
        colour("tint", "white", [0.85, 1.0, 0.7, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 25.0)]),
        key("unsharp_mask", "amount", 0.0, &[(0.0, 40.0)]),
    ]),
    fam(CO, "Pista Asfalto HDR", "pista, asfalto, corrida, hdr, contraste", SC, V5C, &[
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 14.0)]),
        key("unsharp_mask", "amount", 0.0, &[(0.0, 55.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 96.0)]),
    ]),
    fam(CO, "Arena Noturna", "arena, noite, estadio, hdr, saturacao", SC, V5C, &[
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 8.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 12.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 115.0)]),
    ]),
    fam(CO, "Quadra Indoor", "quadra, indoor, basquete, hdr, nitidez", SC, V5C, &[
        key("unsharp_mask", "amount", 0.0, &[(0.0, 70.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 16.0)]),
        colour("tint", "black", [0.02, 0.03, 0.05, 1.0]),
        colour("tint", "white", [1.0, 0.98, 0.9, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 20.0)]),
    ]),
    fam(CO, "Neve Esportiva", "neve, esporte, frio, hdr, inverno", SC, V5C, &[
        colour("tint", "black", [0.04, 0.07, 0.1, 1.0]),
        colour("tint", "white", [0.85, 0.95, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 30.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 10.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 88.0)]),
    ]),
    // ---------------------------------------------------------------- Cor & LUTs · Cinema & Film Emulation (25)
    fam(CO, "Kodak Vision3 500T", "kodak, vision3, 500t, filme, cinema", SC, V5C, &[
        colour("tint", "black", [0.04, 0.05, 0.08, 1.0]),
        colour("tint", "white", [1.0, 0.92, 0.78, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 40.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 8.0)]),
    ]),
    fam(CO, "Fujifilm Superia 400", "fuji, superia, 400, filme, cinema", SC, V4C, &[
        colour("tint", "black", [0.03, 0.06, 0.04, 1.0]),
        colour("tint", "white", [0.95, 1.0, 0.85, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 30.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 108.0)]),
    ]),
    fam(CO, "CineStill 800T Halation", "cinestill, 800t, halation, halo, filme", SC, V4C, &[
        colour("tint", "black", [0.0, 0.04, 0.08, 1.0]),
        colour("tint", "white", [1.0, 0.85, 0.7, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 35.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 30.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.1)]),
        key("vr_glow", "threshold", 70.0, &[(0.0, 75.0)]),
    ]),
    fam(CO, "Teal & Orange Blockbuster", "teal, orange, blockbuster, cinema, cor", SC, V4C, &[
        colour("tint", "black", [0.02, 0.1, 0.14, 1.0]),
        colour("tint", "white", [1.0, 0.86, 0.68, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 45.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 12.0)]),
    ]),
    fam(CO, "Noir Alto Contraste", "noir, preto e branco, alto contraste, cinema", SC, V4C, &[
        key("proc_amp", "saturation", 100.0, &[(0.0, 0.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 28.0)]),
    ]),
    fam(CO, "Moody Dessaturado", "moody, dessaturado, sombrio, cinema", SC, V4C, &[
        key("proc_amp", "saturation", 100.0, &[(0.0, 70.0)]),
        colour("tint", "black", [0.05, 0.07, 0.1, 1.0]),
        colour("tint", "white", [0.85, 0.9, 0.95, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 25.0)]),
    ]),
    // ---------------------------------------------------------------- Cor & LUTs · Anime, Cyberpunk & Retrô (20)
    fam(CO, "Vibrance Pop", "vibrance, pop, anime, saturacao", SC, V4C, &[
        key("proc_amp", "saturation", 100.0, &[(0.0, 140.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, 10.0)]),
    ]),
    fam(CO, "Tokyo Night Neon", "tokyo, neon, cyberpunk, noite, anime", SC, V4C, &[
        colour("tint", "black", [0.02, 0.0, 0.08, 1.0]),
        colour("tint", "white", [0.2, 1.0, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 40.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 60.0)]),
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.6)]),
    ]),
    fam(CO, "Golden Hour Warm", "golden hour, quente, por do sol, dourado", SC, V4C, &[
        colour("tint", "black", [0.1, 0.04, 0.0, 1.0]),
        colour("tint", "white", [1.0, 0.8, 0.5, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 35.0)]),
        key("brightness_contrast", "brightness", 0.0, &[(0.0, 6.0)]),
    ]),
    fam(CO, "Vintage 70s Fade", "vintage, 70s, retro, fade, desbotado", SC, V4C, &[
        colour("tint", "black", [0.12, 0.08, 0.05, 1.0]),
        colour("tint", "white", [0.95, 0.88, 0.7, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 35.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 80.0)]),
        key("brightness_contrast", "contrast", 0.0, &[(0.0, -8.0)]),
    ]),
    fam(CO, "Cold Arctic", "arctic, frio, azul, cor fria", SC, V4C, &[
        colour("tint", "black", [0.0, 0.05, 0.1, 1.0]),
        colour("tint", "white", [0.7, 0.9, 1.0, 1.0]),
        key("tint", "amount", 0.0, &[(0.0, 40.0)]),
        key("proc_amp", "saturation", 100.0, &[(0.0, 92.0)]),
    ]),
    // ---------------------------------------------------------------- Texto & Animação · Text Animators AE (35)
    fam(TX, "Karaokê Glow Word-by-Word", "karaoke, glow, palavra por palavra, legenda", SC, V5T, &[
        key("vr_glow", "brightness", 1.0, &[(0.0, 1.0), (0.3, 1.6), (1.0, 1.0)]),
        key("vr_glow", "radius", 40.0, &[(0.0, 40.0), (0.3, 70.0), (1.0, 40.0)]),
    ]),
    fam(TX, "Bounce 3D Pop", "bounce, 3d, pop, texto, quique", SC, V5T, &[
        key("motion", "scale", 100.0, &[(0.0, 60.0), (0.4, 115.0), (0.6, 95.0), (0.8, 103.0), (1.0, 100.0)]),
        key("rotate_3d", "rot_x", 0.0, &[(0.0, 60.0), (0.4, 0.0), (1.0, 0.0)]),
    ]),
    fam(TX, "Glitch Decode", "glitch, decode, hacker, texto", SC, V5T, &[
        key("vr_digital_glitch", "amplitude", 0.0, &[(0.0, 60.0), (0.6, 10.0), (1.0, 0.0)]),
    ]),
    fam(TX, "Blur Slide In", "blur, slide in, entrada, texto", IN, V5T, &[
        key("gaussian_blur", "blurriness", 0.0, &[(0.0, 40.0), (0.6, 0.0), (1.0, 0.0)]),
        along(HORIZ, &[(0.0, -400.0), (0.6, 0.0), (1.0, 0.0)]),
    ]),
    fam(TX, "Blur Slide Out", "blur, slide out, saida, texto", OUT, V5T, &[
        key("gaussian_blur", "blurriness", 0.0, &[(0.0, 0.0), (0.4, 0.0), (1.0, 40.0)]),
        along(HORIZ, &[(0.0, 0.0), (0.4, 0.0), (1.0, 400.0)]),
    ]),
    fam(TX, "Kinetic Typography Pulse", "kinetic, tipografia, pulso, texto", SC, V5T, &[
        wave("motion", "scale", 100.0, 2.5, 4.0, 0.0),
    ]),
    fam(TX, "Placar Esportivo Animado", "placar, esporte, scoreboard, texto", SC, V5T, &[
        key("motion", "scale", 100.0, &[(0.0, 0.0), (0.3, 110.0), (0.5, 100.0), (1.0, 100.0)]),
        key("opacity", "opacity", 100.0, &[(0.0, 0.0), (0.2, 100.0), (1.0, 100.0)]),
    ]),
    // ---------------------------------------------------------------- Texto & Animação · Motion Overlays (25)
    fam(TX, "Film Grain 35mm Finíssimo", "film grain, 35mm, grao, overlay", SC, V5T, &[
        key("noise", "amount", 4.0, &[(0.0, 4.0), (1.0, 6.0)]),
    ]),
    fam(TX, "VHS Tracking Noise", "vhs, tracking, ruido, overlay", SC, V5T, &[
        key("vr_digital_glitch", "amplitude", 0.0, &[(0.0, 8.0), (0.5, 20.0), (1.0, 8.0)]),
        key("noise", "amount", 0.0, &[(0.0, 12.0)]),
    ]),
    fam(TX, "CRT Curvature", "crt, curvatura, retro, overlay", SC, V5T, &[
        key("lens_distortion", "curvature", 0.0, &[(0.0, -20.0)]),
        key("vignette", "amount", 0.0, &[(0.0, 30.0)]),
    ]),
    fam(TX, "Vignette Dinâmica Pulsante", "vignette, pulsante, dinamica, overlay", SC, V5T, &[
        key("vignette", "amount", 0.0, &[(0.0, 30.0), (0.5, 60.0), (1.0, 30.0)]),
    ]),
    fam(TX, "Barras Anamórficas 2.39:1 Animadas", "letterbox, 2.39:1, anamorfico, barras, overlay", SC, V5T, &[
        key("crop", "top", 0.0, &[(0.0, 0.0), (0.1, 12.5), (0.9, 12.5), (1.0, 0.0)]),
        key("crop", "bottom", 0.0, &[(0.0, 0.0), (0.1, 12.5), (0.9, 12.5), (1.0, 0.0)]),
    ]),
];

/// Every preset of the vault (650), built from the families and their variants, in table order.
pub fn presets() -> Vec<Preset> {
    let mut all: Vec<Preset> = FAMILIES.iter().flat_map(|f| f.vars.iter().map(move |v| build(f, v))).collect();
    all.extend(crate::audio_chains::presets());
    all
}

/// How many presets a category holds.
pub fn count(category: Category) -> usize {
    if category == Category::Audio {
        return crate::audio_chains::count();
    }
    FAMILIES.iter().filter(|f| f.category == category).map(|f| f.vars.len()).sum()
}

/// How many presets the vault holds in total.
pub fn total() -> usize {
    Category::ALL.iter().map(|c| count(*c)).sum()
}

/// Builds one preset: `family` at `var`'s duration and intensity.
pub fn build(family: &Family, var: &Var) -> Preset {
    let seconds = f32::from(var.frames) / FPS;
    Preset {
        category: family.category,
        name: format!("Veloce ▸ {} ▸ {} · {}", family.category.label(), family.name, var.label),
        description: format!("{} · tags: {}", family.name, family.tags),
        anchor: family.anchor,
        seconds,
        lanes: family.tracks.iter().map(|t| lane(t, seconds, var.amp)).collect(),
    }
}

fn lane(track: &Track, seconds: f32, amp: f32) -> Lane {
    let value = if let Some(c) = track.color {
        Value::Colour(c)
    } else {
        let points: Vec<(f32, f32)> = match track.shape {
            Shape::Keys(keys) if !keys.is_empty() => keys.iter().map(|&(f, v)| (f * seconds, track.base + (v - track.base) * amp)).collect(),
            Shape::Wave(w) => wave_points(track.base, w, seconds, amp),
            _ => vec![(0.0, track.base)],
        };
        if track.effect == "motion" && track.param == "position" {
            Value::Along { dir: track.dir, points }
        } else {
            Value::Scalar(points)
        }
    };
    Lane { effect: track.effect, param: track.param, value }
}

/// Samples of a damped sine: eight per cycle, at least two, at most 512.
fn wave_points(base: f32, w: Wave, seconds: f32, amp: f32) -> Vec<(f32, f32)> {
    let n = ((seconds * w.hz * 8.0).ceil() as usize).saturating_add(1).clamp(2, 512);
    (0..n)
        .map(|i| {
            let t = seconds * i as f32 / (n - 1) as f32;
            let envelope = (-w.decay * t).exp();
            (t, base + w.amp * amp * envelope * (std::f32::consts::TAU * w.hz * t).sin())
        })
        .collect()
}

/// Checks a built preset: a name, a positive finite duration, at least one lane, and every point
/// finite, inside the duration, and in ascending time order.
pub fn check(p: &Preset) -> Result<(), String> {
    if p.name.trim().is_empty() {
        return Err("empty name".into());
    }
    if !(p.seconds.is_finite() && p.seconds > 0.0) {
        return Err(format!("{}: duration", p.name));
    }
    if p.lanes.is_empty() {
        return Err(format!("{}: no lanes", p.name));
    }
    for lane in &p.lanes {
        let points: &[(f32, f32)] = match &lane.value {
            Value::Colour(c) => {
                if c.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)) {
                    continue;
                }
                return Err(format!("{}: {} colour out of range", p.name, lane.param));
            }
            Value::Scalar(v) => v,
            Value::Along { dir, points } => {
                if !(dir.0.is_finite() && dir.1.is_finite()) {
                    return Err(format!("{}: direction", p.name));
                }
                points
            }
        };
        if points.is_empty() {
            return Err(format!("{}: {} has no points", p.name, lane.param));
        }
        let mut last = f32::NEG_INFINITY;
        for &(t, v) in points {
            if !(t.is_finite() && v.is_finite()) || t < 0.0 || t > p.seconds + 1e-4 || t < last {
                return Err(format!("{}: {} point ({t}, {v})", p.name, lane.param));
            }
            last = t;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn category_counts_match_the_brief() {
        for c in Category::ALL {
            assert_eq!(count(c), c.target(), "{}", c.label());
        }
        assert_eq!(total(), 770);
    }

    #[test]
    fn names_are_unique_and_every_preset_checks() {
        let all = presets();
        assert_eq!(all.len(), 770);
        let names: HashSet<&str> = all.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names.len(), all.len(), "duplicate preset names");
        for p in &all {
            check(p).unwrap_or_else(|e| panic!("{e}"));
            assert!(p.lanes.iter().all(|l| match &l.value {
                Value::Scalar(v) | Value::Along { points: v, .. } => v.len() <= 512,
                Value::Colour(_) => true,
            }));
        }
    }

    #[test]
    fn search_tags_reach_the_description() {
        let all = presets();
        let crash = all.iter().find(|p| p.name.contains("Crash Zoom 400%")).expect("crash zoom");
        assert!(crash.description.contains("tags:") && crash.description.contains("impacto"));
    }

    #[test]
    fn wave_samples_are_finite_and_bounded() {
        let w = wave_points(100.0, Wave { hz: 50.0, amp: 30.0, decay: 14.0 }, 8.0, 2.0);
        assert!(w.len() >= 2 && w.len() <= 512);
        assert!(w.iter().all(|(t, v)| t.is_finite() && v.is_finite()));
    }
}
