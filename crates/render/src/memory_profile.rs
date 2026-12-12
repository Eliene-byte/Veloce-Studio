//! RAM profiles of the render path. The machine's total physical RAM picks one profile, and the profile sets:
//! the frame cache cap, the 4K AI tile geometry, the preview scale the Program monitor starts from, and the
//! number of reusable buffers.
//!
//! The profile follows the total RAM, not the free RAM. The OS and the other programs keep their share (about
//! 1.2 GB on a basic notebook), so the caps below are already the budget for Veloce Studio.

use crate::adaptive_scale::PreviewScale;
use crate::ai_tiles::TileConfig;

/// One gibibyte in bytes.
pub const GIB: u64 = 1024 * 1024 * 1024;
/// Largest total RAM that gets the survival profile: 2.5 GiB.
const SURVIVAL_MAX: u64 = GIB * 5 / 2;
/// Largest total RAM that gets the mid profile: 4.5 GiB. Anything above it gets the high profile.
const MID_MAX: u64 = GIB * 9 / 2;

/// The three RAM profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryProfile {
    /// Up to 2.5 GB of RAM: survival mode.
    Survival2G,
    /// From 2.5 GB up to 4.5 GB of RAM.
    Mid4G,
    /// Above 4.5 GB of RAM (8 GB and up).
    High8G,
}

impl MemoryProfile {
    /// The profile for a machine with `total_bytes` of RAM. `None` when the RAM is unknown (`0`).
    pub fn from_total_bytes(total_bytes: u64) -> Option<Self> {
        match total_bytes {
            0 => None,
            b if b <= SURVIVAL_MAX => Some(Self::Survival2G),
            b if b <= MID_MAX => Some(Self::Mid4G),
            _ => Some(Self::High8G),
        }
    }

    /// Ceiling of the frame and thumbnail cache, in MB.
    pub const fn cache_cap_mb(self) -> u32 {
        match self {
            Self::Survival2G => 96,
            Self::Mid4G => 256,
            Self::High8G => 900,
        }
    }

    /// Tile geometry of the 4K AI pipeline.
    pub const fn tile_config(self) -> TileConfig {
        match self {
            Self::Survival2G => TileConfig::SURVIVAL,
            Self::Mid4G | Self::High8G => TileConfig::STANDARD,
        }
    }

    /// The preview scale the Program monitor starts from and returns to on pause. Export always
    /// restores native resolution.
    pub const fn preview_base(self) -> PreviewScale {
        match self {
            Self::Survival2G => PreviewScale::Quarter,
            Self::Mid4G | Self::High8G => PreviewScale::Full,
        }
    }

    /// Reusable buffers kept idle in a [`crate::buffer_pool::BufferPool`].
    pub const fn pool_buffers(self) -> usize {
        match self {
            Self::Survival2G => 2,
            Self::Mid4G | Self::High8G => 4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_boundaries_follow_the_ram_tiers() {
        assert_eq!(MemoryProfile::from_total_bytes(0), None);
        assert_eq!(MemoryProfile::from_total_bytes(GIB * 2), Some(MemoryProfile::Survival2G));
        assert_eq!(MemoryProfile::from_total_bytes(SURVIVAL_MAX), Some(MemoryProfile::Survival2G));
        assert_eq!(MemoryProfile::from_total_bytes(SURVIVAL_MAX + 1), Some(MemoryProfile::Mid4G));
        assert_eq!(MemoryProfile::from_total_bytes(GIB * 4), Some(MemoryProfile::Mid4G));
        assert_eq!(MemoryProfile::from_total_bytes(MID_MAX), Some(MemoryProfile::Mid4G));
        assert_eq!(MemoryProfile::from_total_bytes(MID_MAX + 1), Some(MemoryProfile::High8G));
        assert_eq!(MemoryProfile::from_total_bytes(GIB * 8), Some(MemoryProfile::High8G));
    }

    #[test]
    fn survival_profile_has_the_96_mb_cache_and_128_tiles() {
        let p = MemoryProfile::Survival2G;
        assert_eq!(p.cache_cap_mb(), 96);
        assert_eq!(p.tile_config(), TileConfig { core: 128, margin: 8 });
        assert_eq!(p.preview_base(), PreviewScale::Quarter);
        assert_eq!(p.pool_buffers(), 2);
    }

    #[test]
    fn mid_and_high_profiles_keep_256_tiles_and_full_preview() {
        for (p, cap) in [(MemoryProfile::Mid4G, 256), (MemoryProfile::High8G, 900)] {
            assert_eq!(p.cache_cap_mb(), cap);
            assert_eq!(p.tile_config(), TileConfig { core: 256, margin: 16 });
            assert_eq!(p.preview_base(), PreviewScale::Full);
        }
    }
}
