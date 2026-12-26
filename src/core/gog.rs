//! GOG's public catalogue, asked for paid games that cost nothing today.
use super::{html, links, model::*};
use serde_json::Value;

pub fn parse(json: &str) -> Result<Vec<Offer>, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "GOG sent something that isn't its catalogue")?;
    let products = v["products"].as_array().ok_or("GOG's catalogue has a new layout")?;
    let amount = |p: &Value, which: &str| p["price"][which]["amount"].as_str().and_then(|s| s.parse::<f64>().ok());
    Ok(products
        .iter()
        .filter(|p| amount(p, "finalMoney") == Some(0.0) && amount(p, "baseMoney").is_some_and(|b| b > 0.0))
        .filter_map(|p| {
            let url = p["storeLink"].as_str().filter(|u| links::safe(u))?;
            Some(Offer {
                id: format!("gog:{}", p["id"].as_str()?),
                store: Store::Gog,
                source: Source::Gog,
                title: html::unescape(p["title"].as_str()?),
                url: url.into(),
                image: p["coverHorizontal"].as_str().map(String::from),
                worth: amount(p, "baseMoney"),
                worth_text: p["price"]["base"].as_str().map(String::from),
                kind: if p["productType"].as_str() == Some("dlc") { Kind::Dlc } else { Kind::Game },
                ..Offer::default()
            })
        })
        .collect())
}
