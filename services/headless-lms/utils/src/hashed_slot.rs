use chrono::{DateTime, TimeDelta, Utc};

/// The first point at or after `at` of `key`'s grid: `step` apart, at an offset into the step fixed
/// per key. Spreads periodic work for many keys evenly over the step, and keeps each key's time
/// across processes and releases.
pub fn hashed_slot(key: &str, at: DateTime<Utc>, step: TimeDelta) -> DateTime<Utc> {
    // FNV-1a: the standard library's hashers do not promise a stable output.
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let step = step.num_seconds().max(1);
    let offset = i64::try_from(hash % step.unsigned_abs()).unwrap_or(0);
    let secs = at.timestamp() + i64::from(at.timestamp_subsec_nanos() > 0);
    let point = (secs - offset + step - 1).div_euclid(step) * step + offset;
    DateTime::from_timestamp(point, 0).unwrap_or(at)
}
