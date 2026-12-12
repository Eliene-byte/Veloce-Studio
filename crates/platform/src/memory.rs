//! Host system memory detection.

/// Query the host machine's total physical memory in bytes, if available.
///
/// Linux reads `/proc/meminfo` with zero `unsafe`; Windows, macOS, and other targets return `None`
/// and retain the 1.0 GiB base default to keep non-media OS FFI out of `crates/platform` (ADR 0001).
#[cfg(target_os = "linux")]
pub fn total_physical_memory() -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub fn total_physical_memory() -> Option<u64> {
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

/// Compute a recommended GOP frame cache budget (in bytes) scaled to total physical RAM.
///
/// Default base budget is 1 GiB (`veloce_codecs::FRAME_BUDGET`).
/// On Linux hosts with >= 32 GiB RAM (threshold at 30.0 GiB to accommodate hardware/OS-reserved RAM), scaled to 2.5 GiB.
/// On Linux hosts with >= 16 GiB RAM (threshold at 14.0 GiB), scaled to 1.5 GiB.
/// On 32-bit/WASM targets, systems with < 16 GiB, or targets where [`total_physical_memory`] returns `None` (Windows, macOS), kept at 1.0 GiB.
pub fn default_frame_budget_for_ram(total_bytes: u64) -> usize {
    if usize::BITS <= 32 {
        return veloce_codecs::FRAME_BUDGET;
    }
    let gib = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let budget_bytes: u64 = if gib >= 30.0 {
        // 2.5 GiB on 32+ GiB systems
        5 * (512 * 1024 * 1024)
    } else if gib >= 14.0 {
        // 1.5 GiB on 16+ GiB systems
        3 * (512 * 1024 * 1024)
    } else {
        // 1.0 GiB base default
        1024 * 1024 * 1024
    };
    budget_bytes.min(usize::MAX as u64) as usize
}

/// Ultra-Lite preview cache budget (MB) for a machine of `total_bytes` RAM: 256 MB up to 4 GiB,
/// 1024 MB up to 8 GiB, `None` above that (the user's setting applies) or when RAM is unknown.
pub fn ultra_lite_frame_cache_mb(total_bytes: u64) -> Option<u32> {
    const GIB: u64 = 1024 * 1024 * 1024;
    match total_bytes {
        0 => None,
        b if b <= 4 * GIB => Some(256),
        b if b <= 8 * GIB => Some(1024),
        _ => None,
    }
}

/// The preview cache budget (MB) to actually use: the user's setting, capped by the Ultra-Lite
/// policy when the host reports its RAM (Linux; elsewhere the setting is used unchanged).
pub fn effective_frame_cache_mb(user_mb: u32) -> u32 {
    total_physical_memory().and_then(ultra_lite_frame_cache_mb).map_or(user_mb, |cap| user_mb.min(cap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_scaled_budget_calculations() {
        if usize::BITS <= 32 {
            assert_eq!(default_frame_budget_for_ram(32 * 1024 * 1024 * 1024), veloce_codecs::FRAME_BUDGET);
            return;
        }
        // < 14 GiB -> 1 GiB
        assert_eq!(default_frame_budget_for_ram(8 * 1024 * 1024 * 1024), 1 << 30);
        // Threshold edge at 14.0 GiB:
        // 13.9 GiB -> 1.0 GiB
        let gib_13_9 = (13.9 * 1024.0 * 1024.0 * 1024.0) as u64;
        assert_eq!(default_frame_budget_for_ram(gib_13_9), 1 << 30);
        // 14.0 GiB -> 1.5 GiB
        let gib_14_0 = (14.0 * 1024.0 * 1024.0 * 1024.0) as u64;
        assert_eq!(default_frame_budget_for_ram(gib_14_0), 3 << 29);
        // 16 GiB -> 1.5 GiB
        assert_eq!(default_frame_budget_for_ram(16 * 1024 * 1024 * 1024), 3 << 29);
        // Threshold edge at 30.0 GiB:
        // 29.9 GiB -> 1.5 GiB
        let gib_29_9 = (29.9 * 1024.0 * 1024.0 * 1024.0) as u64;
        assert_eq!(default_frame_budget_for_ram(gib_29_9), 3 << 29);
        // 30.0 GiB -> 2.5 GiB
        let gib_30_0 = (30.0 * 1024.0 * 1024.0 * 1024.0) as u64;
        assert_eq!(default_frame_budget_for_ram(gib_30_0), (5u64 << 29).min(usize::MAX as u64) as usize);
        // 32 GiB -> 2.5 GiB
        assert_eq!(default_frame_budget_for_ram(32 * 1024 * 1024 * 1024), (5u64 << 29).min(usize::MAX as u64) as usize);
        // 64 GiB -> 2.5 GiB (maintainer conservative ceiling)
        assert_eq!(default_frame_budget_for_ram(64 * 1024 * 1024 * 1024), (5u64 << 29).min(usize::MAX as u64) as usize);
    }
}

#[cfg(test)]
mod ultra_lite_tests {
    use super::ultra_lite_frame_cache_mb;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn ultra_lite_budget_follows_ram_tiers() {
        assert_eq!(ultra_lite_frame_cache_mb(0), None);
        assert_eq!(ultra_lite_frame_cache_mb(2 * GIB), Some(256));
        assert_eq!(ultra_lite_frame_cache_mb(4 * GIB), Some(256));
        assert_eq!(ultra_lite_frame_cache_mb(8 * GIB), Some(1024));
        assert_eq!(ultra_lite_frame_cache_mb(16 * GIB), None);
    }
}
