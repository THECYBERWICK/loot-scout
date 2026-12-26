//! Taking the user to a claim, and remembering what they said about it.
use super::{sys, toast, ui};
use loot_scout::{links, state::Status};

/// Opens the game's store page, in the store's own app when it is installed.
pub fn open(id: &str, mark: bool) -> bool {
    let state = sys::load();
    let Some(i) = state.item(id) else { return false };
    let app = state.settings.use_apps && i.offer.app_url.as_deref().is_some_and(sys::has_app_for);
    let went = sys::open(&links::target(&i.offer, app));
    if went && mark {
        set(id, Status::Opened);
    }
    went
}

pub fn set(id: &str, status: Status) {
    let now = sys::now();
    if sys::update(|s| s.set_status(id, status, now)) {
        toast::clear(id);
        sys::changed();
    }
}

/// `lootscout:claim?id=epic%3Ap%2Fsea-of-stars`, from a button on a notification.
pub fn from_link(link: &str) {
    let rest = link.trim_start_matches("lootscout:").trim_start_matches('/');
    let (what, id) = rest.split_once("?id=").unwrap_or((rest, ""));
    let id = decode(id);
    match what.trim_end_matches('/') {
        "claim" => {
            if !open(&id, true) {
                ui::open(false);
            }
        }
        "got" => set(&id, Status::Claimed),
        _ => ui::open(false),
    }
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
