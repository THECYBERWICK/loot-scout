//! GamerPower.com's free API, which covers the stores that publish no list of
//! their own. Its terms ask for a visible link back, which the app window has.
use super::{html, model::*, text, time};
use serde_json::Value;

pub fn parse(json: &str, now: i64) -> Result<Vec<Offer>, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "GamerPower sent something that isn't its list")?;
    // With nothing to give away it answers with an object that says so.
    let Some(list) = v.as_array() else {
        return if v["status"].is_number() { Ok(vec![]) } else { Err("GamerPower's list has a new layout".into()) };
    };
    Ok(list.iter().filter_map(|g| offer(g, now)).collect())
}

fn offer(g: &Value, now: i64) -> Option<Offer> {
    let s = |k: &str| g[k].as_str().unwrap_or_default();
    if s("type") != "Game" || s("status") != "Active" {
        return None;
    }
    let platforms = s("platforms").to_lowercase();
    if !["pc", "xbox", "playstation"].iter().any(|p| platforms.contains(p)) {
        return None;
    }
    let full = html::unescape(s("title"));
    let name = full.trim().trim_end_matches("Giveaway").trim_end();
    // Keys come from sign-up sites, not from the store.
    if name.ends_with("Key") || name.ends_with("Keys") {
        return None;
    }
    let (title, shop) = match name.strip_suffix(')').and_then(|n| n.rsplit_once('(')) {
        Some((t, shop)) => (t.trim(), shop.trim()),
        None => (name, ""),
    };
    let end = time::sql(s("end_date"));
    if title.is_empty() || end.is_some_and(|e| e <= now) {
        return None;
    }
    let (store, shop) = place(shop, &platforms);
    let worth_text = Some(s("worth")).filter(|w| text::money(w).is_some()).map(String::from);
    Some(Offer {
        id: format!("gp:{}", g["id"].as_i64()?),
        store,
        shop,
        source: Source::Gamerpower,
        title: title.into(),
        url: s("open_giveaway_url").into(),
        image: Some(s("image")).filter(|i| i.starts_with("https://")).map(String::from),
        worth: worth_text.as_deref().and_then(text::money),
        worth_text,
        start: time::sql(s("published_date")),
        end,
        end_exact: false,
        ..Offer::default()
    })
}

/// Which store it is, from the name in brackets or, failing that, the platforms.
fn place(shop: &str, platforms: &str) -> (Store, Option<String>) {
    let s = shop.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    let named = |n: &str| Some(n.to_string());
    match () {
        _ if has(&["epic"]) => (Store::Epic, None),
        _ if has(&["steam"]) => (Store::Steam, None),
        _ if has(&["gog"]) => (Store::Gog, None),
        _ if has(&["xbox", "microsoft"]) => (Store::Xbox, None),
        _ if has(&["ubisoft", "uplay"]) => (Store::Ubisoft, None),
        _ if has(&["battle.net", "blizzard"]) => (Store::Ubisoft, named("Battle.net")),
        _ if s == "ea" || has(&["ea app", "origin"]) => (Store::Ubisoft, named("the EA app")),
        _ if has(&["playstation", "psn", "ps4", "ps5"]) => (Store::Playstation, None),
        _ if has(&["itch"]) => (Store::Small, named("itch.io")),
        _ if !shop.is_empty() => (Store::Small, named(shop)),
        _ if platforms.contains("epic games") => (Store::Epic, None),
        _ if platforms.contains("steam") => (Store::Steam, None),
        _ if platforms.contains("gog") => (Store::Gog, None),
        _ if platforms.contains("pc") => (Store::Small, None),
        _ if platforms.contains("xbox") => (Store::Xbox, None),
        _ => (Store::Playstation, None),
    }
}
