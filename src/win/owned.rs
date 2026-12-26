//! Finds the files where Steam and Epic keep the list of what the user owns. Only
//! reads them, and only on this PC.
use super::sys;
use loot_scout::{epic, library::Library, steam};
use std::{fs, path::PathBuf, time::SystemTime};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

fn steam_file() -> Option<PathBuf> {
    let folder = sys::reg_get(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath")?;
    Some(PathBuf::from(folder).join("appcache").join("packageinfo.vdf"))
}

/// The launcher that came out in December 2026. The most recently used account wins.
fn epic_file() -> Option<PathBuf> {
    let folder = sys::reg_get(HKEY_CURRENT_USER, "Software\\Epic Games\\EpicGamesLauncher", "AppDataPath")
        .map(PathBuf::from)
        .filter(|p| p.join("cache").exists())
        .or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("com.epicgames.eglv2")))?;
    let accounts = fs::read_dir(folder.join("cache").join("prod").join("account")).ok()?;
    accounts.flatten().map(|a| a.path().join("library-cache.json")).filter_map(|f| Some((changed(&f)?, f))).max().map(|(_, f)| f)
}

fn changed(file: &PathBuf) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

/// Differs from last time if either list has been written since.
pub fn stamp() -> [Option<SystemTime>; 2] {
    [steam_file(), epic_file()].map(|f| f.as_ref().and_then(changed))
}

pub fn read() -> Library {
    let mut lib = steam_file().and_then(|f| fs::read(f).ok()).and_then(|b| steam::parse_library(&b)).unwrap_or_default();
    if let Some(s) = epic_file().and_then(|f| fs::read_to_string(f).ok()) {
        epic::parse_library(&s, &mut lib);
    }
    lib
}
