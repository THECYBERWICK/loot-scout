//! Dates, without a date library: the stores use five fixed formats.

/// Days from 1970-01-01 to a calendar date.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn month_len(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Seconds since 1970 for a UTC date and time, or None if there is no such moment.
pub fn at(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> Option<i64> {
    let ok = (1970..=9999).contains(&y)
        && (1..=12).contains(&m)
        && (1..=month_len(y, m)).contains(&d)
        && (0..24).contains(&h)
        && (0..60).contains(&mi)
        && (0..61).contains(&s);
    ok.then(|| days(y, m, d) * 86_400 + h * 3600 + mi * 60 + s)
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Civil {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    /// 0 is Sunday.
    pub weekday: i64,
}

pub fn civil(ts: i64) -> Civil {
    let (z, secs) = (ts.div_euclid(86_400), ts.rem_euclid(86_400));
    let e = z + 719_468;
    let era = e.div_euclid(146_097);
    let doe = e - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    Civil {
        year: yoe + era * 400 + i64::from(month <= 2),
        month,
        day: doy - (153 * mp + 2) / 5 + 1,
        hour: secs / 3600,
        minute: secs % 3600 / 60,
        weekday: (z + 4).rem_euclid(7),
    }
}

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

pub fn month_name(m: i64) -> &'static str {
    MONTHS[(m - 1).rem_euclid(12) as usize]
}

/// "Dec", "december" and so on.
pub fn month_number(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    if w.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| m.to_ascii_lowercase().starts_with(&w)).map(|i| i as i64 + 1)
}

pub fn weekday_name(d: i64) -> &'static str {
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][d.rem_euclid(7) as usize]
}

fn numbers(s: &str) -> Vec<i64> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect()
}

/// `2026-12-25T16:00:00.000Z`
pub fn iso(s: &str) -> Option<i64> {
    match numbers(s)[..] {
        [y, m, d, h, mi, sec, ..] => at(y, m, d, h, mi, sec),
        _ => None,
    }
}

/// `2026-12-31 23:59:00`
pub fn sql(s: &str) -> Option<i64> {
    iso(s)
}

/// `01/07/2027 09:59:59`, month first, UTC
pub fn us_slash(s: &str) -> Option<i64> {
    match numbers(s)[..] {
        [m, d, y, h, mi, sec] => at(y, m, d, h, mi, sec),
        _ => None,
    }
}

/// `Thu, 17 Dec 2026 16:00:00 +0000`
pub fn rfc2822(s: &str) -> Option<i64> {
    let w: Vec<&str> = s.split_whitespace().collect();
    let i = w.iter().position(|x| month_number(x).is_some())?;
    let day = w.get(i.checked_sub(1)?)?.parse().ok()?;
    let year = w.get(i + 1)?.parse().ok()?;
    let clock = numbers(w.get(i + 2)?);
    let zone = w.get(i + 3).copied().unwrap_or("+0000");
    let shift = match zone.as_bytes() {
        [sign @ (b'+' | b'-'), ..] if zone.len() == 5 => {
            let v: i64 = zone[1..].parse().ok()?;
            (v / 100 * 3600 + v % 100 * 60) * if *sign == b'-' { -1 } else { 1 }
        }
        _ => 0,
    };
    match clock[..] {
        [h, mi, sec] => at(year, month_number(w[i])?, day, h, mi, sec).map(|t| t - shift),
        _ => None,
    }
}

/// Offset of US Pacific time, which Xbox uses for its deadlines.
pub fn pacific_offset(ts: i64) -> i64 {
    let y = civil(ts - 8 * 3600).year;
    let nth_sunday = |month: i64, n: i64| {
        let first = days(y, month, 1);
        first + (7 - (first + 4).rem_euclid(7)) % 7 + (n - 1) * 7
    };
    let starts = nth_sunday(3, 2) * 86_400 + 10 * 3600;
    let ends = nth_sunday(11, 1) * 86_400 + 9 * 3600;
    if (starts..ends).contains(&ts) {
        -7 * 3600
    } else {
        -8 * 3600
    }
}
