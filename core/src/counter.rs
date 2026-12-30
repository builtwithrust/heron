/// Computes counter delta between two SNMP counter readings.
/// Returns `None` if a device reboot was detected (baseline must be reset)
/// or if elapsed time is invalid.
pub fn compute_counter_delta(
    prev: u64,
    curr: u64,
    is_counter64: bool,
    rebooted: bool,
) -> Option<u64> {
    if rebooted {
        return None;
    }
    if curr >= prev {
        return Some(curr - prev);
    }
    if is_counter64 {
        // 64-bit counters practically never wrap in normal poll intervals;
        // a decrease without a detected reboot usually indicates a counter reset.
        None
    } else {
        // 32-bit counter wrap: (2^32 - prev) + curr
        let max32 = u32::MAX as u64 + 1;
        if prev < max32 && curr < max32 {
            Some((max32 - prev) + curr)
        } else {
            None
        }
    }
}

/// Computes bits-per-second (bps) from two octet counter readings.
pub fn compute_octet_rate_bps(
    prev_octets: u64,
    curr_octets: u64,
    elapsed_secs: f64,
    is_counter64: bool,
    rebooted: bool,
    max_speed_bps: Option<f64>,
) -> Option<f64> {
    if elapsed_secs <= 0.0 {
        return None;
    }
    let delta_octets = compute_counter_delta(prev_octets, curr_octets, is_counter64, rebooted)?;
    let bps = (delta_octets as f64 * 8.0) / elapsed_secs;
    // Sanity-cap: discard impossible spikes (> 1.5x interface speed)
    if let Some(cap) = max_speed_bps.filter(|c| *c > 0.0) {
        if bps > cap * 1.5 {
            return None;
        }
    }
    Some(bps)
}

/// Computes interface utilization percentage (0.0..=100.0).
pub fn compute_utilization_percent(bps: f64, speed_bps: f64) -> f64 {
    if speed_bps <= 0.0 || bps <= 0.0 {
        return 0.0;
    }
    ((bps / speed_bps) * 100.0).clamp(0.0, 100.0)
}

/// Returns true if `sysUpTime` decreased compared to the previous reading.
pub fn detect_reboot(prev_uptime_ticks: Option<u64>, curr_uptime_ticks: Option<u64>) -> bool {
    match (prev_uptime_ticks, curr_uptime_ticks) {
        (Some(prev), Some(curr)) => curr < prev,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_64bit_delta_and_bps() {
        // 1,250,000 octets in 10s = 1,000,000 bps (1 Mbps)
        let bps = compute_octet_rate_bps(1_000, 1_251_000, 10.0, true, false, Some(1e9)).unwrap();
        assert!((bps - 1_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn counter32_wrap_handled() {
        let prev = u32::MAX as u64 - 99;
        let curr = 100;
        let delta = compute_counter_delta(prev, curr, false, false).unwrap();
        assert_eq!(delta, 200);
    }

    #[test]
    fn reboot_resets_baseline() {
        assert!(detect_reboot(Some(500_000), Some(120)));
        assert!(compute_octet_rate_bps(1_000, 2_000, 10.0, true, true, None).is_none());
    }

    #[test]
    fn utilization_clamped() {
        assert!((compute_utilization_percent(500_000_000.0, 1_000_000_000.0) - 50.0).abs() < 1e-6);
        assert_eq!(compute_utilization_percent(2e9, 1e9), 100.0);
    }
}
