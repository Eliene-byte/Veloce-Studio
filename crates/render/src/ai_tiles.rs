//! Tile planner for the 4K AI pipeline.
//!
//! A frame is split into 256×256 core tiles. Each tile is processed together with a 16-pixel
//! margin on every side, so the seams can be blended from neighbouring pixels. Only one tile is
//! resident at a time, which bounds the working memory regardless of frame size.
//!
//! This module plans the tiles and computes their memory bound. It does not perform any
//! super-resolution itself.

/// Core tile edge in pixels.
pub const TILE_SIZE: u32 = 256;
/// Margin added around each core tile in pixels.
pub const TILE_OVERLAP: u32 = 16;
/// Bytes per pixel for RGBA f32, the working format of the tile pipeline.
const BYTES_PER_PIXEL: u64 = 16;

/// Output resolutions of the AI pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiTarget {
    Qhd2k,
    Uhd4k,
    Uhd8k,
}

impl AiTarget {
    /// Output frame size in pixels.
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            AiTarget::Qhd2k => (2560, 1440),
            AiTarget::Uhd4k => (3840, 2160),
            AiTarget::Uhd8k => (7680, 4320),
        }
    }
}

/// An axis-aligned pixel rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// One unit of work: `core` tiles the frame exactly once, `padded` is the input region read
/// (core plus margin, clamped to the frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub core: Rect,
    pub padded: Rect,
}

/// Tile geometry: `core` is the tile edge and `margin` the context added on each side, both in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileConfig {
    pub core: u32,
    pub margin: u32,
}

impl TileConfig {
    /// 256 × 256 core with a 16 px margin: the mid and high profiles.
    pub const STANDARD: TileConfig = TileConfig { core: TILE_SIZE, margin: TILE_OVERLAP };
    /// 128 × 128 core with an 8 px margin: the 2 GB survival profile.
    pub const SURVIVAL: TileConfig = TileConfig { core: 128, margin: 8 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    core_start: u32,
    core_len: u32,
    pad_start: u32,
    pad_len: u32,
}

fn spans(dim: u32, cfg: TileConfig) -> Vec<Span> {
    (0..dim.div_ceil(cfg.core))
        .map(|i| {
            let core_start = i * cfg.core;
            let core_len = cfg.core.min(dim - core_start);
            let core_end = core_start + core_len;
            let pad_start = core_start.saturating_sub(cfg.margin);
            let pad_end = core_end.saturating_add(cfg.margin).min(dim);
            Span { core_start, core_len, pad_start, pad_len: pad_end - pad_start }
        })
        .collect()
}

/// Splits a `width`×`height` frame into 256 × 256 tiles with a 16 px margin. Returns an empty list for a
/// zero-sized frame.
pub fn plan_tiles(width: u32, height: u32) -> Vec<Tile> {
    plan_tiles_with(width, height, TileConfig::STANDARD)
}

/// [`plan_tiles`] with the geometry `cfg`. Returns an empty list for a zero-sized frame or a zero core.
pub fn plan_tiles_with(width: u32, height: u32, cfg: TileConfig) -> Vec<Tile> {
    if width == 0 || height == 0 || cfg.core == 0 {
        return Vec::new();
    }
    let xs = spans(width, cfg);
    let ys = spans(height, cfg);
    let mut tiles = Vec::with_capacity(xs.len() * ys.len());
    for sy in &ys {
        for sx in &xs {
            tiles.push(Tile {
                core: Rect { x: sx.core_start, y: sy.core_start, w: sx.core_len, h: sy.core_len },
                padded: Rect { x: sx.pad_start, y: sy.pad_start, w: sx.pad_len, h: sy.pad_len },
            });
        }
    }
    tiles
}

/// Working memory for one tile at `scale` (output side ÷ input side): the padded RGBA f32 input
/// plus its upscaled output. Returns `None` for a non-finite or non-positive scale.
pub fn working_bytes(scale: f64) -> Option<u64> {
    working_bytes_with(TileConfig::STANDARD, scale)
}

/// [`working_bytes`] for the geometry `cfg`: the padded input side is `core + 2 × margin`.
pub fn working_bytes_with(cfg: TileConfig, scale: f64) -> Option<u64> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let side_in = u64::from(cfg.core) + 2 * u64::from(cfg.margin);
    let side_out = (side_in as f64 * scale).ceil() as u64;
    Some((side_in * side_in + side_out * side_out) * BYTES_PER_PIXEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn zero_sized_frame_has_no_tiles() {
        assert!(plan_tiles(0, 1080).is_empty());
        assert!(plan_tiles(1920, 0).is_empty());
    }

    #[test]
    fn uhd_frame_tile_count_and_bounds() {
        let (w, h) = AiTarget::Uhd4k.dimensions();
        let tiles = plan_tiles(w, h);
        assert_eq!(tiles.len(), 15 * 9);
        let max_side = TILE_SIZE + 2 * TILE_OVERLAP;
        for t in &tiles {
            assert!(t.padded.x + t.padded.w <= w && t.padded.y + t.padded.h <= h);
            assert!(t.padded.w <= max_side && t.padded.h <= max_side);
            assert!(t.padded.x <= t.core.x && t.padded.y <= t.core.y);
            assert!(t.core.x + t.core.w <= t.padded.x + t.padded.w);
            assert!(t.core.y + t.core.h <= t.padded.y + t.padded.h);
        }
    }

    #[test]
    fn core_rects_cover_every_pixel_exactly_once() {
        let (w, h) = (300u32, 200u32);
        let mut hits = vec![0u8; (w * h) as usize];
        for t in plan_tiles(w, h) {
            for y in t.core.y..t.core.y + t.core.h {
                for x in t.core.x..t.core.x + t.core.w {
                    hits[(y * w + x) as usize] += 1;
                }
            }
        }
        assert!(hits.iter().all(|&n| n == 1));
    }

    #[test]
    fn working_set_stays_under_64_mib_up_to_factor_four() {
        let bytes = working_bytes(4.0).unwrap_or(u64::MAX);
        assert_eq!(bytes, (288 * 288 + 1152 * 1152) * 16);
        assert!(bytes < 64 * MIB);
    }

    #[test]
    fn survival_tile_working_set_is_under_6_mb_up_to_factor_four() {
        let bytes = working_bytes_with(TileConfig::SURVIVAL, 4.0).unwrap_or(u64::MAX);
        assert_eq!(bytes, (144 * 144 + 576 * 576) * 16);
        assert!(bytes < 6_000_000, "{bytes} bytes");
    }

    #[test]
    fn survival_plan_uses_128_cores_with_an_8_px_margin() {
        let tiles = plan_tiles_with(300, 128, TileConfig::SURVIVAL);
        assert_eq!(tiles.len(), 3);
        assert_eq!(tiles[0].core, Rect { x: 0, y: 0, w: 128, h: 128 });
        assert_eq!(tiles[0].padded, Rect { x: 0, y: 0, w: 136, h: 128 });
        assert_eq!(tiles[1].padded, Rect { x: 120, y: 0, w: 144, h: 128 });
        assert_eq!(tiles[2].core, Rect { x: 256, y: 0, w: 44, h: 128 });
    }

    #[test]
    fn zero_core_plans_no_tiles() {
        assert!(plan_tiles_with(64, 64, TileConfig { core: 0, margin: 8 }).is_empty());
    }

    #[test]
    fn invalid_scale_is_rejected() {
        assert_eq!(working_bytes(f64::NAN), None);
        assert_eq!(working_bytes(f64::INFINITY), None);
        assert_eq!(working_bytes(0.0), None);
        assert_eq!(working_bytes(-2.0), None);
    }
}
