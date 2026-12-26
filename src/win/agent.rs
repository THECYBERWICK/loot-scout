//! The icon by the clock. It sleeps until the next check, starts it as a separate
//! process, and goes back to sleep.
use super::{setup, sys};
use loot_scout::{notify, schedule, text, time};
use std::cell::RefCell;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcess},
        UI::{Controls::{LoadIconMetric, LIM_SMALL}, Shell::*, WindowsAndMessaging::*},
    },
};

const WM_ICON: u32 = WM_APP + 10;
const TICK: usize = 1;
const MENU_OPEN: usize = 1;
const MENU_CHECK: usize = 2;
const MENU_QUIT: usize = 3;
/// After sign-in or waking up, let everything else go first.
const SETTLE: i64 = if cfg!(feature = "rig") { 2 } else { 90 };
/// How often to look again whether a full-screen game has ended.
const GAME_WAIT: i64 = 300;

#[derive(Default)]
struct Agent {
    icon: NOTIFYICONDATAW,
    /// Not before this moment, whatever the schedule says.
    not_before: i64,
    taskbar_restarted: u32,
}

thread_local!(static AGENT: RefCell<Agent> = RefCell::default());

pub fn run() {
    let Some(_only) = sys::hold("Agent", 0) else { return };
    setup::register();
    sys::be_gentle(false);
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(sys::AUMID);
        let module = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: sys::AGENT_CLASS, ..Default::default() });
        // An ordinary window that is never shown; message-only windows miss power and taskbar news.
        let Ok(window) = CreateWindowExW(WS_EX_TOOLWINDOW, sys::AGENT_CLASS, w!("Loot Scout"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None) else { return };
        AGENT.with_borrow_mut(|a| {
            a.taskbar_restarted = RegisterWindowMessageW(w!("TaskbarCreated"));
            a.not_before = sys::now() + SETTLE;
            a.icon = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: WM_ICON,
                ..Default::default()
            };
        });
        show_icon(NIM_ADD);
        plan(window);
        rest();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        let icon = AGENT.with_borrow(|a| a.icon);
        let _ = Shell_NotifyIconW(NIM_DELETE, &icon);
    }
}

pub fn running() -> bool {
    sys::window(sys::AGENT_CLASS).is_some()
}

/// What the waiting copy costs: memory in bytes, processor time in ms, seconds since it started.
pub fn cost() -> Option<(u64, u64, i64)> {
    use windows::Win32::System::{ProcessStatus::*, Threading::*};
    let window = sys::window(sys::AGENT_CLASS)?;
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        // Everything it has reserved for itself, not just the part in use this second.
        let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let size = m.cb;
        let memory = GetProcessMemoryInfo(process, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size).is_ok().then_some(m.PrivateUsage as u64);
        let (mut born, mut end, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let timed = GetProcessTimes(process, &mut born, &mut end, &mut kernel, &mut user).is_ok();
        let _ = CloseHandle(process);
        let ticks = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        timed.then_some(())?;
        Some((memory?, (ticks(kernel) + ticks(user)) / 10_000, sys::now() - (ticks(born) / 10_000_000) as i64 + 11_644_473_600))
    }
}

pub fn ask_to_quit() {
    sys::tell(sys::AGENT_CLASS, sys::WM_STOP);
}

/// Hands memory that start-up needed back to Windows.
fn rest() {
    use windows::Win32::System::Threading::SetProcessWorkingSetSize;
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// Draws the chest, open if games are waiting, with a line of news as its tip.
fn show_icon(action: NOTIFY_ICON_MESSAGE) {
    let s = sys::load();
    let now = sys::now();
    let waiting = notify::waiting(&s, now);
    let offset = sys::offset(now);
    let next = time::civil(schedule::next(&s.settings.times, now, offset) + offset);
    let clock = text::clock(next.hour, next.minute, sys::uses_24h());
    let tip = match waiting {
        0 => format!("Loot Scout: nothing new. Next check at {clock}"),
        1 => format!("Loot Scout: 1 free game to claim. Next check at {clock}"),
        n => format!("Loot Scout: {n} free games to claim. Next check at {clock}"),
    };
    // Work on a copy: Windows may call back into `on_message` while it updates the taskbar.
    let mut icon = AGENT.with_borrow(|a| a.icon);
    let old = icon.hIcon;
    icon.szTip = [0; 128];
    for (to, from) in icon.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
        *to = from;
    }
    unsafe {
        let module = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        if let Ok(chest) = LoadIconMetric(Some(module), PCWSTR(if waiting > 0 { 3 } else { 2 } as *const u16), LIM_SMALL) {
            icon.hIcon = chest;
        }
        let _ = Shell_NotifyIconW(action, &icon);
        if action == NIM_ADD {
            icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &icon);
        }
        if !old.is_invalid() && old != icon.hIcon {
            let _ = DestroyIcon(old);
        }
    }
    AGENT.with_borrow_mut(|a| a.icon = icon);
}

/// True while a full-screen game, film or presentation is on.
fn busy() -> bool {
    matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE))
}

/// Works out the next moment worth waking for, and starts a check if it is now.
fn plan(window: HWND) {
    let s = sys::load();
    let now = sys::now();
    let offset = sys::offset(now);
    let times = &s.settings.times;
    let wake = if schedule::due(times, s.last_ok, now, offset) {
        let retry = if s.fails > 0 { s.last_try + schedule::retry_after(s.fails) } else { 0 };
        let from = AGENT.with_borrow(|a| a.not_before).max(retry);
        if now < from {
            from
        } else if busy() {
            now + GAME_WAIT
        } else {
            sys::start(&["--check"]);
            // The check reports back when it is done; this is only in case it can't.
            AGENT.with_borrow_mut(|a| a.not_before = now + 600);
            now + 600
        }
    } else {
        schedule::next(times, now, offset)
    };
    let ms = ((wake - now).clamp(1, 86_400) * 1000) as u32;
    // Half a minute early or late is fine, and lets Windows wake the PC less often.
    unsafe { SetCoalescableTimer(Some(window), TICK, ms, None, 30_000) };
}

fn menu(window: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING, MENU_OPEN, w!("Open Loot Scout"));
        let _ = AppendMenuW(m, MF_STRING, MENU_CHECK, w!("Check now"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, MENU_QUIT, w!("Stop Loot Scout"));
        let _ = SetMenuDefaultItem(m, MENU_OPEN as u32, 0);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(window);
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, None, window, None).0 as usize;
        let _ = DestroyMenu(m);
        match picked {
            MENU_OPEN => drop(sys::start(&[])),
            MENU_CHECK => drop(sys::start(&["--look"])),
            MENU_QUIT => drop(DestroyWindow(window)),
            _ => {}
        }
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => plan(window),
        sys::WM_CHANGED => {
            // A finished check clears the hold that starting it set.
            AGENT.with_borrow_mut(|a| a.not_before = a.not_before.min(sys::now()));
            show_icon(NIM_MODIFY);
            plan(window);
            rest();
        }
        WM_ICON => match l.0 as u32 & 0xffff {
            NIN_SELECT | NIN_KEYSELECT => drop(sys::start(&[])),
            WM_CONTEXTMENU => menu(window),
            _ => {}
        },
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            AGENT.with_borrow_mut(|a| a.not_before = sys::now() + SETTLE);
            plan(window);
        }
        WM_TIMECHANGE => {
            show_icon(NIM_MODIFY);
            plan(window);
        }
        sys::WM_STOP | WM_CLOSE => drop(unsafe { DestroyWindow(window) }),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        m if AGENT.with_borrow(|a| a.taskbar_restarted == m && m != 0) => show_icon(NIM_ADD),
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
