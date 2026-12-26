use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    #[default]
    Epic,
    Steam,
    Xbox,
    Gog,
    /// Ubisoft Connect, EA and Battle.net. They rarely give games away, so they share a switch.
    Ubisoft,
    Playstation,
    /// itch.io, IndieGala and the like.
    Small,
}

impl Store {
    pub const ALL: [Store; 7] = [Store::Epic, Store::Steam, Store::Xbox, Store::Gog, Store::Ubisoft, Store::Playstation, Store::Small];

    pub fn name(self) -> &'static str {
        match self {
            Store::Epic => "Epic Games",
            Store::Steam => "Steam",
            Store::Xbox => "Xbox",
            Store::Gog => "GOG",
            Store::Ubisoft => "Ubisoft",
            Store::Playstation => "PlayStation",
            Store::Small => "a smaller store",
        }
    }
}

/// Where an offer was read. One store can be down while the others answer.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Epic,
    Steam,
    Xbox,
    /// Xbox Wire's weekly "Free Play Days" post.
    Weekend,
    Gog,
    /// GamerPower.com, which fills in the stores that have no list of their own.
    Gamerpower,
}

impl Source {
    pub const ALL: [Source; 6] = [Source::Epic, Source::Steam, Source::Xbox, Source::Weekend, Source::Gog, Source::Gamerpower];
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Free to keep.
    #[default]
    Game,
    /// An add-on, useless without the game it belongs to.
    Dlc,
    /// Free to play for a few days, not to keep.
    Weekend,
}

/// One free thing, as a store describes it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Offer {
    pub id: String,
    pub store: Store,
    /// Shop name when `store` alone is too vague ("itch.io", "Battle.net").
    pub shop: Option<String>,
    pub title: String,
    /// The store's web page for it.
    pub url: String,
    /// The same page inside the store's own app.
    pub app_url: Option<String>,
    pub image: Option<String>,
    pub worth: Option<f64>,
    pub worth_text: Option<String>,
    pub start: Option<i64>,
    pub end: Option<i64>,
    /// False when only the day is known, not the hour.
    pub end_exact: bool,
    pub kind: Kind,
    pub gamepass: bool,
    pub source: Source,
}

impl Offer {
    pub fn shop_name(&self) -> &str {
        self.shop.as_deref().unwrap_or(self.store.name())
    }
}
