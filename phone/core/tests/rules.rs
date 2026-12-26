//! What the phone server decides, checked against the same saved store pages as the PC app.
use scout_core::answer;
use serde_json::{json, Value};

const NOW: i64 = 1_798_182_000; // 2026-12-25 07:00 UTC, midnight in Denver
const DENVER: i64 = -7 * 3600;
const HOUR: i64 = 3600;

fn data(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn ask(q: Value) -> Value {
    serde_json::from_str(&answer(&q.to_string())).unwrap()
}
fn pages() -> Value {
    json!({
        "epic": data("epic_regular.json"), "steam": data("steam_search.json"), "xbox": data("xbox_deals.html"),
        "weekend": data("xbox_weekend.xml"), "gog": data("gog.json"), "gamerpower": data("gamerpower.json"),
    })
}
fn steam_pages() -> Value {
    json!({
        "222621": [data("steam_details_dlc.json"), data("steam_page.html").replace("%s", "Jan 4, 2027 @ 10:00am.")],
        "555001": [data("steam_details_game.json"), data("steam_page.html").replace("%s", "Jan 4, 2027 @ 10:00am.")],
        "844890": [null, ""],
    })
}
fn gather() -> Value {
    ask(json!({"do": "gather", "now": NOW, "pages": pages(), "steam_pages": steam_pages(), "leads": {}, "known": []}))
}
fn titles(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|o| o["title"].as_str().unwrap()).collect()
}
fn find<'a>(v: &'a Value, title: &str) -> &'a Value {
    v.as_array().unwrap().iter().find(|o| o["title"] == title).unwrap_or_else(|| panic!("{title} is missing from {:?}", titles(v)))
}

// ---- reading the stores ----

#[test]
fn it_says_which_extra_pages_a_check_needs() {
    let a = ask(json!({"do": "need", "now": NOW, "steam": data("steam_search.json"), "gamerpower": data("gamerpower.json"), "known": []}));
    assert_eq!(a["steam"], json!([844890, 222621, 555001]));
    assert_eq!(a["steam_cookie"], "timezoneOffset=-25200,0", "the clock Steam is asked to use");
    let links = a["links"].as_array().unwrap();
    assert!(!links.is_empty());
    assert!(links.iter().all(|l| l[0].as_str().unwrap().starts_with("gp:") && l[1].as_str().unwrap().starts_with("https://www.gamerpower.com/")), "{links:?}");
}

#[test]
fn a_steam_page_already_read_is_not_asked_for_again() {
    let known = gather()["now"].clone();
    let a = ask(json!({"do": "need", "now": NOW, "steam": data("steam_search.json"), "gamerpower": null, "known": known}));
    assert_eq!(a["steam"], json!([844890]), "the two with a known deadline are kept");
}

#[test]
fn every_store_ends_up_in_one_list() {
    let g = gather();
    assert_eq!(g["failed"], json!([]));
    let salt = find(&g["now"], "Salt & Iron");
    assert_eq!((salt["store"].as_str(), salt["end"].as_i64(), salt["kind"].as_str()), (Some("steam"), Some(1_799_082_000), Some("game")));
    assert_eq!(find(&g["now"], "Harbor Lights")["worth"], 19.99);
    assert!(g["now"].as_array().unwrap().iter().any(|o| o["source"] == "gamerpower"));
    assert!(g["now"].as_array().unwrap().iter().any(|o| o["source"] == "xbox"));
    assert!(g["now"].as_array().unwrap().iter().any(|o| o["source"] == "gog"));
}

#[test]
fn each_game_has_a_key_that_survives_a_change_of_source() {
    let g = gather();
    let k = find(&g["now"], "Salt & Iron")["key"].as_str().unwrap();
    assert_eq!(k, "steam:game:saltiron");
    let mut keys: Vec<_> = g["now"].as_array().unwrap().iter().map(|o| o["key"].as_str().unwrap()).collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n, "two entries share a key");
}

#[test]
fn a_steam_item_not_looked_up_yet_waits_for_the_next_run() {
    let mut p = steam_pages();
    p.as_object_mut().unwrap().remove("555001");
    let g = ask(json!({"do": "gather", "now": NOW, "pages": pages(), "steam_pages": p, "leads": {}, "known": []}));
    assert!(!titles(&g["now"]).contains(&"Salt & Iron"), "game or add-on is still unknown");
    assert_eq!(g["pending"], 1);
}

#[test]
fn a_store_that_is_down_is_named_and_the_others_still_count() {
    let mut p = pages();
    p["epic"] = Value::Null;
    p["xbox"] = json!("<html>nope</html>");
    let g = ask(json!({"do": "gather", "now": NOW, "pages": p, "steam_pages": steam_pages(), "leads": {}, "known": []}));
    let failed: Vec<_> = g["failed"].as_array().unwrap().iter().map(|f| f[0].as_str().unwrap()).collect();
    assert_eq!(failed, ["epic", "xbox"]);
    assert!(titles(&g["now"]).contains(&"Salt & Iron"));
}

#[test]
fn a_store_that_is_down_keeps_the_games_it_had() {
    let known = gather()["now"].clone();
    let mut p = pages();
    p["epic"] = Value::Null;
    let g = ask(json!({"do": "gather", "now": NOW + HOUR, "pages": p, "steam_pages": steam_pages(), "leads": {}, "known": known}));
    assert!(titles(&g["now"]).contains(&"Harbor Lights"));
    let later = ask(json!({"do": "gather", "now": NOW + 400 * 24 * HOUR, "pages": p, "steam_pages": steam_pages(), "leads": {}, "known": known}));
    assert!(!titles(&later["now"]).contains(&"Harbor Lights"), "but not once its time is up");
}

#[test]
fn a_gamerpower_link_becomes_the_store_page_behind_it_if_that_is_really_a_store() {
    let list = gather()["now"].clone();
    let gp = list.as_array().unwrap().iter().find(|o| o["source"] == "gamerpower").unwrap();
    let (id, title) = (gp["id"].as_str().unwrap(), gp["title"].as_str().unwrap());
    let with = |url: &str| ask(json!({"do": "gather", "now": NOW, "pages": pages(), "steam_pages": steam_pages(), "leads": {id: url}, "known": []}));
    assert_eq!(find(&with("https://www.gog.com/en/game/memoria")["now"], title)["url"], "https://www.gog.com/en/game/memoria");
    assert!(find(&with("https://evil.example/free")["now"], title)["url"].as_str().unwrap().starts_with("https://www.gamerpower.com/"));
}

// ---- deciding what to say ----

fn tell(list: &Value, memory: &Value, settings: Value, now: i64) -> Value {
    ask(json!({"do": "tell", "now": now, "offset": DENVER, "h24": false, "list": list, "settings": settings, "memory": memory}))
}
fn one(end: i64) -> Value {
    json!([{"id": "epic:p/x", "key": "epic:game:thelanternroad", "store": "epic", "source": "epic", "kind": "game", "title": "The Lantern Road", "url": "https://store.epicgames.com/en-US/p/x",
        "worth": 39.99, "worth_text": "$39.99", "end": end, "end_exact": true}])
}

#[test]
fn a_new_game_is_told_once_in_the_same_words_as_on_the_pc() {
    let a = tell(&one(NOW + 6 * 24 * HOUR), &json!({}), json!({}), NOW);
    let m = &a["messages"][0];
    assert_eq!(m["title"], "The Lantern Road is free on Epic Games");
    assert_eq!(m["body"], "Usually $39.99. Free until 12:00 AM on Thursday. Want to claim it?");
    assert_eq!((m["kind"].as_str(), &m["keys"]), (Some("new"), &json!(["epic:game:thelanternroad"])));
    assert_eq!(m["url"], "https://store.epicgames.com/en-US/p/x");
    let b = tell(&one(NOW + 6 * 24 * HOUR), &a["memory"], json!({}), NOW + 12 * HOUR);
    assert_eq!(b["messages"], json!([]));
}

#[test]
fn it_knows_when_this_phone_is_due_next() {
    let a = tell(&json!([]), &json!({}), json!({"times": [[9, 30], [19, 30]]}), NOW);
    assert_eq!(a["next"], NOW + 9 * HOUR + 1800);
}

#[test]
fn the_last_check_before_the_deadline_gives_a_last_call_and_only_one() {
    let end = NOW + 6 * HOUR;
    let a = tell(&one(end), &json!({"epic:game:thelanternroad": {"t": NOW - 24 * HOUR, "seen": NOW}}), json!({}), NOW);
    assert_eq!(a["messages"][0]["title"], "Last chance for The Lantern Road");
    assert_eq!(a["messages"][0]["kind"], "last");
    assert_eq!(tell(&one(end), &a["memory"], json!({}), NOW + HOUR)["messages"], json!([]));
    let off = tell(&one(end), &json!({"epic:game:thelanternroad": {"t": NOW - 24 * HOUR, "seen": NOW}}), json!({"last_chance": false}), NOW);
    assert_eq!(off["messages"], json!([]));
}

#[test]
fn claimed_and_skipped_games_are_left_alone_and_a_half_done_claim_is_asked_about() {
    let mem = |s: &str| json!({"epic:game:thelanternroad": {"t": NOW - 24 * HOUR, "s": s, "seen": NOW}});
    let end = NOW + 6 * HOUR;
    assert_eq!(tell(&one(end), &mem("claimed"), json!({}), NOW)["messages"], json!([]));
    assert_eq!(tell(&one(end), &mem("skipped"), json!({}), NOW)["messages"], json!([]));
    assert_eq!(tell(&one(end), &mem("opened"), json!({}), NOW)["messages"][0]["title"], "Did you get The Lantern Road?");
}

#[test]
fn stores_and_prices_this_phone_turned_off_stay_quiet() {
    let l = one(NOW + 6 * 24 * HOUR);
    assert_eq!(tell(&l, &json!({}), json!({"off": ["epic"]}), NOW)["messages"], json!([]));
    assert_eq!(tell(&l, &json!({}), json!({"min_worth": 50.0}), NOW)["messages"], json!([]));
}

#[test]
fn memory_of_a_game_is_kept_two_weeks_after_it_leaves_the_list_and_then_dropped() {
    let a = tell(&one(NOW + 6 * 24 * HOUR), &json!({}), json!({}), NOW);
    let b = tell(&json!([]), &a["memory"], json!({}), NOW + 13 * 24 * HOUR);
    assert!(b["memory"]["epic:game:thelanternroad"].is_object());
    let c = tell(&json!([]), &b["memory"], json!({}), NOW + 15 * 24 * HOUR);
    assert_eq!(c["memory"], json!({}));
}

#[test]
fn a_sample_shows_the_best_game_or_says_what_it_is() {
    let q = |list: Value| ask(json!({"do": "sample", "now": NOW, "offset": DENVER, "h24": true, "list": list, "settings": {}, "memory": {}}));
    assert_eq!(q(one(NOW + 24 * HOUR))["messages"][0]["title"], "The Lantern Road is free on Epic Games");
    assert_eq!(q(json!([]))["messages"][0]["title"], "This is a Loot Scout notification");
}

#[test]
fn nonsense_is_an_error_not_a_crash() {
    assert!(ask(json!({"do": "dance"}))["error"].is_string());
    let v: Value = serde_json::from_str(&answer("not json")).unwrap();
    assert!(v["error"].is_string());
}

// ---- joining ----

fn join(memory: Value, marks: Value, settings: Value, list: &Value, now: i64) -> Value {
    ask(json!({"do": "join", "now": now, "offset": DENVER, "list": list, "settings": settings, "marks": marks, "memory": memory}))
}
const ROAD: &str = "epic:game:thelanternroad";

#[test]
fn what_the_app_already_shows_is_not_announced_again() {
    let l = one(NOW + 6 * 24 * HOUR);
    let j = join(json!({}), json!({}), json!({}), &l, NOW);
    assert_eq!(j["next"], NOW + 9 * HOUR + 1800);
    assert_eq!(tell(&l, &j["memory"], json!({}), NOW + 10 * HOUR)["messages"], json!([]));
}

#[test]
fn the_last_call_still_comes_for_a_game_first_seen_in_the_app() {
    let end = NOW + 10 * HOUR;
    let j = join(json!({}), json!({}), json!({}), &one(end), NOW);
    let a = tell(&one(end), &j["memory"], json!({}), NOW + 9 * HOUR + 1800);
    assert_eq!(a["messages"][0]["title"], "Last chance for The Lantern Road");
}

#[test]
fn the_phones_own_answers_replace_what_the_server_had() {
    let l = one(NOW + 6 * HOUR);
    let before = json!({ROAD: {"t": NOW - 24 * HOUR, "seen": NOW, "s": "skipped"}});
    let j = join(before.clone(), json!({ROAD: "claimed"}), json!({}), &l, NOW);
    assert_eq!(j["memory"][ROAD]["s"], "claimed");
    assert_eq!(j["memory"][ROAD]["t"], NOW - 24 * HOUR, "when it was first told stays");
    let back = join(before, json!({}), json!({}), &l, NOW);
    assert_eq!(back["memory"][ROAD]["s"], Value::Null, "brought back");
}

#[test]
fn a_claimed_game_is_remembered_for_good() {
    let j = join(json!({}), json!({ROAD: "claimed"}), json!({}), &json!([]), NOW);
    let year = NOW + 365 * 24 * HOUR;
    let b = tell(&json!([]), &j["memory"], json!({}), year);
    assert_eq!(tell(&one(year + 6 * 24 * HOUR), &b["memory"], json!({}), year)["messages"], json!([]), "Epic gave it away again a year later");
}

#[test]
fn settings_from_a_phone_are_put_right_or_refused() {
    let j = join(json!({}), json!({}), json!({"times": [[25, 0], [19, 75]], "min_worth": -4, "off": ["gog", "gog"]}), &json!([]), NOW);
    assert_eq!(j["settings"]["times"], json!([[9, 30], [19, 30]]));
    assert_eq!(j["settings"]["min_worth"], 0.0);
    assert_eq!(j["settings"]["off"], json!(["gog"]));
    assert!(join(json!({}), json!({ROAD: "eaten"}), json!({}), &json!([]), NOW)["error"].is_string());
    assert!(join(json!({}), json!({}), json!({"off": ["nowhere"]}), &json!([]), NOW)["error"].is_string());
}

#[test]
fn one_phone_cannot_fill_the_server() {
    let marks: serde_json::Map<String, Value> = (0..5000).map(|n| (format!("epic:game:{n}"), json!("claimed"))).collect();
    let j = join(json!({}), Value::Object(marks), json!({}), &json!([]), NOW);
    assert_eq!(j["memory"].as_object().unwrap().len(), 1000);
    let j = join(json!({}), json!({"x".repeat(500): "claimed"}), json!({}), &json!([]), NOW);
    assert_eq!(j["memory"], json!({}));
}

// ---- odds and ends the server needs ----

#[test]
fn a_game_keeps_the_time_it_was_first_listed() {
    let first = gather()["now"].clone();
    assert_eq!(find(&first, "Salt & Iron")["since"], NOW);
    let g = ask(json!({"do": "gather", "now": NOW + 9 * HOUR, "pages": pages(), "steam_pages": steam_pages(), "leads": {}, "known": first}));
    assert_eq!(find(&g["now"], "Salt & Iron")["since"], NOW);
}

#[test]
fn a_notification_is_only_good_while_the_offer_is() {
    assert_eq!(tell(&one(NOW + 5 * HOUR), &json!({}), json!({}), NOW)["messages"][0]["until"], NOW + 5 * HOUR);
    assert_eq!(tell(&one(NOW + 9 * 24 * HOUR), &json!({}), json!({}), NOW)["messages"][0]["until"], NOW + 24 * HOUR, "a day at most");
}

#[test]
fn big_stores_come_first_when_following_links() {
    let a = ask(json!({"do": "need", "now": NOW, "steam": null, "gamerpower": data("gamerpower.json"), "known": []}));
    let small: Vec<bool> = {
        let g = gather();
        let list = g["now"].as_array().unwrap().clone();
        a["links"].as_array().unwrap().iter().filter_map(|l| list.iter().find(|o| o["id"] == l[0]).map(|o| o["store"] == "small")).collect()
    };
    assert!(small.contains(&true) && small.contains(&false), "the saved list has both");
    assert!(small.is_sorted(), "{small:?}");
}

#[test]
fn the_first_notification_names_the_times_as_the_phone_shows_them() {
    let q = |times: Value, h24: bool| ask(json!({"do": "hello", "h24": h24, "settings": {"times": times}}))["messages"][0].clone();
    assert_eq!(q(json!([[9, 30], [19, 30]]), false)["title"], "Notifications are on");
    assert_eq!(q(json!([[9, 30], [19, 30]]), false)["body"], "You'll hear at 9:30 AM or 7:30 PM when a new game is free.");
    assert_eq!(q(json!([[21, 0], [7, 5]]), true)["body"], "You'll hear at 7:05 or 21:00 when a new game is free.");
    assert_eq!(q(json!([[8, 0], [8, 0]]), true)["body"], "You'll hear at 8:00 when a new game is free.");
}

#[test]
fn a_free_weekend_is_not_something_to_claim() {
    let mut l = one(NOW + 3 * 24 * HOUR);
    l[0]["kind"] = json!("weekend");
    let a = tell(&l, &json!({}), json!({"weekends": true}), NOW);
    assert_eq!(a["messages"][0]["kind"], "weekend");
    assert_eq!(a["messages"][0]["title"], "The Lantern Road is free to play for a few days");
}
