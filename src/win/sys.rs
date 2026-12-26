//! Small helpers over the Windows API: files, clock, registry, messages.
use loot_scout::{links, state::State};
use std::{
    ffi::c_void,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        System::{Registry::*, SystemInformation::GetSystemTimeAsFileTime, Threading::*, Time::*},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

pub const NAME: &str = "Loot Scout";
pub const AUMID: PCWSTR = w!("LootScout.App");
pub const AGENT_CLASS: PCWSTR = w!("LootScoutAgent");
pub const WINDOW_CLASS: PCWSTR = w!("LootScoutWindow");
/// Sent to our own windows when the saved state has changed.
pub const WM_CHANGED: u32 = WM_APP + 1;
pub const WM_STOP: u32 = WM_APP + 2;

pub fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "LootScout.exe".into())
}

pub fn home() -> PathBuf {
    exe().parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Everything the app saves goes next to the program, so nothing lands on C: unless
/// the program is there itself, or its folder can't be written to.
pub fn data() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let beside = home().join("data");
        let probe = beside.join(format!("probe-{}", std::process::id()));
        if fs::create_dir_all(beside.join("art")).is_ok() && fs::write(&probe, b"").is_ok() {
            let _ = fs::remove_file(probe);
            return beside;
        }
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(NAME);
        let _ = fs::create_dir_all(local.join("art"));
        local
    })
}

pub fn art() -> PathBuf {
    data().join("art")
}

// ---- clock ----

const EPOCH: i64 = 11_644_473_600;

pub fn now() -> i64 {
    let f = unsafe { GetSystemTimeAsFileTime() };
    (((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64) / 10_000_000 - EPOCH
}

/// Seconds to add to UTC for the user's clock at that moment.
pub fn offset(ts: i64) -> i64 {
    let ticks = (ts + EPOCH) * 10_000_000;
    let f = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local, mut back) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        if FileTimeToSystemTime(&f, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() || SystemTimeToFileTime(&local, &mut back).is_err() {
            return 0;
        }
    }
    (((back.dwHighDateTime as i64) << 32 | back.dwLowDateTime as i64) - ticks) / 10_000_000
}

pub fn uses_24h() -> bool {
    let mut b = [0u16; 4];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_ITIME, Some(&mut b)) > 0 && b[0] == b'1' as u16 }
}

/// Two-letter country, for prices and offers that differ by region.
pub fn country() -> String {
    let mut b = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut b) };
    let s = String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    if s.len() == 2 && s.bytes().all(|c| c.is_ascii_uppercase()) { s } else { "US".into() }
}

// ---- one at a time ----

pub struct Hold(HANDLE);

impl Drop for Hold {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Holds a name for as long as the result lives. None if someone else has it.
pub fn hold(name: &str, wait_ms: u32) -> Option<Hold> {
    unsafe {
        let h = CreateMutexW(None, false, &HSTRING::from(format!("Local\\LootScout.{name}"))).ok()?;
        match WaitForSingleObject(h, wait_ms) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Hold(h)),
            _ => {
                let _ = CloseHandle(h);
                None
            }
        }
    }
}

// ---- saved state ----

fn state_file() -> PathBuf {
    data().join("state.json")
}

pub fn load() -> State {
    let file = state_file();
    match fs::read_to_string(&file) {
        Ok(s) => State::from_json(&s).unwrap_or_else(|e| {
            // Never overwrite a file that can't be read; set it aside.
            log(&format!("state file could not be read ({e}), starting over"));
            let _ = fs::rename(&file, file.with_extension("broken.json"));
            State::default()
        }),
        Err(_) => State::default(),
    }
}

/// Changes the saved state. Only one process does this at a time, and a crash
/// half way leaves the old file in place.
pub fn update<T>(change: impl FnOnce(&mut State) -> T) -> T {
    let _hold = hold("State", 5000);
    let mut s = load();
    let out = change(&mut s);
    let part = state_file().with_extension("part");
    let saved = fs::File::create(&part).and_then(|mut f| f.write_all(s.to_json().as_bytes()).and_then(|_| f.sync_all())).and_then(|_| fs::rename(&part, state_file()));
    if let Err(e) = saved {
        log(&format!("could not save: {e}"));
    }
    out
}

pub fn log(line: &str) {
    let file = data().join("log.txt");
    if fs::metadata(&file).is_ok_and(|m| m.len() > 200_000) {
        let _ = fs::rename(&file, file.with_extension("old.txt"));
    }
    let t = now();
    let c = loot_scout::time::civil(t + offset(t));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{}-{:02}-{:02} {:02}:{:02}  {line}", c.year, c.month, c.day, c.hour, c.minute);
    }
}

// ---- talking to our own windows ----

pub fn window(class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(class, None) }.ok().filter(|h| !h.is_invalid())
}

pub fn tell(class: PCWSTR, message: u32) {
    if let Some(h) = window(class) {
        let _ = unsafe { PostMessageW(Some(h), message, WPARAM(0), LPARAM(0)) };
    }
}

pub fn changed() {
    tell(AGENT_CLASS, WM_CHANGED);
    tell(WINDOW_CLASS, WM_CHANGED);
}

/// Starts another copy of this program and lets its window come to the front.
pub fn start(args: &[&str]) -> Option<std::process::Child> {
    let child = std::process::Command::new(exe()).args(args).current_dir(home()).spawn().ok()?;
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    Some(child)
}

// ---- opening things ----

/// Opens a store page. Refuses anything that isn't one.
pub fn open(url: &str) -> bool {
    if !links::safe(url) {
        log(&format!("refused to open {url}"));
        return false;
    }
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

// ---- registry, all under the current user ----

pub fn reg_set(key: &str, name: &str, value: &str) -> bool {
    if reg_get(HKEY_CURRENT_USER, key, name).as_deref() == Some(value) {
        return true;
    }
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as *const c_void), (v.len() * 2) as u32) }.is_ok()
}

pub fn reg_get(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut b = vec![0u16; 1024];
    let mut n = (b.len() * 2) as u32;
    unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n)) }.ok().ok()?;
    b.truncate((n as usize / 2).saturating_sub(1));
    Some(String::from_utf16_lossy(&b))
}

pub fn reg_number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut c_void), Some(&mut n)) }.ok().ok()?;
    Some(v)
}

pub fn reg_remove(key: &str) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
}

pub fn reg_remove_value(key: &str, name: &str) {
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) };
}

/// Is some program registered to open addresses like `steam://`?
pub fn has_app_for(url: &str) -> bool {
    url.split(':').next().is_some_and(|scheme| reg_get(HKEY_CLASSES_ROOT, scheme, "URL Protocol").is_some())
}

// ---- manners ----

/// Runs on the efficient cores, behind everything else.
pub fn be_gentle(all_the_way: bool) {
    unsafe {
        let me = GetCurrentProcess();
        let throttle = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let _ = SetProcessInformation(me, ProcessPowerThrottling, &throttle as *const _ as *const c_void, std::mem::size_of_val(&throttle) as u32);
        let _ = SetPriorityClass(me, if all_the_way { PROCESS_MODE_BACKGROUND_BEGIN } else { BELOW_NORMAL_PRIORITY_CLASS });
    }
}
