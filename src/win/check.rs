//! One look at every store. Runs as its own short-lived process.
use super::{http, owned, sys, toast};
use loot_scout::{
    epic, gamerpower, gog, links,
    model::{Kind, Offer, Source, Store},
    notify::{self, Notice},
    schedule,
    state::{self, Checked, State, Status},
    steam, text, xbox,
};
use std::{collections::HashMap, fs, thread, time::Instant};

const XBOX_DEALS: &str = "https://www.xbox.com/en-US/games/browse/DynamicChannel.GameDeals?orderby=DiscountPercentage+desc";
const XBOX_WEEKEND: &str = "https://news.xbox.com/en-us/tag/free-play-days/feed/";
const GAMERPOWER: &str = "https://www.gamerpower.com/api/giveaways?type=game";

type Found = Result<(Vec<Offer>, Vec<Offer>), String>;

pub fn run(manual: bool) {
    let Some(_only) = sys::hold("Check", 0) else { return };
    if !manual {
        sys::be_gentle(true);
    }
    let began = Instant::now();
    let now = sys::now();
    let before = sys::load();
    let (mut found, told) = look(&before, now);
    for o in &mut found.now {
        o.title = text::tidy(&o.title);
    }
    find_pages(&mut found.now, &before);
    let art = pictures(&found.now, &before);
    let library = owned::read();

    let offset = sys::offset(now);
    let notices = sys::update(|s| {
        s.apply(found, &library, now);
        for i in s.items.iter_mut().filter(|i| i.art.is_none()) {
            i.art = art.get(&i.offer.id).cloned();
        }
        if manual {
            // The window is open and already shows them.
            s.items.iter_mut().filter(|i| i.told.is_none() && i.status == Status::New).for_each(|i| i.told = Some(now));
            vec![]
        } else {
            let next = schedule::next(&s.settings.times, now, offset);
            notify::plan(s, now, next)
        }
    });
    clear_old_pictures();
    sys::log(&format!("checked in {:.1}s: {}", began.elapsed().as_secs_f32(), told.join(", ")));
    sys::changed();
    speak(&notices, now, offset);
}

/// Asks all the stores at once and waits for the slowest.
fn look(before: &State, now: i64) -> (Checked, Vec<String>) {
    let on = |s: Store| !before.settings.off.contains(&s);
    let cc = sys::country();
    let cc = cc.as_str();
    let jobs: Vec<(Source, bool, Box<dyn Fn() -> Found + Send + Sync + '_>)> = vec![
        (
            Source::Epic,
            on(Store::Epic),
            Box::new(move || {
                let url = format!("https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country={cc}&allowCountries={cc}");
                epic::parse(&http::text(&url, None)?, now).map(|f| (f.now, f.soon))
            }),
        ),
        (Source::Steam, on(Store::Steam), Box::new(move || steam_offers(before, cc, now).map(|v| (v, vec![])))),
        (Source::Xbox, on(Store::Xbox), Box::new(|| xbox::parse_deals(&http::text(XBOX_DEALS, None)?).map(|v| (v, vec![])))),
        (Source::Weekend, on(Store::Xbox), Box::new(move || xbox::parse_weekend(&http::text(XBOX_WEEKEND, None)?, now).map(|v| (v, vec![])))),
        (
            Source::Gog,
            on(Store::Gog),
            Box::new(move || {
                let url = format!("https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack&countryCode={cc}&locale=en-US&currencyCode=USD");
                gog::parse(&http::text(&url, None)?).map(|v| (v, vec![]))
            }),
        ),
        (Source::Gamerpower, true, Box::new(move || gamerpower::parse(&http::text(GAMERPOWER, None)?, now).map(|v| (v, vec![])))),
    ];
    let answers: Vec<(Source, Found)> = thread::scope(|t| {
        let running: Vec<_> = jobs.iter().filter(|j| j.1).map(|(s, _, job)| (*s, t.spawn(job))).collect();
        running.into_iter().map(|(s, h)| (s, h.join().unwrap_or_else(|_| Err("something went wrong reading it".into())))).collect()
    });

    let (mut official, mut extra) = (vec![], vec![]);
    let mut c = Checked { now: vec![], soon: vec![], ok: vec![], failed: vec![] };
    let mut told = vec![];
    for (source, answer) in answers {
        let name = format!("{source:?}").to_lowercase();
        match answer {
            Ok((now, soon)) => {
                told.push(format!("{name} {}", now.len()));
                c.ok.push(source);
                if source == Source::Gamerpower { extra.extend(now) } else { official.extend(now) }
                c.soon.extend(soon);
            }
            Err(e) => {
                told.push(format!("{name} FAILED ({e})"));
                c.failed.push((source, e));
            }
        }
    }
    // GamerPower covers every store, so drop the ones that are switched off.
    extra.retain(|o: &Offer| on(o.store));
    c.now = state::merge(official, extra);
    (c, told)
}

/// Steam's search says what is free; two more pages say what it is and until when.
fn steam_offers(before: &State, cc: &str, now: i64) -> Result<Vec<Offer>, String> {
    let list = http::text(&format!("https://store.steampowered.com/search/results/?query&start=0&count=50&maxprice=free&specials=1&infinite=1&cc={cc}&l=english"), None)?;
    let offset = sys::offset(now);
    let hits = steam::parse_search(&list)?;
    Ok(hits
        .iter()
        .take(20)
        .map(|h| {
            // Already looked up last time.
            if let Some(i) = before.item(&format!("steam:{}", h.appid)).filter(|i| i.offer.end.is_some_and(|e| e > now)) {
                return i.offer.clone();
            }
            let details = http::text(&format!("https://store.steampowered.com/api/appdetails?appids={}&cc={cc}&l=english", h.appid), None).ok();
            let details = details.and_then(|d| steam::parse_details(&d, h.appid));
            let page = http::text(&format!("https://store.steampowered.com/app/{}/?cc={cc}&l=english", h.appid), Some(&format!("timezoneOffset={offset},0"))).unwrap_or_default();
            let mut o = h.to_offer(details.as_ref(), steam::parse_deadline(&page, now, offset));
            if details.is_none() && steam::page_is_dlc(&page) {
                o.kind = Kind::Dlc;
            }
            o
        })
        .collect())
}

/// GamerPower links to itself; find the store page behind each link.
fn find_pages(offers: &mut [Offer], before: &State) {
    for o in offers.iter_mut().filter(|o| o.source == Source::Gamerpower) {
        if let Some(i) = before.item(&o.id).filter(|i| !i.offer.url.contains("gamerpower.com")) {
            (o.url, o.app_url) = (i.offer.url.clone(), i.offer.app_url.clone());
            continue;
        }
        if let Some(page) = http::leads_to(&o.url).filter(|p| links::safe(p)) {
            o.app_url = links::epic_app_url(&page).or_else(|| {
                let app = page.strip_prefix("https://store.steampowered.com/app/")?.split('/').next()?;
                Some(format!("steam://store/{app}")).filter(|u| links::safe(u))
            });
            o.url = page;
        }
    }
}

fn file_name(id: &str, bytes: &[u8]) -> Option<String> {
    let kind = match bytes {
        [0xff, 0xd8, ..] => "jpg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'R', b'I', b'F', b'F', ..] => "webp",
        _ => return None,
    };
    let name: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(100).collect();
    Some(format!("{name}.{kind}"))
}

fn pictures(offers: &[Offer], before: &State) -> HashMap<String, String> {
    let have = |o: &Offer| before.items.iter().any(|i| i.offer.id == o.id && i.art.as_ref().is_some_and(|a| sys::art().join(a).exists()));
    offers
        .iter()
        .filter(|o| !have(o))
        .filter_map(|o| {
            let bytes = http::get(&links::art(o.image.as_deref()?), None).ok()?;
            let name = file_name(&o.id, &bytes)?;
            fs::write(sys::art().join(&name), bytes).ok()?;
            Some((o.id.clone(), name))
        })
        .collect()
}

fn clear_old_pictures() {
    let s = sys::load();
    let Ok(files) = fs::read_dir(sys::art()) else { return };
    for f in files.flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if !s.items.iter().any(|i| i.art.as_deref() == Some(&name)) {
            let _ = fs::remove_file(f.path());
        }
    }
}

/// The notification for the best game on the list, or a stand-in when there is none.
pub fn sample() {
    let s = sys::load();
    let now = sys::now();
    let offset = sys::offset(now);
    let live = |i: &&state::Item| i.offer.kind == Kind::Game && i.offer.end.is_none_or(|e| e > now) && matches!(i.status, Status::New | Status::Opened);
    let best = s.items.iter().filter(live).max_by(|a, b| a.offer.worth.partial_cmp(&b.offer.worth).unwrap_or(std::cmp::Ordering::Equal));
    let shown = match best {
        Some(i) => toast::one(i, &text::new_games(&[&i.offer], now, offset, sys::uses_24h())),
        None => toast::plain(&text::Message { title: "This is a Loot Scout notification".into(), body: "You'll see one like it when a game is free.".into() }),
    };
    match shown {
        Ok(()) => sys::log("showed a sample notification"),
        Err(e) => sys::log(&format!("sample notification failed: {e}")),
    }
}

fn speak(notices: &[Notice], now: i64, offset: i64) {
    let s = sys::load();
    let h24 = sys::uses_24h();
    for n in notices {
        let shown = match n {
            Notice::New(ids) => {
                let items: Vec<_> = ids.iter().filter_map(|id| s.item(id)).collect();
                let offers: Vec<&Offer> = items.iter().map(|i| &i.offer).collect();
                let m = text::new_games(&offers, now, offset, h24);
                match items[..] {
                    [] => continue,
                    [i] => toast::one(i, &m),
                    [first, ..] => toast::many(first, &m),
                }
            }
            Notice::LastChance(id) => s.item(id).map_or(Ok(()), |i| toast::one(i, &text::last_chance(&i.offer, now, offset, h24))),
            Notice::DidYouGet(id) => s.item(id).map_or(Ok(()), |i| toast::unsure(i, &text::did_you_get(&i.offer, now, offset, h24))),
        };
        match shown {
            Ok(()) => sys::log(&format!("told you: {n:?}")),
            Err(e) => sys::log(&format!("notification failed: {e}")),
        }
    }
    if !notices.is_empty() {
        // Windows drops a notification whose sender vanishes in the same instant.
        thread::sleep(std::time::Duration::from_millis(800));
    }
}
