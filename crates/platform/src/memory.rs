//! Host system memory detection, and the RAM profiles built on it.

use std::sync::OnceLock;

/// One gibibyte in bytes.
const GIB: u64 = 1024 * 1024 * 1024;

/// RAM that Windows and the other programs keep for themselves (about 1.2 GB on a basic notebook). The profiles
/// are picked from the RAM left after this reserve.
pub const OS_RESERVED_BYTES: u64 = GIB * 6 / 5;
/// Largest usable RAM that gets the survival profile: 2.5 GiB.
const SURVIVAL_MAX: u64 = GIB * 5 / 2;
/// Largest usable RAM that gets the mid profile: 4.5 GiB. Anything above it gets the high profile.
const MID_MAX: u64 = GIB * 9 / 2;

/// The three RAM profiles. Each one sets the frame cache cap, the 4K AI tile geometry, the preview scale the
/// Program monitor starts from, and the number of idle reusable buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamProfile {
    /// Up to 2.5 GB of usable RAM: survival mode.
    Survival2G,
    /// From 2.5 GB up to 4.5 GB of usable RAM.
    Mid4G,
    /// Above 4.5 GB of usable RAM (8 GB machines and up).
    High8G,
}

impl RamProfile {
    /// The profile for a machine with `total_bytes` of physical RAM, after [`OS_RESERVED_BYTES`]. `None` when the
    /// RAM is unknown (`0`).
    pub fn from_total_bytes(total_bytes: u64) -> Option<Self> {
        if total_bytes == 0 {
            return None;
        }
        let usable = total_bytes.saturating_sub(OS_RESERVED_BYTES);
        Some(if usable <= SURVIVAL_MAX {
            Self::Survival2G
        } else if usable <= MID_MAX {
            Self::Mid4G
        } else {
            Self::High8G
        })
    }

    /// Ceiling of the frame and thumbnail cache, in MB.
    pub const fn cache_cap_mb(self) -> u32 {
        match self {
            Self::Survival2G => 96,
            Self::Mid4G => 128,
            Self::High8G => 192,
        }
    }

    /// Edge of a 4K AI tile core, in pixels.
    pub const fn tile_core(self) -> u32 {
        match self {
            Self::Survival2G => 128,
            Self::Mid4G => 256,
            Self::High8G => 128,
        }
    }

    /// Context added on each side of a 4K AI tile core, in pixels.
    pub const fn tile_margin(self) -> u32 {
        match self {
            Self::Survival2G => 8,
            Self::Mid4G => 16,
            Self::High8G => 8,
        }
    }

    /// Whether the Program monitor starts at a quarter of the frame size (and returns there on pause). Export
    /// always restores native resolution.
    pub const fn starts_at_quarter(self) -> bool {
        matches!(self, Self::Survival2G)
    }

    /// Idle reusable buffers a buffer pool may keep.
    pub const fn pool_buffers(self) -> usize {
        match self {
            Self::Survival2G => 2,
            Self::Mid4G | Self::High8G => 2,
        }
    }
}

/// Recommended concurrent decoder limits for the machine's physical RAM.
pub const fn decoder_limits_for_ram(total_bytes: u64) -> (usize, usize) {
    if total_bytes != 0 && total_bytes <= 3 * GIB {
        (1, 2)
    } else if total_bytes == 0 || total_bytes <= 10 * GIB {
        (2, 4)
    } else if total_bytes <= 20 * GIB {
        (3, 6)
    } else {
        (4, 8)
    }
}

/// Query the host machine's total physical memory in bytes, if available. The query runs once and the answer is
/// kept for the process.
///
/// Linux reads `/proc/meminfo`. Windows asks PowerShell for `Win32_ComputerSystem`: no FFI and no `unsafe`, so
/// nothing new enters the OS-FFI allowance of ADR 0001. Other targets return `None`, and the settings apply
/// unchanged.
pub fn total_physical_memory() -> Option<u64> {
    static TOTAL: OnceLock<Option<u64>> = OnceLock::new();
    *TOTAL.get_or_init(query_total_physical_memory)
}

#[cfg(target_os = "linux")]
fn query_total_physical_memory() -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn query_total_physical_memory() -> Option<u64> {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW`: the query runs without flashing a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -ClassName Win32_ComputerSystem).TotalPhysicalMemory"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).trim().parse::<u64>().ok().filter(|&bytes| bytes > 0)
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn query_total_physical_memory() -> Option<u64> {
    None
}

/// Query physical memory available for new work in bytes, when the host can report it.
/// Linux reads `MemAvailable`; other targets avoid adding platform FFI here.
#[cfg(target_os = "linux")]
pub fn available_physical_memory() -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    content
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .map(|kb| kb.saturating_mul(1024))
}

#[cfg(not(target_os = "linux"))]
pub fn available_physical_memory() -> Option<u64> {
    None
}

/// The RAM profile of this machine, or `None` when its RAM is unknown.
pub fn memory_profile() -> Option<RamProfile> {
    total_physical_memory().and_then(RamProfile::from_total_bytes)
}

/// Compute a recommended GOP frame cache budget (in bytes) for a machine of `total_bytes` RAM.
///
/// The base is 1 GiB, scaled up on large machines as before. The result is then capped by the RAM profile
/// (96 MB on the survival profile, 128 MB on the mid profile, 192 MB above that). On 32-bit targets, or when the
/// RAM is unknown, the frame budget default applies.
pub fn default_frame_budget_for_ram(total_bytes: u64) -> usize {
    if usize::BITS <= 32 {
        return veloce_codecs::FRAME_BUDGET;
    }
    let gib = total_bytes as f64 / GIB as f64;
    let tier: u64 = if gib >= 30.0 {
        5 * (512 * 1024 * 1024)
    } else if gib >= 14.0 {
        3 * (512 * 1024 * 1024)
    } else {
        1024 * 1024 * 1024
    };
    let capped = match RamProfile::from_total_bytes(total_bytes) {
        Some(profile) => tier.min(u64::from(profile.cache_cap_mb()) * 1024 * 1024),
        None => tier,
    };
    capped.min(usize::MAX as u64) as usize
}

/// The frame cache cap (MB) for a machine of `total_bytes` RAM: `None` when the RAM is unknown.
pub fn frame_cache_cap_mb(total_bytes: u64) -> Option<u32> {
    RamProfile::from_total_bytes(total_bytes).map(RamProfile::cache_cap_mb)
}

/// The preview cache budget (MB) to actually use for an explicit RAM amount.
/// Unknown RAM gets the conservative 192 MB desktop ceiling.
pub fn effective_frame_cache_mb_for_ram(user_mb: u32, total_bytes: u64) -> u32 {
    frame_cache_cap_mb(total_bytes).map_or(user_mb.min(192), |cap| user_mb.min(cap))
}

/// The preview cache budget (MB) to actually use: the user's setting, capped by the detected RAM tier.
pub fn effective_frame_cache_mb(user_mb: u32) -> u32 {
    effective_frame_cache_mb_for_ram(user_mb, total_physical_memory().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_boundaries_discount_the_os_reserve() {
        assert_eq!(RamProfile::from_total_bytes(0), None);
        // Usable RAM = total − 1.2 GiB.
        assert_eq!(RamProfile::from_total_bytes(2 * GIB), Some(RamProfile::Survival2G));
        assert_eq!(RamProfile::from_total_bytes(SURVIVAL_MAX + OS_RESERVED_BYTES), Some(RamProfile::Survival2G));
        assert_eq!(RamProfile::from_total_bytes(SURVIVAL_MAX + OS_RESERVED_BYTES + 1), Some(RamProfile::Mid4G));
        assert_eq!(RamProfile::from_total_bytes(4 * GIB), Some(RamProfile::Mid4G));
        assert_eq!(RamProfile::from_total_bytes(MID_MAX + OS_RESERVED_BYTES), Some(RamProfile::Mid4G));
        assert_eq!(RamProfile::from_total_bytes(MID_MAX + OS_RESERVED_BYTES + 1), Some(RamProfile::High8G));
        assert_eq!(RamProfile::from_total_bytes(8 * GIB), Some(RamProfile::High8G));
    }

    #[test]
    fn decoder_limits_scale_with_physical_ram() {
        assert_eq!(decoder_limits_for_ram(2 * GIB), (1, 2));
        assert_eq!(decoder_limits_for_ram(4 * GIB), (2, 4));
        assert_eq!(decoder_limits_for_ram(8 * GIB), (2, 4));
        assert_eq!(decoder_limits_for_ram(16 * GIB), (3, 6));
        assert_eq!(decoder_limits_for_ram(32 * GIB), (4, 8));
        assert_eq!(decoder_limits_for_ram(0), (2, 4));
    }

    #[test]
    fn survival_profile_has_the_96_mb_cache_and_128_tiles() {
        let p = RamProfile::Survival2G;
        assert_eq!(p.cache_cap_mb(), 96);
        assert_eq!((p.tile_core(), p.tile_margin()), (128, 8));
        assert!(p.starts_at_quarter());
        assert_eq!(p.pool_buffers(), 2);
    }

    #[test]
    fn mid_and_high_profiles_use_bounded_tiles_and_native_preview() {
        for (p, cap) in [(RamProfile::Mid4G, 128), (RamProfile::High8G, 192)] {
            assert_eq!(p.cache_cap_mb(), cap);
            if p == RamProfile::Mid4G {
                assert_eq!((p.tile_core(), p.tile_margin()), (256, 16));
            } else {
                assert_eq!((p.tile_core(), p.tile_margin()), (128, 8));
                assert_eq!(p.pool_buffers(), 2);
            }
            assert!(!p.starts_at_quarter());
        }
    }

    #[test]
    fn ram_scaled_budget_is_capped_by_the_profile() {
        if usize::BITS <= 32 {
            assert_eq!(default_frame_budget_for_ram(32 * GIB), veloce_codecs::FRAME_BUDGET);
            return;
        }
        // Unknown RAM keeps the 1 GiB base.
        assert_eq!(default_frame_budget_for_ram(0), 1 << 30);
        // 2 GB survival profile: 96 MB.
        assert_eq!(default_frame_budget_for_ram(2 * GIB), 96 << 20);
        // 4 GB mid profile: 128 MB.
        assert_eq!(default_frame_budget_for_ram(4 * GIB), 128 << 20);
        // 8 GB and up: 192 MB, never more.
        assert_eq!(default_frame_budget_for_ram(8 * GIB), 192 << 20);
        assert_eq!(default_frame_budget_for_ram(16 * GIB), 192 << 20);
        assert_eq!(default_frame_budget_for_ram(64 * GIB), 192 << 20);
    }

    #[test]
    fn effective_preview_cache_respects_ram_and_user_limits() {
        assert_eq!(effective_frame_cache_mb_for_ram(1536, 2 * GIB), 96);
        assert_eq!(effective_frame_cache_mb_for_ram(1536, 4 * GIB), 128);
        assert_eq!(effective_frame_cache_mb_for_ram(1536, 8 * GIB), 192);
        assert_eq!(effective_frame_cache_mb_for_ram(1536, 32 * GIB), 192);
        assert_eq!(effective_frame_cache_mb_for_ram(64, 8 * GIB), 64);
        assert_eq!(effective_frame_cache_mb_for_ram(1536, 0), 192);
    }

    #[test]
    fn frame_cache_caps_follow_the_ram_tiers() {
        assert_eq!(frame_cache_cap_mb(0), None);
        assert_eq!(frame_cache_cap_mb(2 * GIB), Some(96));
        assert_eq!(frame_cache_cap_mb(SURVIVAL_MAX + OS_RESERVED_BYTES), Some(96));
        assert_eq!(frame_cache_cap_mb(SURVIVAL_MAX + OS_RESERVED_BYTES + 1), Some(128));
        assert_eq!(frame_cache_cap_mb(4 * GIB), Some(128));
        assert_eq!(frame_cache_cap_mb(MID_MAX + OS_RESERVED_BYTES), Some(128));
        assert_eq!(frame_cache_cap_mb(MID_MAX + OS_RESERVED_BYTES + 1), Some(192));
        assert_eq!(frame_cache_cap_mb(8 * GIB), Some(192));
        assert_eq!(frame_cache_cap_mb(16 * GIB), Some(192));
    }
}
