//! Each store's real page or feed, saved on 2026-12-24, read back into offers.
use loot_scout::library::Library;
use loot_scout::model::{Kind, Store};
use loot_scout::*;

const NOW: i64 = 1_798_182_000; // 2026-12-25 07:00 UTC, midnight in Denver
const DENVER: i64 = -7 * 3600;

fn data(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

// ---- time ----

#[test]
fn reads_every_date_format_the_stores_use() {
    assert_eq!(time::iso("2026-12-25T16:00:00.000Z"), Some(1_798_214_400));
    assert_eq!(time::sql("2026-12-31 23:59:00"), Some(1_798_761_540));
    assert_eq!(time::rfc2822("Thu, 17 Dec 2026 16:00:00 +0000"), Some(1_797_523_200));
    assert_eq!(time::us_slash("01/02/2027 09:59:59"), Some(1_798_883_999));
}

#[test]
fn bad_dates_are_none_rather_than_a_wrong_day() {
    assert_eq!(time::iso("soon"), None);
    assert_eq!(time::sql("N/A"), None);
    assert_eq!(time::iso("2026-13-45T00:00:00Z"), None);
    assert_eq!(time::us_slash(""), None);
}

// ---- Epic ----

#[test]
fn epic_holiday_feed_gives_the_live_game_with_its_real_page() {
    let f = epic::parse(&data("epic_holiday.json"), NOW).unwrap();
    assert_eq!(f.now.len(), 1);
    let g = &f.now[0];
    assert_eq!(g.title, "Sea of Stars: Sunset Edition");
    assert_eq!(g.store, Store::Epic);
    assert_eq!(g.kind, Kind::Game);
    assert_eq!(g.url, "https://store.epicgames.com/en-US/p/sea-of-stars-sunset-edition-c9cf97");
    assert_eq!(g.app_url.as_deref(), Some("com.epicgames.launcher://store/p/sea-of-stars-sunset-edition-c9cf97"));
    assert_eq!(g.end, Some(1_798_214_400));
    assert!(g.end_exact);
    assert_eq!(g.worth, None, "Epic hides the usual price of its holiday games");
    assert!(g.image.as_deref().unwrap().contains("sea-of-stars-sunset-edition-e1dt5.jpg"), "wide art, not the tall box");
}

#[test]
fn epic_mystery_game_is_listed_as_coming_up() {
    let f = epic::parse(&data("epic_holiday.json"), NOW).unwrap();
    assert_eq!(f.soon.len(), 1);
    assert_eq!(f.soon[0].title, "Mystery game");
    assert_eq!(f.soon[0].start, Some(1_798_214_400));
}

#[test]
fn epic_offer_past_its_window_is_not_free_any_more() {
    let f = epic::parse(&data("epic_holiday.json"), 1_798_214_400).unwrap();
    assert!(f.now.is_empty());
}

#[test]
fn epic_regular_week_keeps_only_offers_that_cost_nothing() {
    let f = epic::parse(&data("epic_regular.json"), NOW).unwrap();
    let t: Vec<_> = f.now.iter().map(|o| o.title.as_str()).collect();
    assert_eq!(t, ["Harbor Lights", "Old Style Slug", "Harbor Lights: Lantern Pack", "Bundle Of Things"]);
}

#[test]
fn epic_product_page_comes_from_whichever_field_epic_filled_in() {
    let f = epic::parse(&data("epic_regular.json"), NOW).unwrap();
    let url = |i: usize| f.now[i].url.as_str();
    assert_eq!(url(0), "https://store.epicgames.com/en-US/p/harbor-lights-1a2b3c");
    assert_eq!(url(1), "https://store.epicgames.com/en-US/p/old-style");
    assert_eq!(url(2), "https://store.epicgames.com/en-US/p/harbor-lights-lantern-9z");
    assert_eq!(url(3), "https://store.epicgames.com/en-US/bundles/things-bundle");
}

#[test]
fn epic_usual_price_and_add_ons_are_recognised() {
    let f = epic::parse(&data("epic_regular.json"), NOW).unwrap();
    assert_eq!(f.now[0].worth, Some(19.99));
    assert_eq!(f.now[0].worth_text.as_deref(), Some("$19.99"));
    assert_eq!(f.now[2].kind, Kind::Dlc);
}

#[test]
fn a_page_that_is_not_the_epic_feed_is_an_error_not_zero_games() {
    assert!(epic::parse("<html>Just a moment</html>", NOW).is_err());
    assert!(epic::parse("{\"data\":{}}", NOW).is_err());
}

#[test]
fn epic_library_lists_what_is_owned_and_since_when() {
    let mut lib = Library::default();
    assert!(epic::parse_library(&data("epic_library.json"), &mut lib));
    assert_eq!(lib.epic_since("Sea of Stars: Sunset Edition"), Some(1_798_135_200));
    assert_eq!(lib.epic_since("HARBOR LIGHTS™"), Some(1_722_513_600));
    assert_eq!(lib.epic_since("Was Refunded"), None);
    assert_eq!(lib.epic_since("Bunnyhop"), None);
}

#[test]
fn an_epic_library_file_in_a_new_format_is_ignored() {
    let mut lib = Library::default();
    assert!(!epic::parse_library("{\"schemaVersion\":9}", &mut lib));
    assert!(!epic::parse_library("not json", &mut lib));
    assert_eq!(lib.epic_since("Harbor Lights"), None);
}

// ---- Steam ----

#[test]
fn steam_search_keeps_only_100_percent_off() {
    let hits = steam::parse_search(&data("steam_search.json")).unwrap();
    let ids: Vec<_> = hits.iter().map(|h| h.appid).collect();
    assert_eq!(ids, [844890, 222621, 555001], "24010 is only 80% off");
    assert_eq!(hits[2].title, "Salt & Iron", "HTML entities are decoded");
    assert_eq!(hits[1].worth_text.as_deref(), Some("$6.99"));
}

#[test]
fn steam_search_with_nothing_free_is_an_empty_list() {
    let hits = steam::parse_search(r#"{"success":1,"results_html":"\n<!-- List Items -->\n","total_count":0,"start":0}"#).unwrap();
    assert!(hits.is_empty());
}

#[test]
fn steam_error_page_is_an_error() {
    assert!(steam::parse_search("<html>Error</html>").is_err());
    assert!(steam::parse_search(r#"{"success":2}"#).is_err());
}

#[test]
fn steam_details_tell_games_from_dlc() {
    let d = steam::parse_details(&data("steam_details_dlc.json"), 222621).unwrap();
    assert_eq!(d.kind, Kind::Dlc);
    let g = steam::parse_details(&data("steam_details_game.json"), 555001).unwrap();
    assert_eq!(g.kind, Kind::Game);
    assert_eq!(g.title, "Salt & Iron");
    assert_eq!(g.worth, Some(14.99));
    assert_eq!(g.free_package, Some(700001));
    assert!(g.image.unwrap().ends_with("header.jpg?t=1796406978"));
}

#[test]
fn steam_page_gives_the_free_to_keep_deadline() {
    let page = data("steam_page.html");
    let end = |s: &str| steam::parse_deadline(&page.replace("%s", s), NOW, DENVER);
    assert_eq!(end("Jan 4, 2027 @ 10:00am."), Some(1_799_082_000));
    assert_eq!(end("Dec 28 @ 9:00am."), Some(1_798_473_600));
    assert_eq!(end("28 Dec @ 9:00am."), Some(1_798_473_600));
    assert_eq!(end("4 Jan, 2027 @ 10:00am."), Some(1_799_082_000));
}

#[test]
fn steam_deadline_without_a_year_rolls_into_january() {
    let page = data("steam_page.html").replace("%s", "Jan 3 @ 9:00am.");
    assert_eq!(steam::parse_deadline(&page, NOW, DENVER), Some(1_798_992_000));
}

#[test]
fn steam_page_without_a_deadline_gives_none() {
    assert_eq!(steam::parse_deadline("<html></html>", NOW, DENVER), None);
}

#[test]
fn steam_offer_opens_in_the_steam_app() {
    let hits = steam::parse_search(&data("steam_search.json")).unwrap();
    let o = hits[2].to_offer(steam::parse_details(&data("steam_details_game.json"), 555001).as_ref(), Some(5));
    assert_eq!(o.id, "steam:555001");
    assert_eq!(o.url, "https://store.steampowered.com/app/555001/");
    assert_eq!(o.app_url.as_deref(), Some("steam://store/555001"));
    assert_eq!(o.end, Some(5));
}

/// Steam's own list of what this account owns, built by hand in its binary format.
fn package_file(entries: &[(u32, &[u32])]) -> Vec<u8> {
    let mut b = vec![];
    b.extend(0x0656_5528u32.to_le_bytes());
    b.extend(1u32.to_le_bytes());
    for (id, apps) in entries {
        b.extend(id.to_le_bytes());
        b.extend([7u8; 20]);
        b.extend(99u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.push(0);
        b.extend(id.to_string().as_bytes());
        b.push(0);
        b.push(2);
        b.extend(b"packageid\0");
        b.extend(id.to_le_bytes());
        b.push(0);
        b.extend(b"extended\0");
        b.push(1);
        b.extend(b"note\0hello\0");
        b.push(8);
        b.push(0);
        b.extend(b"appids\0");
        for (i, a) in apps.iter().enumerate() {
            b.push(2);
            b.extend(i.to_string().as_bytes());
            b.push(0);
            b.extend(a.to_le_bytes());
        }
        b.push(8); // appids
        b.push(8); // package
        b.push(8); // file entry
    }
    b.extend(u32::MAX.to_le_bytes());
    b
}

#[test]
fn steam_library_lists_apps_and_packages_owned() {
    let lib = steam::parse_library(&package_file(&[(0, &[5, 440]), (55820, &[222621, 24010]), (700001, &[555001])])).unwrap();
    assert!(lib.owns_app(222621) && lib.owns_app(555001));
    assert!(lib.owns_package(700001));
    assert!(!lib.owns_app(440), "package 0 is Steam itself, given to everyone");
    assert!(!lib.owns_app(844890));
}

#[test]
fn a_cut_off_steam_library_file_is_ignored_rather_than_half_read() {
    let mut b = package_file(&[(55820, &[222621])]);
    b.truncate(b.len() - 12);
    assert!(steam::parse_library(&b).is_none());
    assert!(steam::parse_library(b"nope").is_none());
}

// ---- Xbox ----

#[test]
fn xbox_deals_keep_only_games_that_went_from_paid_to_zero() {
    let v = xbox::parse_deals(&data("xbox_deals.html")).unwrap();
    let ids: Vec<_> = v.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["xbox:9KEEPFREE001", "xbox:9KEEPFREE002", "xbox:9PASSONLY003"]);
    assert_eq!(v[0].worth, Some(24.99));
    assert_eq!(v[0].end, Some(1_798_883_999));
    assert_eq!(v[0].url, "https://www.xbox.com/en-US/games/store/drift-kings-anniversary/9KEEPFREE001");
    assert!(v[0].image.as_deref().unwrap().starts_with("https://store-images.s-microsoft.com/image/9KEEPFREE001.hero"));
}

#[test]
fn xbox_pc_games_open_in_the_store_app_and_console_games_on_the_web() {
    let v = xbox::parse_deals(&data("xbox_deals.html")).unwrap();
    assert_eq!(v[0].app_url, None);
    assert_eq!(v[1].app_url.as_deref(), Some("ms-windows-store://pdp/?ProductId=9KEEPFREE002"));
}

#[test]
fn xbox_game_pass_only_offers_are_marked() {
    let v = xbox::parse_deals(&data("xbox_deals.html")).unwrap();
    assert!(!v[0].gamepass);
    assert!(v[2].gamepass);
}

#[test]
fn xbox_page_that_changed_shape_is_an_error() {
    assert!(xbox::parse_deals("<html>hello</html>").is_err());
}

#[test]
fn xbox_free_weekend_lists_games_and_who_can_play_them() {
    let friday = 1_797_624_000;
    let v = xbox::parse_weekend(&data("xbox_weekend.xml"), friday).unwrap();
    let t: Vec<_> = v.iter().map(|o| (o.title.as_str(), o.gamepass)).collect();
    assert_eq!(
        t,
        [
            ("Call of Duty®: Modern Warfare® 4", false),
            ("Bloodstained: Ritual of the Night", false),
            ("ARK: Survival Ascended", true),
            ("Thomas & Friends™: Wonders of Sodor", true),
        ]
    );
    assert!(v.iter().all(|o| o.kind == Kind::Weekend && o.store == Store::Xbox));
    assert_eq!(v[0].id, "xbox:9P36PB4N42GW:1797523200", "a later weekend counts as new");
    assert_eq!(v[0].end, Some(1_797_839_940), "Sunday 11:59 PM Pacific");
    assert_eq!(v[0].image.as_deref(), Some("https://store-images.s-microsoft.com/image/apps.4715.cod?w=400&h=600"));
}

#[test]
fn xbox_free_weekend_that_is_over_is_gone() {
    assert!(xbox::parse_weekend(&data("xbox_weekend.xml"), NOW).unwrap().is_empty());
}

// ---- GOG ----

#[test]
fn gog_keeps_only_paid_games_now_at_zero() {
    let v = gog::parse(&data("gog.json")).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].title, "Clockwork Moor");
    assert_eq!(v[0].worth, Some(14.99));
    assert_eq!(v[0].url, "https://www.gog.com/en/game/clockwork_moor");
}

// ---- GamerPower ----

#[test]
fn gamerpower_titles_are_cleaned_and_matched_to_a_store() {
    let v = gamerpower::parse(&data("gamerpower.json"), NOW).unwrap();
    let t: Vec<_> = v.iter().map(|o| (o.title.as_str(), o.store)).collect();
    assert_eq!(
        t,
        [
            ("Sea of Stars: Sunset Edition", Store::Epic),
            ("Bunnyhop", Store::Epic),
            ("Will Glow the Wisp", Store::Small),
            ("Mysterious House", Store::Small),
            ("Assassin's Creed Tide", Store::Ubisoft),
            ("Forge Racer", Store::Xbox),
        ]
    );
}

#[test]
fn gamerpower_skips_mobile_only_key_hunts_dlc_and_finished_offers() {
    let v = gamerpower::parse(&data("gamerpower.json"), NOW).unwrap();
    for gone in ["Calico", "Dwarven Realms", "Some Skin Pack", "Already Over"] {
        assert!(!v.iter().any(|o| o.title.contains(gone)), "{gone} should be left out");
    }
}

#[test]
fn gamerpower_deadlines_are_marked_as_day_only() {
    let v = gamerpower::parse(&data("gamerpower.json"), NOW).unwrap();
    assert_eq!(v[1].end, Some(1_798_761_540));
    assert!(!v[1].end_exact);
    assert_eq!(v[5].end, None);
    assert_eq!(v[2].shop.as_deref(), Some("itch.io"));
}

#[test]
fn gamerpower_offers_know_when_they_began() {
    let v = gamerpower::parse(&data("gamerpower.json"), NOW).unwrap();
    assert_eq!(v[1].start, time::sql("2026-12-24 11:13:22"));
}

#[test]
fn steam_page_alone_can_tell_dlc_from_a_game() {
    assert!(steam::page_is_dlc(r#"<div class="game_area_bubble game_area_dlc_bubble "><div class="content"><h1>Downloadable Content</h1>"#));
    assert!(!steam::page_is_dlc(&data("steam_page.html")));
}
