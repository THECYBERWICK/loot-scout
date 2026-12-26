//! What the app remembers between checks. Saved as one small JSON file.
use super::{
    library::{key, Library},
    model::*,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    New,
    /// The store page was opened, and nobody has said yet whether the claim went through.
    Opened,
    Claimed,
    Skipped,
    /// Already in the library before the offer was found.
    Owned,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Item {
    #[serde(flatten)]
    pub offer: Offer,
    pub status: Status,
    pub first_seen: i64,
    /// When the status last changed.
    pub changed: i64,
    /// When a notification first mentioned it.
    pub told: Option<i64>,
    pub reminded: bool,
    /// File name of the saved picture.
    pub art: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub off: Vec<Store>,
    /// Hour and minute of the two daily checks.
    pub times: [(u8, u8); 2],
    pub dlc: bool,
    /// Notify about free weekends too. They are always listed.
    pub weekends: bool,
    pub gamepass: bool,
    pub last_chance: bool,
    pub autostart: bool,
    /// Open claims in the store's own app rather than the browser.
    pub use_apps: bool,
    pub min_worth: f64,
}

impl Default for Settings {
    fn default() -> Self {
        // Epic changes its free game at 9:00 AM Denver time all year, so 9:30 catches it fresh.
        Settings { off: vec![Store::Small], times: [(9, 30), (19, 30)], dlc: false, weekends: false, gamepass: false, last_chance: true, autostart: true, use_apps: true, min_worth: 0.0 }
    }
}

/// Just enough about an offer that vanished to know it if it comes back.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Trace {
    pub store: Store,
    pub key: String,
    pub status: Status,
    pub told: Option<i64>,
    pub left: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct State {
    pub settings: Settings,
    pub items: Vec<Item>,
    pub soon: Vec<Offer>,
    pub traces: Vec<Trace>,
    pub last_ok: i64,
    pub last_try: i64,
    pub fails: u32,
    pub failed: Vec<(Source, String)>,
    /// The one-time "how this works" note has been dismissed.
    pub welcomed: bool,
}

/// The result of one look at every store.
pub struct Checked {
    pub now: Vec<Offer>,
    pub soon: Vec<Offer>,
    pub ok: Vec<Source>,
    pub failed: Vec<(Source, String)>,
}

const FORGET_AFTER: i64 = 14 * 86_400;

fn same(a: &Offer, b: &Offer) -> bool {
    a.id == b.id || (a.store == b.store && a.kind == b.kind && key(&a.title) == key(&b.title))
}

/// Since when the user has had this, if they do. Steam doesn't say when, so that is 0.
fn owned_since(lib: &Library, o: &Offer) -> Option<i64> {
    match o.store {
        Store::Steam => o.url.strip_prefix("https://store.steampowered.com/app/")?.split('/').next()?.parse().ok().filter(|&app| lib.owns_app(app)).map(|_| 0),
        Store::Epic => lib.epic_since(&o.title),
        _ => None,
    }
}

/// One entry per game: the store's own listing wins, the other fills its gaps.
pub fn merge(official: Vec<Offer>, extra: Vec<Offer>) -> Vec<Offer> {
    let mut all = official;
    for e in extra {
        match all.iter_mut().find(|o| same(o, &e)) {
            Some(o) => {
                if o.worth.is_none() {
                    (o.worth, o.worth_text) = (e.worth, e.worth_text);
                }
                o.image = o.image.take().or(e.image);
                if o.end.is_none() {
                    (o.end, o.end_exact) = (e.end, e.end_exact);
                }
            }
            None => all.push(e),
        }
    }
    all
}

impl State {
    pub fn from_json(s: &str) -> Result<State, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.offer.id == id)
    }

    pub fn set_status(&mut self, id: &str, status: Status, now: i64) -> bool {
        let Some(i) = self.items.iter_mut().find(|i| i.offer.id == id) else { return false };
        (i.status, i.changed) = (status, now);
        true
    }

    /// Marks what has turned up in the user's libraries. True if anything changed.
    pub fn settle(&mut self, lib: &Library, now: i64) -> bool {
        let mut any = false;
        for i in self.items.iter_mut().filter(|i| matches!(i.status, Status::New | Status::Opened)) {
            let Some(since) = owned_since(lib, &i.offer) else { continue };
            // Added after we first listed it: that was a claim, wherever it was made.
            i.status = if i.status == Status::Opened || since >= i.first_seen { Status::Claimed } else { Status::Owned };
            i.changed = if since > 0 { since.max(i.first_seen) } else { now };
            any = true;
        }
        any
    }

    pub fn apply(&mut self, c: Checked, lib: &Library, now: i64) {
        self.last_try = now;
        self.failed = c.failed;
        if c.ok.is_empty() {
            self.fails += 1;
            return;
        }
        (self.last_ok, self.fails) = (now, 0);

        for o in &c.now {
            match self.items.iter_mut().find(|i| same(&i.offer, o)) {
                Some(i) => {
                    // A second-hand listing never replaces the store's own.
                    if o.source != Source::Gamerpower || i.offer.source == Source::Gamerpower {
                        i.offer = o.clone();
                    }
                }
                None => {
                    let past = self.traces.iter().find(|t| t.store == o.store && t.key == key(&o.title));
                    self.items.push(Item {
                        offer: o.clone(),
                        status: past.map_or(Status::New, |t| t.status),
                        told: past.and_then(|t| t.told),
                        first_seen: now,
                        changed: now,
                        ..Item::default()
                    });
                }
            }
        }
        self.settle(lib, now);

        let (keep, gone): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items).into_iter().partition(|i| {
            let settled = matches!(i.status, Status::Claimed | Status::Opened);
            let ended = i.offer.end.is_some_and(|e| e <= now);
            let listed = c.now.iter().any(|o| same(o, &i.offer)) || !c.ok.contains(&i.offer.source);
            settled || (!ended && listed)
        });
        self.items = keep;
        self.traces.retain(|t| now - t.left < FORGET_AFTER);
        for i in gone {
            let k = key(&i.offer.title);
            self.traces.retain(|t| !(t.store == i.offer.store && t.key == k));
            self.traces.push(Trace { store: i.offer.store, key: k, status: i.status, told: i.told, left: now });
        }
        if c.ok.contains(&Source::Epic) {
            self.soon = c.soon;
        }
        self.soon.retain(|o| o.start.is_some_and(|s| s > now));
    }
}
