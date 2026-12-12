//! Host system memory detection, and the RAM-profile budgets built on it.

use std::sync::OnceLock;

use veloce_render::memory_profile::{GIB, MemoryProfile};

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
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -ClassName Win32_ComputerSystem).TotalPhysicalMemory",
        ])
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
pub fn memory_profile() -> Option<MemoryProfile> {
    total_physical_memory().and_then(MemoryProfile::from_total_bytes)
}

/// Compute a recommended GOP frame cache budget (in bytes) for a machine of `total_bytes` RAM.
///
/// The base is 1 GiB, scaled up on large machines as before. The result is then capped by the RAM profile
/// (96 MB on 2 GB, 256 MB on 4 GB, 900 MB above 4.5 GB). On 32-bit targets, or when the RAM is unknown, the
/// frame budget default applies.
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
    let capped = match MemoryProfile::from_total_bytes(total_bytes) {
        Some(profile) => tier.min(u64::from(profile.cache_cap_mb()) * 1024 * 1024),
        None => tier,
    };
    capped.min(usize::MAX as u64) as usize
}

/// The frame cache cap (MB) for a machine of `total_bytes` RAM: `None` when the RAM is unknown.
pub fn frame_cache_cap_mb(total_bytes: u64) -> Option<u32> {
    MemoryProfile::from_total_bytes(total_bytes).map(MemoryProfile::cache_cap_mb)
}

/// The preview cache budget (MB) to actually use: the user's setting, capped by the RAM profile when the host
/// reports its RAM. Without a report the setting is used unchanged.
pub fn effective_frame_cache_mb(user_mb: u32) -> u32 {
    memory_profile().map_or(user_mb, |profile| user_mb.min(profile.cache_cap_mb()))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // 4 GB mid profile: 256 MB.
        assert_eq!(default_frame_budget_for_ram(4 * GIB), 256 << 20);
        // 8 GB and up: 900 MB, never more.
        assert_eq!(default_frame_budget_for_ram(8 * GIB), 900 << 20);
        assert_eq!(default_frame_budget_for_ram(16 * GIB), 900 << 20);
        assert_eq!(default_frame_budget_for_ram(64 * GIB), 900 << 20);
    }

    #[test]
    fn frame_cache_caps_follow_the_ram_tiers() {
        assert_eq!(frame_cache_cap_mb(0), None);
        assert_eq!(frame_cache_cap_mb(2 * GIB), Some(96));
        assert_eq!(frame_cache_cap_mb(GIB * 5 / 2), Some(96));
        assert_eq!(frame_cache_cap_mb(GIB * 5 / 2 + 1), Some(256));
        assert_eq!(frame_cache_cap_mb(4 * GIB), Some(256));
        assert_eq!(frame_cache_cap_mb(GIB * 9 / 2), Some(256));
        assert_eq!(frame_cache_cap_mb(GIB * 9 / 2 + 1), Some(900));
        assert_eq!(frame_cache_cap_mb(8 * GIB), Some(900));
        assert_eq!(frame_cache_cap_mb(16 * GIB), Some(900));
    }
}
