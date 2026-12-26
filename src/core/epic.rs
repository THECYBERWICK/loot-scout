//! Epic's own feed behind its Free Games page.
use super::{library::Library, model::*, time};
use serde_json::Value;

pub struct Feed {
    pub now: Vec<Offer>,
    pub soon: Vec<Offer>,
}

const ART: [&str; 5] = ["OfferImageWide", "DieselStoreFrontWide", "featuredMedia", "VaultClosed", "Thumbnail"];

pub fn parse(json: &str, now: i64) -> Result<Feed, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "Epic sent something that isn't its games list")?;
    let games = v["data"]["Catalog"]["searchStore"]["elements"].as_array().ok_or("Epic's games list has a new layout")?;
    let mut feed = Feed { now: vec![], soon: vec![] };
    for g in games {
        if let Some((start, end)) = windows(g, "promotionalOffers").into_iter().find(|&(s, e)| s <= now && now < e) {
            // The promotion says free; the price has to agree.
            if g["price"]["totalPrice"]["discountPrice"].as_i64() == Some(0) {
                feed.now.push(offer(g, start, end));
            }
        } else if let Some((start, end)) = windows(g, "upcomingPromotionalOffers").into_iter().filter(|w| w.0 > now).min() {
            feed.soon.push(offer(g, start, end));
        }
    }
    feed.soon.sort_by_key(|o| o.start);
    Ok(feed)
}

/// The periods when this game costs nothing. Epic writes "free" as "pay 0 percent".
fn windows(g: &Value, which: &str) -> Vec<(i64, i64)> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    list(&g["promotions"][which])
        .iter()
        .flat_map(|p| list(&p["promotionalOffers"]))
        .filter(|p| p["discountSetting"]["discountPercentage"].as_f64() == Some(0.0))
        .filter_map(|p| Some((time::iso(p["startDate"].as_str()?)?, time::iso(p["endDate"].as_str()?)?)))
        .collect()
}

fn offer(g: &Value, start: i64, end: i64) -> Offer {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    let in_category = |c: &str| g["categories"].as_array().is_some_and(|a| a.iter().any(|x| x["path"].as_str() == Some(c)));
    let title = text(&g["title"]);
    let kind_of = g["offerType"].as_str().unwrap_or_default();
    let page = page_slug(g).map(|s| {
        let shelf = if kind_of == "BUNDLE" || in_category("bundles") { "bundles" } else { "p" };
        format!("{shelf}/{s}")
    });
    let usual = &g["price"]["totalPrice"];
    let cents = usual["originalPrice"].as_f64().filter(|&c| c > 0.0);
    let decimals = usual["currencyInfo"]["decimals"].as_i64().unwrap_or(2);
    Offer {
        id: format!("epic:{}", page.as_deref().unwrap_or(&text(&g["id"]))),
        store: Store::Epic,
        source: Source::Epic,
        title: if title.to_lowercase().starts_with("mystery game") { "Mystery game".into() } else { title },
        url: format!("https://store.epicgames.com/en-US/{}", page.as_deref().unwrap_or("free-games")),
        app_url: page.map(|p| format!("com.epicgames.launcher://store/{p}")),
        image: ART.iter().find_map(|t| {
            let all = g["keyImages"].as_array()?;
            all.iter().find(|k| k["type"].as_str() == Some(t))?["url"].as_str().map(String::from)
        }),
        worth: cents.map(|c| c / 10f64.powi(decimals as i32)),
        worth_text: cents.and(usual["fmtPrice"]["originalPrice"].as_str().map(String::from)),
        start: Some(start),
        end: Some(end),
        end_exact: true,
        kind: if matches!(kind_of, "ADD_ON" | "DLC" | "CONSUMABLE") || in_category("addons") { Kind::Dlc } else { Kind::Game },
        ..Offer::default()
    }
}

/// Epic keeps the page address in one of four places, and writes "[]" for "none".
fn page_slug(g: &Value) -> Option<String> {
    let mapped = |v: &Value| v.as_array().and_then(|a| a.iter().find_map(|m| m["pageSlug"].as_str().map(String::from)));
    let attribute = || {
        g["customAttributes"].as_array()?.iter().find(|a| a["key"].as_str() == Some("com.epicgames.app.productSlug"))?["value"].as_str().map(String::from)
    };
    [mapped(&g["offerMappings"]), mapped(&g["catalogNs"]["mappings"]), g["productSlug"].as_str().map(String::from), attribute()]
        .into_iter()
        .flatten()
        .map(|s| s.trim_end_matches("/home").to_string())
        .find(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
}

/// The Epic launcher's own list of owned games. False if the file isn't one we know.
pub fn parse_library(json: &str, lib: &mut Library) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return false };
    let Some(items) = v["items"].as_array() else { return false };
    for i in items.iter().filter(|i| i["owned"].as_bool() == Some(true)) {
        if let Some(title) = i["title"].as_str() {
            lib.add_epic(title, i["acquisitionDate"].as_str().and_then(time::iso).unwrap_or(0));
        }
    }
    true
}
