//! Steam: its search page for 100%-off items, the details of each one, and the
//! file where Steam itself keeps the list of what this account owns.
use super::{html, library::Library, model::*, text, time};
use serde_json::Value;

/// One 100%-off row of Steam's search.
pub struct Hit {
    pub appid: u32,
    pub title: String,
    pub worth_text: Option<String>,
}

pub struct Details {
    pub title: String,
    pub kind: Kind,
    pub image: Option<String>,
    pub worth: Option<f64>,
    pub worth_text: Option<String>,
    /// The package a claim adds to the account.
    pub free_package: Option<u32>,
}

pub fn parse_search(json: &str) -> Result<Vec<Hit>, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "Steam sent something that isn't its search")?;
    let page = v["results_html"].as_str().filter(|_| v["success"].as_i64() == Some(1)).ok_or("Steam's search has a new layout")?;
    const ROW: &str = "data-ds-appid=\"";
    Ok(page
        .split(ROW)
        .skip(1)
        .filter(|row| row.contains("data-discount=\"100\"") && row.contains("data-price-final=\"0\""))
        .filter_map(|row| {
            Some(Hit {
                appid: row.split('"').next()?.parse().ok()?,
                title: html::unescape(html::between(row, "class=\"title\">", "</span>")?.trim()),
                worth_text: html::between(row, "discount_original_price\">", "<").map(html::unescape),
            })
        })
        .collect())
}

pub fn parse_details(json: &str, appid: u32) -> Option<Details> {
    let v: Value = serde_json::from_str(json).ok()?;
    let d = &v[appid.to_string()]["data"];
    let price = &d["price_overview"];
    let worth_text = price["initial_formatted"].as_str().filter(|s| !s.is_empty()).map(String::from);
    Some(Details {
        title: d["name"].as_str()?.into(),
        kind: if d["type"].as_str() == Some("game") { Kind::Game } else { Kind::Dlc },
        image: d["header_image"].as_str().map(String::from),
        worth: worth_text.as_deref().and_then(text::money),
        worth_text,
        free_package: d["package_groups"].as_array().into_iter().flatten().flat_map(|g| g["subs"].as_array().into_iter().flatten()).find_map(|s| {
            let free = s["is_free_license"].as_bool() == Some(true) && s["price_in_cents_with_discount"].as_i64() == Some(0);
            free.then(|| s["packageid"].as_u64())?.map(|p| p as u32)
        }),
    })
}

/// "Free to keep when you get it before Jan 4, 2027 @ 10:00am." Steam leaves the
/// year out when it is the current one, and puts the day first in some regions.
pub fn parse_deadline(page: &str, now: i64, offset: i64) -> Option<i64> {
    let line = html::between(page, "when you get it before ", "<")?;
    let (mut day, mut month, mut year, mut clock) = (None, None, None, None);
    for w in line.split(|c: char| c.is_whitespace() || matches!(c, ',' | '@')).filter(|w| !w.is_empty()).take(6) {
        let w = w.trim_end_matches('.');
        if let Some((h, rest)) = w.split_once(':') {
            let mi: i64 = rest.get(..2)?.parse().ok()?;
            let h: i64 = h.parse().ok()?;
            clock = Some(match rest.get(2..).unwrap_or_default().to_ascii_lowercase().as_str() {
                "am" => (h % 12, mi),
                "pm" => (h % 12 + 12, mi),
                _ => (h, mi),
            });
            break;
        } else if let Ok(n) = w.parse::<i64>() {
            if n > 31 { year = Some(n) } else { day = Some(n) }
        } else {
            month = month.or(time::month_number(w));
        }
    }
    let (h, mi) = clock?;
    let on = |y| time::at(y, month?, day?, h, mi, 0).map(|t| t - offset);
    match year {
        Some(y) => on(y),
        None => {
            let y = time::civil(now + offset).year;
            on(y).filter(|&t| t > now - 86_400).or_else(|| on(y + 1))
        }
    }
}

/// For when the details service is down: DLC pages carry a note about needing the game.
pub fn page_is_dlc(page: &str) -> bool {
    page.contains("game_area_dlc_bubble")
}

impl Hit {
    pub fn to_offer(&self, d: Option<&Details>, end: Option<i64>) -> Offer {
        let worth_text = d.and_then(|d| d.worth_text.clone()).or(self.worth_text.clone());
        Offer {
            id: format!("steam:{}", self.appid),
            store: Store::Steam,
            source: Source::Steam,
            title: d.map_or(self.title.clone(), |d| d.title.clone()),
            url: format!("https://store.steampowered.com/app/{}/", self.appid),
            app_url: Some(format!("steam://store/{}", self.appid)),
            image: d.and_then(|d| d.image.clone()).or(Some(format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg", self.appid))),
            worth: worth_text.as_deref().and_then(text::money),
            worth_text,
            end,
            end_exact: end.is_some(),
            // Without the details there is no telling, and a game is worth hearing about.
            kind: d.map_or(Kind::Game, |d| d.kind),
            ..Offer::default()
        }
    }
}

/// What this account owns, from Steam's `packageinfo.vdf`.
pub fn parse_library(bytes: &[u8]) -> Option<Library> {
    let mut r = Reader { bytes, at: 0 };
    let magic = r.u32()?;
    if magic >> 8 != 0x0006_5655 {
        return None;
    }
    r.skip(4)?;
    let mut lib = Library::default();
    loop {
        let package = r.u32()?;
        if package == u32::MAX {
            return Some(lib);
        }
        // A checksum, a change number and, in newer files, an access token.
        r.skip(20 + 4 + if magic & 0xff >= 0x28 { 8 } else { 0 })?;
        let mut apps = vec![];
        r.map(&mut apps, false, 0)?;
        if package != 0 {
            lib.packages.insert(package);
            lib.apps.extend(apps);
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self, n: usize) -> Option<()> {
        self.at = self.at.checked_add(n).filter(|&e| e <= self.bytes.len())?;
        Some(())
    }
    fn u32(&mut self) -> Option<u32> {
        let b = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    }
    fn text(&mut self) -> Option<&[u8]> {
        let rest = self.bytes.get(self.at..)?;
        let n = rest.iter().position(|&b| b == 0)?;
        self.at += n + 1;
        Some(&rest[..n])
    }
    /// Steam's nested key-value format. Only the numbers inside "appids" matter here.
    fn map(&mut self, apps: &mut Vec<u32>, wanted: bool, depth: u8) -> Option<()> {
        if depth > 32 {
            return None;
        }
        loop {
            let kind = *self.bytes.get(self.at)?;
            self.at += 1;
            if kind == 8 {
                return Some(());
            }
            let is_apps = self.text()? == b"appids";
            match kind {
                0 => self.map(apps, is_apps, depth + 1)?,
                1 => {
                    self.text()?;
                }
                2 => {
                    let n = self.u32()?;
                    if wanted {
                        apps.push(n);
                    }
                }
                3 | 4 | 6 => self.skip(4)?,
                7 | 10 => self.skip(8)?,
                _ => return None,
            }
        }
    }
}
