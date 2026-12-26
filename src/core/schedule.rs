//! When to look. Times are minutes on the user's clock, twice a day.
const DAY: i64 = 86_400;

fn slots(times: &[(u8, u8); 2], day: i64, offset: i64) -> impl Iterator<Item = i64> + '_ {
    times.iter().map(move |&(h, m)| day * DAY + i64::from(h) * 3600 + i64::from(m) * 60 - offset)
}

/// The next check after `now`.
pub fn next(times: &[(u8, u8); 2], now: i64, offset: i64) -> i64 {
    let today = (now + offset).div_euclid(DAY);
    (today..today + 2).flat_map(|d| slots(times, d, offset)).filter(|&t| t > now).min().unwrap_or(now + DAY)
}

/// True if a check time has passed since the last good check.
pub fn due(times: &[(u8, u8); 2], last_ok: i64, now: i64, offset: i64) -> bool {
    let today = (now + offset).div_euclid(DAY);
    (today - 1..=today).flat_map(|d| slots(times, d, offset)).filter(|&t| t <= now).max().is_some_and(|t| last_ok < t)
}

/// Seconds to wait after the nth failed check in a row.
pub fn retry_after(fails: u32) -> i64 {
    match fails {
        0 | 1 => 300,
        2 => 900,
        3 => 1800,
        _ => 3600,
    }
}
