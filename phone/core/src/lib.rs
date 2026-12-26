//! Loot Scout's rules for the phone server: a question in JSON, an answer in JSON.
//! The rules themselves are the PC app's, so both find the same games and say the
//! same things about them.
use loot_scout::{
    epic, gamerpower, gog,
    library::key,
    links,
    model::{Kind, Offer, Source, Store},
    notify::{self, Notice},
    schedule,
    state::{merge, Item, Settings, State, Status},
    steam, text, xbox,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Steam writes its deadlines on the visitor's clock, which a cookie tells it. The server
/// is nowhere in particular, so it always says it is seven hours behind UTC.
const STEAM_CLOCK: i64 = -7 * 3600;
const DAY: i64 = 86_400;
const FORGET_AFTER: i64 = 14 * DAY;
/// Room for years of claims from one phone, and no more.
const MARKS: usize = 1000;
const KEY: usize = 200;

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Question {
    /// Which more pages does this check need?
    Need { now: i64, steam: Option<String>, gamerpower: Option<String>, #[serde(default)] known: Vec<Listed> },
    /// Turn what the stores sent into one list.
    Gather {
        now: i64,
        pages: HashMap<String, Option<String>>,
        /// By app number: the details service's answer, and the store page.
        #[serde(default)]
        steam_pages: HashMap<String, (Option<String>, String)>,
        /// Where GamerPower's links lead.
        #[serde(default)]
        leads: HashMap<String, String>,
        #[serde(default)]
        known: Vec<Listed>,
    },
    /// A phone opened the app: take over its settings and answers.
    Join { now: i64, offset: i64, list: Vec<Listed>, settings: Settings, marks: BTreeMap<String, Status>, memory: Memory },
    /// The first notification, which says when to expect the others.
    Hello { h24: bool, settings: Settings },
    /// What should this phone hear now?
    Tell(Phone),
    Sample(Phone),
}

#[derive(Deserialize)]
struct Phone {
    now: i64,
    offset: i64,
    h24: bool,
    list: Vec<Listed>,
    settings: Settings,
    memory: Memory,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Listed {
    #[serde(flatten)]
    offer: Offer,
    /// Names the game itself, whichever source listed it.
    key: String,
    art: Option<String>,
    /// When it was first on this list.
    since: i64,
}

/// What one phone has been told, and what its owner did about it.
type Memory = BTreeMap<String, Mark>;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Mark {
    /// When a notification first mentioned it. 0 is never.
    #[serde(skip_serializing_if = "is_zero")]
    t: i64,
    /// The last call has gone out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    r: bool,
    #[serde(skip_serializing_if = "is_new")]
    s: Status,
    /// When it was last on the list.
    seen: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}
fn is_new(s: &Status) -> bool {
    *s == Status::New
}

#[derive(Serialize)]
struct Message {
    kind: &'static str,
    title: String,
    body: String,
    keys: Vec<String>,
    /// The store page, when it is about one game.
    url: Option<String>,
    art: Option<String>,
    /// Not worth delivering after this.
    until: i64,
}

fn name<T: Serialize>(x: T) -> String {
    serde_json::to_value(x).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

fn listed(mut offer: Offer) -> Listed {
    offer.title = text::tidy(&offer.title);
    let key = format!("{}:{}:{}", name(offer.store), name(offer.kind), key(&offer.title));
    Listed { art: offer.image.as_deref().filter(|i| i.starts_with("https://")).map(links::art), key, offer, since: 0 }
}

pub fn answer(question: &str) -> String {
    let said = serde_json::from_str::<Question>(question).map_err(|e| e.to_string()).map(|q| match q {
        Question::Need { now, steam, gamerpower, known } => need(now, steam, gamerpower, &known),
        Question::Gather { now, pages, steam_pages, leads, known } => gather(now, &pages, &steam_pages, &leads, known),
        Question::Join { now, offset, list, settings, marks, memory } => join(now, offset, &list, settings, marks, memory),
        Question::Hello { h24, settings } => hello(h24, settings),
        Question::Tell(p) => tell(p),
        Question::Sample(p) => sample(p),
    });
    said.unwrap_or_else(|e| serde_json::json!({ "error": e })).to_string()
}

/// A Steam item whose deadline is known and still ahead needs no second look.
fn settled<'a>(known: &'a [Listed], appid: u32, now: i64) -> Option<&'a Listed> {
    let id = format!("steam:{appid}");
    known.iter().find(|k| k.offer.id == id && k.offer.end.is_some_and(|e| e > now))
}

fn need(now: i64, steam_page: Option<String>, gamerpower_page: Option<String>, known: &[Listed]) -> serde_json::Value {
    let apps: Vec<u32> = steam_page.and_then(|p| steam::parse_search(&p).ok()).unwrap_or_default().iter().map(|h| h.appid).filter(|&a| settled(known, a, now).is_none()).collect();
    let mut extra = gamerpower_page.and_then(|p| gamerpower::parse(&p, now).ok()).unwrap_or_default();
    // There may not be time for all of them, and most people have the small stores off.
    extra.sort_by_key(|o| o.store == Store::Small);
    let links: Vec<(String, String)> = extra.into_iter().filter(|o| links::safe(&o.url)).map(|o| (o.id, o.url)).collect();
    serde_json::json!({ "steam": apps, "steam_cookie": format!("timezoneOffset={STEAM_CLOCK},0"), "links": links })
}

fn gather(now: i64, pages: &HashMap<String, Option<String>>, steam_pages: &HashMap<String, (Option<String>, String)>, leads: &HashMap<String, String>, known: Vec<Listed>) -> serde_json::Value {
    let (mut official, mut extra, mut soon) = (vec![], vec![], vec![]);
    let (mut ok, mut failed) = (vec![], vec![]);
    let mut pending = 0;
    for source in Source::ALL {
        let page = pages.get(&name(source)).and_then(|p| p.as_deref()).ok_or_else(|| "it didn't answer".to_string());
        let found: Result<Vec<Offer>, String> = page.and_then(|p| match source {
            Source::Epic => epic::parse(p, now).map(|f| {
                soon = f.soon;
                f.now
            }),
            Source::Steam => steam::parse_search(p).map(|hits| {
                hits.iter()
                    .filter_map(|h| {
                        if let Some(k) = settled(&known, h.appid, now) {
                            return Some(k.offer.clone());
                        }
                        let Some((details, page)) = steam_pages.get(&h.appid.to_string()) else {
                            pending += 1;
                            return None;
                        };
                        let details = details.as_deref().and_then(|d| steam::parse_details(d, h.appid));
                        let mut o = h.to_offer(details.as_ref(), steam::parse_deadline(page, now, STEAM_CLOCK));
                        if details.is_none() && steam::page_is_dlc(page) {
                            o.kind = Kind::Dlc;
                        }
                        Some(o)
                    })
                    .collect()
            }),
            Source::Xbox => xbox::parse_deals(p),
            Source::Weekend => xbox::parse_weekend(p, now),
            Source::Gog => gog::parse(p),
            Source::Gamerpower => gamerpower::parse(p, now),
        });
        match found {
            Ok(v) => {
                ok.push(source);
                if source == Source::Gamerpower { extra = v } else { official.extend(v) }
            }
            Err(why) => failed.push((source, why)),
        }
    }
    for o in &mut extra {
        if let Some(page) = leads.get(&o.id).filter(|p| links::safe(p)) {
            o.url = page.clone();
        }
    }
    let mut list: Vec<Listed> = merge(official, extra).into_iter().filter(|o| links::safe(&o.url)).map(listed).collect();
    for l in &mut list {
        l.since = known.iter().find(|k| k.key == l.key).map_or(now, |k| k.since);
    }
    // A store that didn't answer keeps what it had, until each offer's time is up.
    for k in known {
        let live = k.offer.end.is_none_or(|e| e > now);
        if live && !ok.contains(&k.offer.source) && !list.iter().any(|l| l.key == k.key) {
            list.push(k);
        }
    }
    let mut seen = std::collections::HashSet::new();
    list.retain(|l| seen.insert(l.key.clone()));
    serde_json::json!({ "now": list, "soon": soon.into_iter().map(listed).collect::<Vec<_>>(), "ok": ok, "failed": failed, "pending": pending })
}

fn join(now: i64, offset: i64, list: &[Listed], mut settings: Settings, marks: BTreeMap<String, Status>, mut memory: Memory) -> serde_json::Value {
    if settings.times.iter().any(|&(h, m)| h > 23 || m > 59) {
        settings.times = Settings::default().times;
    }
    settings.min_worth = settings.min_worth.max(0.0);
    let mut seen = std::collections::HashSet::new();
    settings.off.retain(|s| seen.insert(*s));

    // The phone knows best what its owner did.
    memory.values_mut().for_each(|m| m.s = Status::New);
    for (key, status) in marks.into_iter().filter(|(k, _)| k.len() <= KEY).take(MARKS) {
        memory.entry(key).or_insert(Mark { seen: now, ..Mark::default() }).s = status;
    }
    // The app is open and already shows these.
    for l in list {
        let m = memory.entry(l.key.clone()).or_default();
        m.seen = now;
        if m.t == 0 {
            m.t = now;
        }
    }
    let next = schedule::next(&settings.times, now, offset);
    serde_json::json!({ "settings": settings, "memory": memory, "next": next })
}

/// The PC app's state, rebuilt for one phone from the shared list and what it remembers.
fn state_of(p: &Phone) -> State {
    let items = p.list.iter().map(|l| {
        let m = p.memory.get(&l.key).cloned().unwrap_or_default();
        Item { offer: l.offer.clone(), status: m.s, told: Some(m.t).filter(|&t| t > 0), reminded: m.r, first_seen: p.now, changed: p.now, art: l.art.clone() }
    });
    State { settings: p.settings.clone(), items: items.collect(), ..State::default() }
}

fn tell(mut p: Phone) -> serde_json::Value {
    let next = schedule::next(&p.settings.times, p.now, p.offset);
    let mut state = state_of(&p);
    let notices = notify::plan(&mut state, p.now, next);

    for (l, i) in p.list.iter().zip(&state.items) {
        if let Some(m) = p.memory.get_mut(&l.key) {
            (m.t, m.r, m.seen) = (i.told.unwrap_or(0), i.reminded, p.now);
        } else if let Some(told) = i.told {
            p.memory.insert(l.key.clone(), Mark { t: told, r: i.reminded, s: i.status, seen: p.now });
        }
    }
    // Stores give the same game away again, and a claimed one is no news.
    p.memory.retain(|_, m| p.now - m.seen < FORGET_AFTER || m.s == Status::Claimed);

    let get = |id: &str| p.list.iter().find(|l| l.offer.id == id);
    let messages: Vec<Message> = notices
        .iter()
        .filter_map(|n| {
            let (kind, about) = match n {
                Notice::New(ids) => {
                    let about: Vec<_> = ids.iter().filter_map(|id| get(id)).collect();
                    (if about.iter().all(|l| l.offer.kind == Kind::Weekend) { "weekend" } else { "new" }, about)
                }
                Notice::LastChance(id) => ("last", vec![get(id)?]),
                Notice::DidYouGet(id) => ("did", vec![get(id)?]),
            };
            let first = &about.first()?.offer;
            let m = match n {
                Notice::New(_) => text::new_games(&about.iter().map(|l| &l.offer).collect::<Vec<_>>(), p.now, p.offset, p.h24),
                Notice::LastChance(_) => text::last_chance(first, p.now, p.offset, p.h24),
                Notice::DidYouGet(_) => text::did_you_get(first, p.now, p.offset, p.h24),
            };
            Some(message(kind, m, &about, p.now))
        })
        .collect();
    serde_json::json!({ "messages": messages, "memory": p.memory, "next": next, "waiting": notify::waiting(&state, p.now) })
}

fn message(kind: &'static str, m: text::Message, about: &[&Listed], now: i64) -> Message {
    let last_end = about.iter().map(|l| l.offer.end.unwrap_or(i64::MAX)).max();
    Message {
        until: last_end.unwrap_or(i64::MAX).min(now + DAY),
        kind,
        title: m.title,
        body: m.body,
        keys: about.iter().map(|l| l.key.clone()).collect(),
        url: if let [l] = about { Some(l.offer.url.clone()) } else { None },
        art: about.first().and_then(|l| l.art.clone()),
    }
}

fn hello(h24: bool, mut settings: Settings) -> serde_json::Value {
    settings.times.sort();
    let [a, b] = settings.times.map(|(h, m)| text::clock(h.into(), m.into(), h24));
    let at = if a == b { a } else { format!("{a} or {b}") };
    serde_json::json!({ "messages": [message("hello", text::Message { title: "Notifications are on".into(), body: format!("You'll hear at {at} when a new game is free.") }, &[], 0)] })
}

/// The best game on the list as it would be announced, or a stand-in when there is none.
fn sample(p: Phone) -> serde_json::Value {
    let state = state_of(&p);
    let live = |i: &&Item| i.offer.kind == Kind::Game && i.offer.store != Store::Small && i.offer.end.is_none_or(|e| e > p.now) && matches!(i.status, Status::New | Status::Opened);
    let best = state.items.iter().filter(live).max_by(|a, b| a.offer.worth.partial_cmp(&b.offer.worth).unwrap_or(std::cmp::Ordering::Equal));
    let m = match best.and_then(|b| p.list.iter().find(|l| l.offer.id == b.offer.id)) {
        Some(l) => message("new", text::new_games(&[&l.offer], p.now, p.offset, p.h24), &[l], p.now),
        None => message("sample", text::Message { title: "This is a Loot Scout notification".into(), body: "You'll see one like it when a game is free.".into() }, &[], p.now),
    };
    serde_json::json!({ "messages": [m] })
}

// ---- the door into WebAssembly ----

/// Room for a question of this many bytes.
#[no_mangle]
pub extern "C" fn room(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// Takes the question written into `room` and gives back the answer: its length in
/// four bytes, then its text. Hand it to `done` after reading it.
///
/// # Safety
/// `at` and `len` must be exactly what one call to `room` was given and returned.
#[no_mangle]
pub unsafe extern "C" fn ask(at: *mut u8, len: usize) -> *const u8 {
    let question = Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len));
    let said = answer(&String::from_utf8_lossy(&question));
    let mut out = (said.len() as u32).to_le_bytes().to_vec();
    out.extend(said.into_bytes());
    Box::leak(out.into_boxed_slice()).as_ptr()
}

/// Gives back the memory of an answer.
///
/// # Safety
/// `at` must come from `ask`, and only once.
#[no_mangle]
pub unsafe extern "C" fn done(at: *mut u8) {
    let len = u32::from_le_bytes(*(at as *const [u8; 4])) as usize + 4;
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)));
}
