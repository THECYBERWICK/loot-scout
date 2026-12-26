//! What the app does with the offers: merge, remember, decide when to look and when to speak.
use loot_scout::model::*;
use loot_scout::notify::Notice;
use loot_scout::state::{Checked, State, Status};
use loot_scout::library::Library;
use loot_scout::*;

const NOW: i64 = 1_798_182_000; // 2026-12-25 07:00 UTC, midnight in Denver
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
const DENVER: i64 = -7 * HOUR;

fn offer(id: &str, store: Store, title: &str) -> Offer {
    let source = match (id.starts_with("gp:"), store) {
        (true, _) => Source::Gamerpower,
        (_, Store::Steam) => Source::Steam,
        (_, Store::Xbox) => Source::Xbox,
        _ => Source::Epic,
    };
    let url = match id.strip_prefix("steam:") {
        Some(app) => format!("https://store.steampowered.com/app/{app}/"),
        None => format!("https://store.epicgames.com/en-US/p/{}", title.to_lowercase()),
    };
    Offer { id: id.into(), store, source, title: title.into(), url, ..Offer::default() }
}
fn official() -> Offer {
    Offer { end: Some(NOW + 9 * HOUR), end_exact: true, ..offer("epic:sea", Store::Epic, "Sea of Stars: Sunset Edition") }
}
fn all_ok(now: Vec<Offer>) -> Checked {
    Checked { now, soon: vec![], ok: Source::ALL.to_vec(), failed: vec![] }
}
fn state_with(offers: Vec<Offer>) -> State {
    let mut s = State::default();
    s.apply(all_ok(offers), &Library::default(), NOW);
    s
}

// ---- merging two sources ----

#[test]
fn the_same_game_from_two_sources_is_one_entry_with_the_best_of_both() {
    let gp = Offer { worth: Some(34.99), worth_text: Some("$34.99".into()), end: Some(NOW + 17 * HOUR), ..offer("gp:3908", Store::Epic, "Sea of Stars - Sunset Edition") };
    let v = state::merge(vec![official()], vec![gp]);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].id, "epic:sea");
    assert_eq!(v[0].end, Some(NOW + 9 * HOUR), "the store's own deadline wins");
    assert_eq!(v[0].worth, Some(34.99), "the missing price is filled in");
    assert_eq!(v[0].source, Source::Epic);
}

#[test]
fn trademark_signs_and_punctuation_do_not_make_two_games() {
    let a = offer("steam:1", Store::Steam, "Train Sim World® 7: Metrolink");
    let b = offer("gp:1", Store::Steam, "Train Sim World 7 Metrolink");
    assert_eq!(state::merge(vec![a], vec![b]).len(), 1);
}

#[test]
fn the_same_title_on_two_stores_stays_two_entries() {
    let a = offer("steam:1", Store::Steam, "Harbor Lights");
    let b = offer("gp:1", Store::Epic, "Harbor Lights");
    assert_eq!(state::merge(vec![a], vec![b]).len(), 2);
}

// ---- remembering ----

#[test]
fn a_game_you_already_own_on_steam_is_not_new() {
    let mut s = State::default();
    let mut lib = Library::default();
    lib.apps.insert(555001);
    s.apply(all_ok(vec![offer("steam:555001", Store::Steam, "Salt & Iron")]), &lib, NOW);
    assert_eq!(s.items[0].status, Status::Owned);
}

#[test]
fn an_offer_that_ended_leaves_the_list_but_a_claimed_one_stays() {
    let mut s = state_with(vec![official(), Offer { end: Some(NOW + HOUR), ..offer("epic:b", Store::Epic, "B") }]);
    s.set_status("epic:sea", Status::Claimed, NOW + 60);
    s.apply(all_ok(vec![]), &Library::default(), NOW + DAY);
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].status, Status::Claimed);
}

#[test]
fn a_store_that_did_not_answer_keeps_its_games() {
    let mut s = state_with(vec![official()]);
    s.apply(Checked { now: vec![], soon: vec![], ok: vec![Source::Steam], failed: vec![(Source::Epic, "timed out".into())] }, &Library::default(), NOW + HOUR);
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.failed.len(), 1);
}

#[test]
fn a_store_that_answered_without_the_game_drops_it() {
    let mut s = state_with(vec![official()]);
    s.apply(all_ok(vec![]), &Library::default(), NOW + HOUR);
    assert!(s.items.is_empty());
}

#[test]
fn when_epic_is_down_the_other_listing_of_the_same_game_is_not_a_second_entry() {
    let mut s = state_with(vec![official()]);
    s.set_status("epic:sea", Status::Skipped, NOW);
    let gp = offer("gp:3908", Store::Epic, "Sea of Stars: Sunset Edition");
    s.apply(Checked { now: vec![gp], soon: vec![], ok: vec![Source::Gamerpower], failed: vec![(Source::Epic, "x".into())] }, &Library::default(), NOW + HOUR);
    assert_eq!(s.items.len(), 1);
    assert_eq!((s.items[0].offer.id.as_str(), s.items[0].status), ("epic:sea", Status::Skipped));
    assert!(s.items[0].offer.end_exact, "Epic's own deadline is kept");
}

#[test]
fn a_game_first_seen_elsewhere_keeps_your_answer_when_the_store_lists_it() {
    let mut s = state_with(vec![offer("gp:3908", Store::Epic, "Sea of Stars: Sunset Edition")]);
    s.set_status("gp:3908", Status::Skipped, NOW);
    s.apply(all_ok(vec![official()]), &Library::default(), NOW + HOUR);
    assert_eq!(s.items.len(), 1);
    assert_eq!((s.items[0].offer.id.as_str(), s.items[0].status), ("epic:sea", Status::Skipped));
}

#[test]
fn a_game_that_drops_off_a_list_for_one_check_is_not_announced_twice() {
    let game = Offer { end: Some(NOW + 9 * DAY), ..official() };
    let mut s = state_with(vec![game.clone()]);
    assert_eq!(notify::plan(&mut s, NOW, NOW + 10 * HOUR).len(), 1);
    s.apply(all_ok(vec![]), &Library::default(), NOW + 10 * HOUR);
    assert!(s.items.is_empty());
    s.apply(all_ok(vec![game]), &Library::default(), NOW + 20 * HOUR);
    assert!(notify::plan(&mut s, NOW + 20 * HOUR, NOW + 30 * HOUR).is_empty());
}

#[test]
fn a_claim_you_never_confirmed_is_kept_so_the_app_can_ask() {
    let mut s = state_with(vec![official()]);
    s.set_status("epic:sea", Status::Opened, NOW);
    s.apply(all_ok(vec![]), &Library::default(), NOW + 2 * DAY);
    assert_eq!(s.items[0].status, Status::Opened);
}

#[test]
fn checking_with_no_internet_counts_as_a_failure_and_a_good_check_clears_it() {
    let mut s = State::default();
    let down = || Checked { now: vec![], soon: vec![], ok: vec![], failed: vec![(Source::Epic, "offline".into())] };
    s.apply(down(), &Library::default(), NOW);
    s.apply(down(), &Library::default(), NOW + 300);
    assert_eq!((s.fails, s.last_ok, s.last_try), (2, 0, NOW + 300));
    s.apply(all_ok(vec![]), &Library::default(), NOW + 900);
    assert_eq!((s.fails, s.last_ok), (0, NOW + 900));
}

#[test]
fn skipping_sticks_when_the_store_lists_the_game_again() {
    let mut s = state_with(vec![official()]);
    s.set_status("epic:sea", Status::Skipped, NOW);
    s.apply(all_ok(vec![official()]), &Library::default(), NOW + HOUR);
    assert_eq!(s.items[0].status, Status::Skipped);
}

#[test]
fn a_steam_claim_confirms_itself_once_steam_lists_the_game() {
    let mut s = state_with(vec![offer("steam:555001", Store::Steam, "Salt & Iron")]);
    s.set_status("steam:555001", Status::Opened, NOW);
    let mut lib = Library::default();
    lib.apps.insert(555001);
    s.apply(all_ok(vec![]), &lib, NOW + HOUR);
    assert_eq!(s.items[0].status, Status::Claimed);
}

fn epic_library(title: &str, since: i64) -> Library {
    let mut lib = Library::default();
    lib.add_epic(title, since);
    lib
}

#[test]
fn an_epic_game_you_had_before_is_owned_and_not_announced() {
    let mut s = State::default();
    s.apply(all_ok(vec![official()]), &epic_library("Sea of Stars: Sunset Edition", NOW - 90 * DAY), NOW);
    assert_eq!(s.items[0].status, Status::Owned);
    assert!(notify::plan(&mut s, NOW, NOW + 10 * HOUR).is_empty());
}

#[test]
fn an_epic_claim_is_noticed_without_being_told() {
    let mut s = state_with(vec![official()]);
    s.set_status("epic:sea", Status::Opened, NOW + 10);
    assert!(!s.settle(&Library::default(), NOW + 20), "nothing in the library yet");
    assert!(s.settle(&epic_library("Sea of Stars: Sunset Edition", NOW + 40), NOW + 45));
    assert_eq!((s.items[0].status, s.items[0].changed), (Status::Claimed, NOW + 40));
    assert!(!s.settle(&epic_library("Sea of Stars: Sunset Edition", NOW + 40), NOW + 60), "nothing left to change");
}

#[test]
fn claiming_on_epics_own_page_counts_as_claimed_too() {
    let mut s = state_with(vec![official()]);
    assert!(s.settle(&epic_library("Sea of Stars: Sunset Edition", NOW + 300), NOW + 400));
    assert_eq!(s.items[0].status, Status::Claimed);
}

#[test]
fn owning_a_game_on_epic_says_nothing_about_steam() {
    let mut s = state_with(vec![offer("steam:7", Store::Steam, "Harbor Lights")]);
    assert!(!s.settle(&epic_library("Harbor Lights", NOW - DAY), NOW));
    assert_eq!(s.items[0].status, Status::New);
}

#[test]
fn state_survives_a_round_trip_and_a_file_from_an_older_version() {
    let s = state_with(vec![official()]);
    let back = State::from_json(&s.to_json()).unwrap();
    assert_eq!(back.items[0].offer.title, "Sea of Stars: Sunset Edition");
    let old = State::from_json(r#"{"items":[],"unknown_field":1}"#).unwrap();
    assert_eq!(old.settings.times, [(9, 30), (19, 30)]);
    assert!(State::from_json("{broken").is_err());
}

// ---- speaking up ----

#[test]
fn a_new_game_is_announced_once() {
    let mut s = state_with(vec![official()]);
    let next = NOW + 9 * HOUR + 1800;
    let first = notify::plan(&mut s, NOW, next);
    assert_eq!(first, [Notice::New(vec!["epic:sea".into()])]);
    assert!(notify::plan(&mut s, NOW + 60, next + DAY).is_empty());
}

#[test]
fn stores_dlc_and_weekends_you_turned_off_stay_quiet() {
    let mut s = state_with(vec![
        Offer { kind: Kind::Dlc, ..offer("steam:1", Store::Steam, "Pack") },
        Offer { kind: Kind::Weekend, ..offer("xbox:1", Store::Xbox, "Trial") },
        offer("gp:2", Store::Small, "Tiny Game"),
    ]);
    assert!(notify::plan(&mut s, NOW, NOW + 12 * HOUR).is_empty());
    s.settings.dlc = true;
    assert_eq!(notify::plan(&mut s, NOW, NOW + 12 * HOUR), [Notice::New(vec!["steam:1".into()])]);
}

#[test]
fn the_last_check_before_a_deadline_gives_one_reminder() {
    let mut s = state_with(vec![Offer { end: Some(NOW + 20 * HOUR), end_exact: true, ..official() }]);
    notify::plan(&mut s, NOW, NOW + 10 * HOUR);
    let evening = NOW + 10 * HOUR;
    assert_eq!(notify::plan(&mut s, evening, NOW + 24 * HOUR), [Notice::LastChance("epic:sea".into())]);
    assert!(notify::plan(&mut s, evening + 60, NOW + 24 * HOUR).is_empty(), "only once");
}

#[test]
fn no_reminder_while_another_check_comes_before_the_deadline() {
    let mut s = state_with(vec![Offer { end: Some(NOW + 3 * DAY), end_exact: true, ..official() }]);
    notify::plan(&mut s, NOW, NOW + 10 * HOUR);
    assert!(notify::plan(&mut s, NOW + 10 * HOUR, NOW + 24 * HOUR).is_empty());
}

#[test]
fn a_claim_left_half_done_is_asked_about_and_a_finished_one_is_not() {
    let ends = Offer { end: Some(NOW + 20 * HOUR), end_exact: true, ..official() };
    let mut s = state_with(vec![ends.clone()]);
    notify::plan(&mut s, NOW, NOW + 10 * HOUR);
    s.set_status("epic:sea", Status::Opened, NOW + 60);
    assert_eq!(notify::plan(&mut s.clone(), NOW + 10 * HOUR, NOW + 24 * HOUR), [Notice::DidYouGet("epic:sea".into())]);
    s.set_status("epic:sea", Status::Claimed, NOW + 120);
    assert!(notify::plan(&mut s, NOW + 10 * HOUR, NOW + 24 * HOUR).is_empty());
}

#[test]
fn nothing_is_announced_minutes_before_it_ends() {
    let mut s = state_with(vec![Offer { end: Some(NOW + 300), end_exact: true, ..official() }]);
    assert!(notify::plan(&mut s, NOW, NOW + 10 * HOUR).is_empty());
}

// ---- when to look ----

#[test]
fn the_next_check_is_the_next_time_on_the_clock() {
    let times = [(9, 30), (19, 30)];
    assert_eq!(schedule::next(&times, NOW, DENVER), NOW + 9 * HOUR + 1800);
    let noon = NOW + 12 * HOUR;
    assert_eq!(schedule::next(&times, noon, DENVER), NOW + 19 * HOUR + 1800);
    let late = NOW + 20 * HOUR;
    assert_eq!(schedule::next(&times, late, DENVER), NOW + DAY + 9 * HOUR + 1800);
}

#[test]
fn a_check_missed_while_the_pc_was_off_is_due_straight_away() {
    let times = [(9, 30), (19, 30)];
    let noon = NOW + 12 * HOUR;
    assert!(schedule::due(&times, NOW, noon, DENVER), "last looked at midnight, 9:30 came and went");
    assert!(!schedule::due(&times, NOW + 10 * HOUR, noon, DENVER), "already looked at 10:00");
    assert!(schedule::due(&times, 0, noon, DENVER), "never looked");
}

#[test]
fn retries_back_off_and_stop_growing_at_an_hour() {
    let v: Vec<_> = (1..7).map(schedule::retry_after).collect();
    assert_eq!(v, [300, 900, 1800, 3600, 3600, 3600]);
}

// ---- what gets opened ----

#[test]
fn only_store_links_can_ever_be_opened() {
    for good in [
        "https://store.epicgames.com/en-US/p/sea-of-stars-sunset-edition-c9cf97",
        "https://store.steampowered.com/app/555001/",
        "https://www.xbox.com/en-US/games/store/drift-kings/9KEEPFREE001",
        "https://www.gog.com/en/game/clockwork_moor",
        "https://www.gamerpower.com/open/bunnyhop-epic-games-giveaway",
        "https://store.ubisoft.com/us/game?id=1",
        "steam://store/555001",
        "com.epicgames.launcher://store/p/bunnyhop-a179fb",
        "ms-windows-store://pdp/?ProductId=9KEEPFREE002",
    ] {
        assert!(links::safe(good), "{good}");
    }
    for bad in [
        "http://store.epicgames.com/p/x",
        "https://store.epicgames.com.evil.example/p/x",
        "https://evil.example/store.epicgames.com",
        "https://store.epicgames.com@evil.example/",
        "steam://run/555001",
        "steam://store/1//-applaunch",
        "com.epicgames.launcher://apps/Fortnite?action=launch",
        "ms-windows-store://pdp/?ProductId=A&x=y z",
        "file:///C:/Windows/System32/calc.exe",
        "C:\\Windows\\System32\\calc.exe",
        "https://store.epicgames.com/p/x\" --flag",
        "",
    ] {
        assert!(!links::safe(bad), "{bad}");
    }
}

#[test]
fn a_claim_opens_the_stores_app_when_there_is_one() {
    let o = Offer { app_url: Some("steam://store/5".into()), url: "https://store.steampowered.com/app/5/".into(), ..offer("steam:5", Store::Steam, "X") };
    assert_eq!(links::target(&o, true), "steam://store/5");
    assert_eq!(links::target(&o, false), "https://store.steampowered.com/app/5/");
    let web = Offer { app_url: None, ..o };
    assert_eq!(links::target(&web, true), "https://store.steampowered.com/app/5/");
}

#[test]
fn an_epic_page_found_through_gamerpower_can_open_in_the_launcher() {
    assert_eq!(links::epic_app_url("https://store.epicgames.com/p/bunnyhop-a179fb").as_deref(), Some("com.epicgames.launcher://store/p/bunnyhop-a179fb"));
    assert_eq!(links::epic_app_url("https://store.epicgames.com/en-US/p/bunnyhop-a179fb?lang=en-US").as_deref(), Some("com.epicgames.launcher://store/p/bunnyhop-a179fb"));
    assert_eq!(links::epic_app_url("https://store.epicgames.com/en-US/free-games"), None);
    assert_eq!(links::epic_app_url("https://evil.example/p/x"), None);
}

#[test]
fn art_is_asked_for_at_the_size_it_is_shown() {
    assert_eq!(links::art("https://cdn1.epicgames.com/a/b.jpg"), "https://cdn1.epicgames.com/a/b.jpg?w=854&h=480&resize=1&quality=medium");
    assert_eq!(links::art("https://store-images.s-microsoft.com/image/apps.1?w=400&h=600"), "https://store-images.s-microsoft.com/image/apps.1?w=854");
    assert_eq!(links::art("https://www.gamerpower.com/offers/1b/6b.jpg"), "https://www.gamerpower.com/offers/1b/6b.jpg");
}

// ---- wording ----

#[test]
fn deadlines_read_like_a_person_wrote_them() {
    let f = |end: i64, exact: bool| text::until(end, NOW, DENVER, exact, false);
    assert_eq!(f(NOW + 9 * HOUR, true), "until 9:00 AM today");
    assert_eq!(f(NOW + 33 * HOUR, true), "until 9:00 AM tomorrow");
    assert_eq!(f(NOW + 3 * DAY + 15 * HOUR, true), "until 3:00 PM on Monday");
    assert_eq!(f(NOW + 10 * DAY + 10 * HOUR, true), "until January 4");
    assert_eq!(f(NOW + 6 * DAY + 17 * HOUR, false), "until Thursday");
    assert_eq!(text::until(NOW + 15 * HOUR, NOW, DENVER, true, true), "until 15:00 today");
}

#[test]
fn the_message_for_one_game_asks_the_question() {
    let o = Offer { worth_text: Some("$34.99".into()), ..official() };
    let m = text::new_games(&[&o], NOW, DENVER, false);
    assert_eq!(m.title, "Sea of Stars: Sunset Edition is free on Epic Games");
    assert_eq!(m.body, "Usually $34.99. Free until 9:00 AM today. Want to claim it?");
}

#[test]
fn reminders_and_free_weekends_have_their_own_words() {
    let o = official();
    let m = text::last_chance(&o, NOW, DENVER, false);
    assert_eq!((m.title.as_str(), m.body.as_str()), ("Last chance for Sea of Stars: Sunset Edition", "Free on Epic Games until 9:00 AM today. Want to claim it?"));
    let m = text::did_you_get(&o, NOW, DENVER, false);
    assert_eq!((m.title.as_str(), m.body.as_str()), ("Did you get Sea of Stars: Sunset Edition?", "It's free on Epic Games until 9:00 AM today."));
    let w = Offer { kind: Kind::Weekend, end: Some(NOW + 3 * DAY), ..offer("xbox:1", Store::Xbox, "Orbit Yard") };
    let m = text::new_games(&[&w], NOW, DENVER, false);
    assert_eq!((m.title.as_str(), m.body.as_str()), ("Orbit Yard is free to play for a few days", "On Xbox until Monday. This one is a trial, not to keep."));
}

#[test]
fn titles_are_shown_without_trademark_marks() {
    assert_eq!(text::tidy("Call of Duty®: Modern Warfare® 4"), "Call of Duty: Modern Warfare 4");
    assert_eq!(text::tidy("  Train Sim World®  7 "), "Train Sim World 7");
    assert_eq!(text::tidy("The Witcher 3: Wild Hunt"), "The Witcher 3: Wild Hunt");
}

#[test]
fn prices_are_read_in_dollar_and_euro_styles() {
    assert_eq!(text::money("$24.20"), Some(24.20));
    assert_eq!(text::money("1.234,56€"), Some(1234.56));
    assert_eq!(text::money("¥1,980"), Some(1980.0));
    assert_eq!(text::money("N/A"), None);
}

#[test]
fn the_message_for_several_games_names_them() {
    let v: Vec<_> = ["A", "B", "C", "D", "E"].iter().map(|t| offer(t, Store::Epic, t)).collect();
    let r: Vec<_> = v.iter().collect();
    assert_eq!(text::new_games(&r[..2], NOW, DENVER, false).title, "2 games are free right now");
    assert_eq!(text::new_games(&r[..2], NOW, DENVER, false).body, "A and B. Want to claim them?");
    assert_eq!(text::new_games(&r, NOW, DENVER, false).body, "A, B, C and 2 more. Want to claim them?");
}

#[test]
fn the_chest_is_open_only_while_something_is_waiting() {
    let mut s = state_with(vec![official(), Offer { kind: Kind::Dlc, ..offer("steam:1", Store::Steam, "Pack") }]);
    assert_eq!(notify::waiting(&s, NOW), 1, "hidden add-ons don't count");
    s.set_status("epic:sea", Status::Opened, NOW);
    assert_eq!(notify::waiting(&s, NOW), 0);
    s.set_status("epic:sea", Status::New, NOW);
    assert_eq!(notify::waiting(&s, NOW + DAY), 0, "it ended at 9:00");
}
