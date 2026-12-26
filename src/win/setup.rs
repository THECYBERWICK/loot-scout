//! What Windows needs to know about the app. All of it is for this user only, and
//! `remove` takes every bit back out.
use super::{agent, sys};
use std::{os::windows::ffi::OsStrExt, path::PathBuf};
use windows::{
    core::{Interface, Result, HSTRING},
    Win32::{
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, StructuredStorage::PROPVARIANT, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
    },
};

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const LINKS: &str = "Software\\Classes\\lootscout";
const IDENTITY: &str = "Software\\Classes\\AppUserModelId\\LootScout.App";

/// Windows wants the notification picture as a file, so it is written out on the first run.
const PICTURE: &[u8] = include_bytes!("../../assets/icon.png");

fn quoted() -> String {
    format!("\"{}\"", sys::exe().display())
}

fn shortcut_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\Loot Scout.lnk")
}

/// Safe to run every time: it only writes what is missing or has moved.
pub fn register() {
    let exe = sys::exe();
    // Notifications: a name, a picture, and what their buttons start.
    sys::reg_set(IDENTITY, "DisplayName", sys::NAME);
    let picture = sys::data().join("icon.png");
    if !picture.exists() {
        let _ = std::fs::write(&picture, PICTURE);
    }
    sys::reg_set(IDENTITY, "IconUri", &picture.to_string_lossy());
    let before = sys::reg_get(windows::Win32::System::Registry::HKEY_CURRENT_USER, &format!("{LINKS}\\shell\\open\\command"), "");
    let command = format!("{} \"%1\"", quoted());
    sys::reg_set(LINKS, "", "URL:Loot Scout");
    sys::reg_set(LINKS, "URL Protocol", "");
    sys::reg_set(&format!("{LINKS}\\DefaultIcon"), "", &format!("{},0", quoted()));
    sys::reg_set(&format!("{LINKS}\\shell\\open\\command"), "", &command);
    if !shortcut_file().exists() || before.as_deref() != Some(&command) {
        if let Err(e) = shortcut(&exe) {
            sys::log(&format!("Start menu entry failed: {e}"));
        }
    }
    autostart(sys::load().settings.autostart);
}

pub fn autostart(on: bool) {
    if on {
        sys::reg_set(RUN, "LootScout", &format!("{} --agent", quoted()));
    } else {
        sys::reg_remove_value(RUN, "LootScout");
    }
}

fn shortcut(exe: &std::path::Path) -> Result<()> {
    let wide = |s: &std::ffi::OsStr| HSTRING::from_wide(&s.encode_wide().collect::<Vec<_>>());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&wide(exe.as_os_str()))?;
        link.SetWorkingDirectory(&wide(sys::home().as_os_str()))?;
        link.SetDescription(&HSTRING::from("Free games, twice a day"))?;
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(sys::AUMID.to_string().unwrap_or_default().as_str()))?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&wide(shortcut_file().as_os_str()), true)
    }
}

pub fn remove() {
    agent::ask_to_quit();
    autostart(false);
    sys::reg_remove(LINKS);
    sys::reg_remove(IDENTITY);
    let _ = std::fs::remove_file(shortcut_file());
    sys::log("removed from Start and startup");
}
