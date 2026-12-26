//! What is worth interrupting someone for.
use super::{
    model::Kind,
    state::{Item, Settings, State, Status},
};

#[derive(Debug, PartialEq, Clone)]
pub enum Notice {
    New(Vec<String>),
    LastChance(String),
    DidYouGet(String),
}

/// No point announcing something that ends before anyone could act on it.
const TOO_LATE: i64 = 15 * 60;
/// A reminder right after the first mention is nagging.
const GAP: i64 = 3 * 3600;

/// Does the user want to hear about this one?
pub fn wanted(i: &Item, s: &Settings) -> bool {
    let kind = match i.offer.kind {
        Kind::Game => true,
        Kind::Dlc => s.dlc,
        Kind::Weekend => s.weekends,
    };
    kind && !s.off.contains(&i.offer.store) && (!i.offer.gamepass || s.gamepass) && i.offer.worth.is_none_or(|w| w >= s.min_worth)
}

/// Decides what to say now and records that it was said.
pub fn plan(state: &mut State, now: i64, next_check: i64) -> Vec<Notice> {
    let State { settings, items, .. } = state;
    let mut out = vec![];
    let mut fresh: Vec<&mut Item> = vec![];
    for i in items.iter_mut().filter(|i| wanted(i, settings)) {
        let left = i.offer.end.map_or(i64::MAX, |e| e - now);
        if left < TOO_LATE {
            continue;
        }
        match (i.status, i.told) {
            (Status::New, None) => fresh.push(i),
            (Status::New | Status::Opened, Some(told)) if settings.last_chance && !i.reminded && i.offer.end_exact && now - told >= GAP && left <= next_check - now => {
                i.reminded = true;
                let id = i.offer.id.clone();
                out.push(if i.status == Status::New { Notice::LastChance(id) } else { Notice::DidYouGet(id) });
            }
            _ => {}
        }
    }
    if !fresh.is_empty() {
        fresh.sort_by(|a, b| b.offer.worth.partial_cmp(&a.offer.worth).unwrap_or(std::cmp::Ordering::Equal));
        fresh.iter_mut().for_each(|i| i.told = Some(now));
        out.insert(0, Notice::New(fresh.iter().map(|i| i.offer.id.clone()).collect()));
    }
    out
}

/// How many games are free, wanted and not dealt with yet.
pub fn waiting(state: &State, now: i64) -> usize {
    state.items.iter().filter(|i| i.status == Status::New && i.offer.kind != Kind::Weekend && wanted(i, &state.settings) && i.offer.end.is_none_or(|e| e > now)).count()
}
