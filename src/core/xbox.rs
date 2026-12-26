//! Xbox: the store's deals page, sorted by discount, and Xbox Wire's weekly
//! "Free Play Days" post.
use super::{html, model::*, text, time};
use serde_json::Value;

const HERO: [&str; 4] = ["superHeroArt", "titledHeroArt", "poster", "boxArt"];

fn page(title: &str, id: &str) -> String {
    format!("https://www.xbox.com/en-US/games/store/{}/{id}", html::slug(title))
}

pub fn parse_deals(page_html: &str) -> Result<Vec<Offer>, String> {
    let from = page_html.find("__PRELOADED_STATE__").ok_or("Xbox's deals page has a new layout")?;
    let json = page_html[from..].find('{').map(|i| &page_html[from + i..]).ok_or("Xbox's deals page has a new layout")?;
    // More script follows the data, so read exactly one value and stop.
    let v: Value = serde_json::Deserializer::from_str(json).into_iter().next().and_then(Result::ok).ok_or("Xbox's deals page could not be read")?;
    let games = v["core2"]["products"]["productSummaries"].as_object().ok_or("Xbox's deals page has a new layout")?;
    let order: Vec<&str> = v["core2"]["channels"]["channelData"]
        .as_object()
        .into_iter()
        .flat_map(|c| c.values())
        .flat_map(|c| c["data"]["products"].as_array().into_iter().flatten())
        .filter_map(|p| p["productId"].as_str())
        .collect();
    if order.is_empty() {
        return Err("Xbox's deals page came back empty".into());
    }
    Ok(order.iter().filter_map(|id| deal(games.get(*id)?, id)).collect())
}

fn deal(p: &Value, id: &str) -> Option<Offer> {
    let price = p["specificPrices"]["purchaseable"].as_array()?.iter().find(|x| x["listPrice"].as_f64() == Some(0.0) && x["msrp"].as_f64().is_some_and(|m| m > 0.0))?;
    let title = p["title"].as_str()?.trim().to_string();
    let on_pc = p["availableOn"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some("PC")));
    let worth = price["msrp"].as_f64();
    Some(Offer {
        id: format!("xbox:{id}"),
        store: Store::Xbox,
        source: Source::Xbox,
        url: page(&title, id),
        app_url: on_pc.then(|| format!("ms-windows-store://pdp/?ProductId={id}")),
        image: HERO.iter().find_map(|k| p["images"][k]["url"].as_str().map(String::from)),
        worth,
        worth_text: worth.map(|w| text::price(w, price["currency"].as_str().unwrap_or("USD"))),
        end: price["endDateUtc"].as_str().and_then(time::us_slash),
        end_exact: true,
        kind: if p["productKind"].as_str() == Some("Durable") { Kind::Dlc } else { Kind::Game },
        gamepass: price["eligibilityInfo"]["eligibility"].as_str().unwrap_or("None") != "None",
        title,
        ..Offer::default()
    })
}

pub fn parse_weekend(rss: &str, now: i64) -> Result<Vec<Offer>, String> {
    if !rss.contains("<rss") {
        return Err("Xbox Wire sent something that isn't its news feed".into());
    }
    let Some(post) = rss.split("<item>").nth(1) else { return Ok(vec![]) };
    let posted = html::between(post, "<pubDate>", "</pubDate>").and_then(time::rfc2822).ok_or("Xbox Wire's feed has a new layout")?;
    let end = sunday_night(posted);
    if now >= end {
        return Ok(vec![]);
    }
    let mut out: Vec<Offer> = vec![];
    // Until a heading says otherwise, assume Game Pass is needed.
    let mut gamepass = true;
    let mut rest = post;
    loop {
        let heading = rest.find("<h2");
        let badge = rest.find("data-product-id=\"");
        match (heading, badge) {
            (Some(h), b) if b.is_none_or(|b| h < b) => {
                let title = html::words(html::between(&rest[h..], ">", "</h2>").unwrap_or_default()).to_lowercase();
                if title.contains("free play days") {
                    gamepass = !title.contains("for all");
                }
                rest = &rest[h + 3..];
            }
            (_, Some(b)) => {
                rest = &rest[b + 17..];
                let id = rest.split('"').next().unwrap_or_default().to_uppercase();
                let card = &rest[..rest.find("data-product-id=\"").unwrap_or(rest.len())];
                let title = html::between(card, "alt=\"", "\"").map(html::unescape).unwrap_or_default();
                let known = out.iter().any(|o| o.url.ends_with(&id));
                if !known && !title.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                    out.push(Offer {
                        id: format!("xbox:{id}:{posted}"),
                        store: Store::Xbox,
                        source: Source::Weekend,
                        url: page(&title, &id),
                        image: html::between(card, "src=\"", "\"").map(html::unescape),
                        title,
                        start: Some(posted),
                        end: Some(end),
                        kind: Kind::Weekend,
                        gamepass,
                        ..Offer::default()
                    });
                }
            }
            _ => return Ok(out),
        }
    }
}

/// Free Play Days run from the Thursday post through Sunday, Pacific time.
fn sunday_night(posted: i64) -> i64 {
    let offset = time::pacific_offset(posted);
    let local = posted + offset;
    let days = (7 - time::civil(local).weekday) % 7;
    (local.div_euclid(86_400) + days) * 86_400 + 23 * 3600 + 59 * 60 - offset
}
