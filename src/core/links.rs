//! What the app is allowed to open. Addresses come from the internet, so anything
//! that is not plainly a store page is refused.
use super::model::Offer;

const HOSTS: [&str; 22] = [
    "store.epicgames.com",
    "www.epicgames.com",
    "store.steampowered.com",
    "www.xbox.com",
    "apps.microsoft.com",
    "www.microsoft.com",
    "www.gog.com",
    "www.gamerpower.com",
    "store.ubisoft.com",
    "www.ubisoft.com",
    "register.ubisoft.com",
    "free.ubisoft.com",
    "www.ea.com",
    "us.shop.battle.net",
    "shop.battle.net",
    "store.playstation.com",
    "www.playstation.com",
    "www.indiegala.com",
    "freebies.indiegala.com",
    "store.onstove.com",
    "itch.io",
    "news.xbox.com",
];

fn plain(s: &str, extra: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// Host and the rest of an https address.
pub fn split(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some((&rest[..end], &rest[end..]))
}

pub fn safe(url: &str) -> bool {
    if let Some(app) = url.strip_prefix("steam://store/") {
        return app.len() <= 10 && !app.is_empty() && app.bytes().all(|b| b.is_ascii_digit());
    }
    if let Some(page) = url.strip_prefix("com.epicgames.launcher://store/") {
        return plain(page, "-_/");
    }
    if let Some(id) = url.strip_prefix("ms-windows-store://pdp/?ProductId=") {
        return plain(id, "");
    }
    split(url).is_some_and(|(host, path)| {
        (HOSTS.contains(&host) || host.strip_suffix(".itch.io").is_some_and(|h| plain(h, "-"))) && (path.is_empty() || plain(path, "-._~/?=&%+:#!*,;@()"))
    })
}

/// Where a claim goes: the store's own app if wanted and known, otherwise its web page.
pub fn target(o: &Offer, use_apps: bool) -> String {
    let app = o.app_url.as_ref().filter(|u| use_apps && safe(u));
    app.or(Some(&o.url).filter(|u| safe(u))).cloned().unwrap_or_default()
}

/// The launcher address of an Epic store page.
pub fn epic_app_url(url: &str) -> Option<String> {
    let (host, path) = split(url)?;
    if host != "store.epicgames.com" {
        return None;
    }
    let parts: Vec<&str> = path.split(['?', '#']).next()?.split('/').filter(|p| !p.is_empty()).collect();
    match parts[..] {
        [shelf @ ("p" | "bundles"), slug] | [_, shelf @ ("p" | "bundles"), slug] => Some(format!("com.epicgames.launcher://store/{shelf}/{slug}")).filter(|u| safe(u)),
        _ => None,
    }
}

/// Ask picture servers that can resize for something near the size it is shown at.
pub fn art(url: &str) -> String {
    let bare = url.split('?').next().unwrap_or(url);
    match split(url).map(|(h, _)| h) {
        Some(h) if h.ends_with(".epicgames.com") => format!("{bare}?w=854&h=480&resize=1&quality=medium"),
        Some("store-images.s-microsoft.com" | "store-images.microsoft.com") => format!("{bare}?w=854"),
        _ => url.into(),
    }
}
