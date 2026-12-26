//! The words in notifications.
use super::{model::*, time};

pub struct Message {
    pub title: String,
    pub body: String,
}

pub fn clock(hour: i64, minute: i64, h24: bool) -> String {
    if h24 {
        format!("{hour}:{minute:02}")
    } else {
        format!("{}:{minute:02} {}", if hour % 12 == 0 { 12 } else { hour % 12 }, if hour < 12 { "AM" } else { "PM" })
    }
}

/// "until 9:00 AM tomorrow". `exact` is false when the store only names the day.
pub fn until(end: i64, now: i64, offset: i64, exact: bool, h24: bool) -> String {
    let c = time::civil(end + offset);
    let days = (end + offset).div_euclid(86_400) - (now + offset).div_euclid(86_400);
    let t = clock(c.hour, c.minute, h24);
    match (days, exact) {
        (..=0, true) => format!("until {t} today"),
        (..=0, false) => "until the end of today".into(),
        (1, true) => format!("until {t} tomorrow"),
        (1, false) => "until tomorrow".into(),
        (2..=6, true) => format!("until {t} on {}", time::weekday_name(c.weekday)),
        (2..=6, false) => format!("until {}", time::weekday_name(c.weekday)),
        _ => format!("until {} {}", time::month_name(c.month), c.day),
    }
}

pub fn new_games(games: &[&Offer], now: i64, offset: i64, h24: bool) -> Message {
    let deadline = |o: &Offer| o.end.map(|e| until(e, now, offset, o.end_exact, h24));
    match games {
        [o] if o.kind == Kind::Weekend => Message {
            title: format!("{} is free to play for a few days", o.title),
            body: format!("On {}{}. This one is a trial, not to keep.", o.shop_name(), deadline(o).map(|d| format!(" {d}")).unwrap_or_default()),
        },
        [o] => {
            let mut body = String::new();
            if let Some(w) = &o.worth_text {
                body += &format!("Usually {w}. ");
            }
            if let Some(d) = deadline(o) {
                body += &format!("Free {d}. ");
            }
            Message { title: format!("{} is free on {}", o.title, o.shop_name()), body: body + "Want to claim it?" }
        }
        _ => {
            let t: Vec<&str> = games.iter().map(|o| o.title.as_str()).collect();
            let names = match t[..] {
                [] => String::new(),
                [a, b] => format!("{a} and {b}"),
                [a, b, c] => format!("{a}, {b} and {c}"),
                [a, b, c, ref more @ ..] => format!("{a}, {b}, {c} and {} more", more.len()),
                [a] => a.into(),
            };
            Message { title: format!("{} games are free right now", games.len()), body: format!("{names}. Want to claim them?") }
        }
    }
}

pub fn last_chance(o: &Offer, now: i64, offset: i64, h24: bool) -> Message {
    let d = o.end.map(|e| until(e, now, offset, o.end_exact, h24)).unwrap_or_default();
    Message { title: format!("Last chance for {}", o.title), body: format!("Free on {} {d}. Want to claim it?", o.shop_name()) }
}

pub fn did_you_get(o: &Offer, now: i64, offset: i64, h24: bool) -> Message {
    let d = o.end.map(|e| until(e, now, offset, o.end_exact, h24)).unwrap_or_default();
    Message { title: format!("Did you get {}?", o.title), body: format!("It's free on {} {d}.", o.shop_name()) }
}

pub fn price(amount: f64, currency: &str) -> String {
    match currency {
        "USD" => format!("${amount:.2}"),
        "EUR" => format!("€{amount:.2}"),
        "GBP" => format!("£{amount:.2}"),
        _ => format!("{amount:.2} {currency}"),
    }
}

/// The number in a price: `$24.20`, `1.234,56€`, `¥1,980`.
pub fn money(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    let t = t.trim_matches(['.', ',']);
    if t.is_empty() {
        return None;
    }
    // The last mark is a decimal point only if two digits or fewer follow it.
    let (whole, cents) = match t.rfind(['.', ',']) {
        Some(i) if t.len() - i <= 3 => (&t[..i], &t[i + 1..]),
        _ => (t, ""),
    };
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    format!("{}.{}", if whole.is_empty() && !cents.is_empty() { "0" } else { &whole }, if cents.is_empty() { "0" } else { cents }).parse().ok()
}
/// A title without trademark marks or doubled spaces.
pub fn tidy(title: &str) -> String {
    title.replace(['®', '™', '©'], "").split_whitespace().collect::<Vec<_>>().join(" ")
}
