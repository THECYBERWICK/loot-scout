//! The window. The page inside is drawn by WebView2, which Windows already has. It
//! runs only while the window is open.
use super::{agent, check as checker, claim, owned, setup, sys};
use loot_scout::{schedule, state::Status};
use serde_json::{json, Value};
use std::{cell::RefCell, ffi::c_void, fs, sync::mpsc, time::SystemTime};
use webview2_com::{take_pwstr, Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{s, w, Interface, HRESULT, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::*, Registry::HKEY_CURRENT_USER},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

const PAGE: &str = include_str!(concat!(env!("OUT_DIR"), "/index.html"));
/// Microsoft's helper that finds WebView2. It has to sit beside the program.
const LOADER: &str = "WebView2Loader.dll";
const WM_CHECKED: u32 = WM_APP + 20;
const GLANCE: usize = 1;
const DARK: u32 = 0x1f272b;
const LIGHT: u32 = 0xedf1f1;

#[derive(Default)]
struct Window {
    controller: Option<ICoreWebView2Controller>,
    view: Option<ICoreWebView2>,
    checking: bool,
    /// When the stores' lists of owned games were last written.
    owned: [Option<SystemTime>; 2],
}

thread_local!(static WINDOW: RefCell<Window> = RefCell::default());

pub fn open(look: bool) {
    // Opened from inside the zip, Windows copies out the program and nothing else.
    // Say so before anything is set up from that temporary place.
    if !sys::home().join(LOADER).exists() {
        unsafe { MessageBoxW(None, w!("Loot Scout can't find the files that came with it.\n\nIf you opened it from inside the zip file, right-click the zip, choose Extract All, and start Loot Scout from the new folder."), w!("Loot Scout"), MB_OK | MB_ICONINFORMATION) };
        return;
    }
    if !agent::running() {
        sys::start(&["--agent"]);
    }
    if let Some(open) = sys::window(sys::WINDOW_CLASS) {
        unsafe {
            if IsIconic(open).as_bool() {
                let _ = ShowWindow(open, SW_RESTORE);
            }
            let _ = SetForegroundWindow(open);
            if look {
                let _ = PostMessageW(Some(open), WM_COMMAND, WPARAM(1), LPARAM(0));
            }
        }
        return;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetCurrentProcessExplicitAppUserModelID(sys::AUMID);
        let Some(window) = frame() else { return };
        if let Err(e) = fill(window) {
            sys::log(&format!("window failed: {e:?}"));
            no_webview(window);
            return;
        }
        glance();
        SetTimer(Some(window), GLANCE, 3000, None);
        if look || sys::load().last_ok == 0 {
            check(window);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if let Some(c) = WINDOW.take().controller {
            let _ = c.Close();
        }
    }
}

fn light() -> bool {
    sys::reg_number(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(1)
}

/// 0xRRGGBB to the order Windows wants.
fn bgr(c: u32) -> COLORREF {
    COLORREF((c & 0xff) << 16 | (c & 0xff00) | c >> 16)
}

/// Title bar in the same colour as the page, so the window reads as one piece.
fn dress(window: HWND) {
    let light = light();
    let set = |what: DWMWINDOWATTRIBUTE, v: u32| unsafe {
        let _ = DwmSetWindowAttribute(window, what, &v as *const u32 as *const c_void, 4);
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, !light as u32);
    set(DWMWA_CAPTION_COLOR, bgr(if light { LIGHT } else { DARK }).0);
    set(DWMWA_BORDER_COLOR, bgr(if light { 0xcdd6d8 } else { 0x3a464c }).0);
}

fn placement_file() -> std::path::PathBuf {
    sys::data().join("window.json")
}

unsafe fn frame() -> Option<HWND> {
    let module = HINSTANCE(GetModuleHandleW(None).ok()?.0);
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: module,
        hIcon: LoadIconW(Some(module), PCWSTR(1 as *const u16)).unwrap_or_default(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: CreateSolidBrush(bgr(if light() { LIGHT } else { DARK })),
        lpszClassName: sys::WINDOW_CLASS,
        ..Default::default()
    });
    let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let (w, h) = (scale(1100).min(sw * 9 / 10), scale(790).min(sh * 9 / 10));
    let (mut x, mut y, mut w, mut h, mut full) = ((sw - w) / 2, (sh - h) / 2, w, h, 0);
    // Where it was last time, if that place is still on a screen.
    if let Some(v) = fs::read_to_string(placement_file()).ok().and_then(|s| serde_json::from_str::<[i32; 5]>(&s).ok()) {
        let r = RECT { left: v[0], top: v[1], right: v[0] + v[2], bottom: v[1] + 40 };
        if v[2] > 300 && v[3] > 300 && !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
            [x, y, w, h, full] = v;
        }
    }
    let window = CreateWindowExW(WINDOW_EX_STYLE(0), sys::WINDOW_CLASS, w!("Loot Scout"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, x, y, w, h, None, None, Some(module), None).ok()?;
    dress(window);
    let _ = ShowWindow(window, if full == 1 { SW_SHOWMAXIMIZED } else { SW_SHOW });
    let _ = SetForegroundWindow(window);
    Some(window)
}

type CreateEnvironment = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

unsafe fn fill(window: HWND) -> webview2_com::Result<()> {
    let folder = HSTRING::from(sys::data().join("webview").as_os_str());
    let loader = LoadLibraryW(&HSTRING::from(sys::home().join(LOADER).as_os_str()))?;
    let create = GetProcAddress(loader, s!("CreateCoreWebView2EnvironmentWithOptions")).ok_or_else(windows::core::Error::from_thread)?;
    let create: CreateEnvironment = std::mem::transmute(create);
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_additional_browser_arguments("--disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI --disable-background-networking".into());
    let options: ICoreWebView2EnvironmentOptions = options.into();

    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |done| create(PCWSTR::null(), PCWSTR(folder.as_ptr()), options.as_raw(), done.as_raw()).ok().map_err(webview2_com::Error::WindowsError)),
        Box::new(move |code, environment| {
            code?;
            let _ = tx.send(environment);
            Ok(())
        }),
    )?;
    let environment = rx.recv().ok().flatten().ok_or(webview2_com::Error::SendError)?;

    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |done| environment.CreateCoreWebView2Controller(window, &done).map_err(webview2_com::Error::WindowsError)),
        Box::new(move |code, controller| {
            code?;
            let _ = tx.send(controller);
            Ok(())
        }),
    )?;
    let controller: ICoreWebView2Controller = rx.recv().ok().flatten().ok_or(webview2_com::Error::SendError)?;
    let view = controller.CoreWebView2()?;

    if let Ok(c) = controller.cast::<ICoreWebView2Controller2>() {
        let g = if light() { LIGHT } else { DARK };
        c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: (g >> 16) as u8, G: (g >> 8) as u8, B: g as u8 })?;
    }
    let settings = view.Settings()?;
    let dev = cfg!(feature = "rig");
    settings.SetAreDevToolsEnabled(dev)?;
    settings.SetAreDefaultContextMenusEnabled(dev)?;
    settings.SetIsStatusBarEnabled(false)?;
    settings.SetIsZoomControlEnabled(false)?;
    settings.SetAreHostObjectsAllowed(false)?;
    if let Ok(s) = settings.cast::<ICoreWebView2Settings3>() {
        s.SetAreBrowserAcceleratorKeysEnabled(dev)?;
    }
    // The page sees the pictures folder and nothing else on this PC.
    view.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(w!("art.lootscout.example"), &HSTRING::from(sys::art().as_os_str()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW)?;

    let mut token = 0;
    view.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let mut raw = PWSTR::null();
            if args.is_some_and(|a| a.WebMessageAsJson(&mut raw).is_ok()) {
                if let Ok(v) = serde_json::from_str(&take_pwstr(raw)) {
                    obey(window, &v);
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    // The page never goes anywhere; links are opened outside, by the app.
    let mut first = true;
    view.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args.filter(|_| !std::mem::take(&mut first)) {
                a.SetCancel(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    view.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(a) = args {
                a.SetHandled(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;

    WINDOW.with_borrow_mut(|w| (w.controller, w.view) = (Some(controller.clone()), Some(view.clone())));
    fit(window);
    controller.SetIsVisible(true)?;
    view.NavigateToString(&HSTRING::from(PAGE))?;
    controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
    Ok(())
}

unsafe fn no_webview(window: HWND) {
    let answer = MessageBoxW(
        Some(window),
        w!("Loot Scout's window needs Microsoft Edge WebView2, which normally comes with Windows.\n\nOpen Microsoft's download page?"),
        w!("Loot Scout"),
        MB_YESNO | MB_ICONINFORMATION,
    );
    if answer == IDYES {
        sys::open("https://www.microsoft.com/en-us/edge/webview2/");
    }
}

/// The page's controller, held on its own so that nothing is locked while it is used.
fn controller() -> Option<ICoreWebView2Controller> {
    WINDOW.with_borrow(|w| w.controller.clone())
}

fn fit(window: HWND) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut r);
        if let Some(c) = controller() {
            let _ = c.SetBounds(r);
        }
    }
}

/// Tells the page everything it shows.
fn send() {
    let s = sys::load();
    let now = sys::now();
    let items: Vec<Value> = s.items.iter().filter_map(|i| serde_json::to_value(i).ok()).collect();
    let (view, checking) = WINDOW.with_borrow(|w| (w.view.clone(), w.checking));
    {
        let v = json!({
            "settings": s.settings,
            "items": items,
            "soon": s.soon,
            "failed": s.failed,
            "last_ok": s.last_ok,
            "last_try": s.last_try,
            "welcomed": s.welcomed,
            "next_check": schedule::next(&s.settings.times, now, sys::offset(now)),
            "checking": checking,
            "version": env!("CARGO_PKG_VERSION"),
            "agent": agent::cost().map(|(memory, cpu_ms, up_s)| json!({ "memory": memory, "cpu_ms": cpu_ms, "up_s": up_s })),
        });
        if let Some(view) = view {
            let _ = unsafe { view.PostWebMessageAsJson(&HSTRING::from(v.to_string())) };
        }
    }
}

/// Notices when a claim has gone through. Looks at two file dates every few seconds
/// while the window is open, and reads the files only when one has changed.
fn glance() {
    let stamp = owned::stamp();
    if WINDOW.with_borrow_mut(|w| std::mem::replace(&mut w.owned, stamp)) == stamp {
        return;
    }
    let library = owned::read();
    let now = sys::now();
    if sys::load().settle(&library, now) {
        sys::update(|s| s.settle(&library, now));
        sys::changed();
    }
}

/// Starts a check and waits for it on the side, so the window stays responsive.
fn check(window: HWND) {
    if WINDOW.with_borrow_mut(|w| std::mem::replace(&mut w.checking, true)) {
        return;
    }
    let target = window.0 as usize;
    std::thread::spawn(move || {
        if let Some(mut c) = sys::start(&["--check", "--manual"]) {
            let _ = c.wait();
        }
        let _ = unsafe { PostMessageW(Some(HWND(target as *mut c_void)), WM_CHECKED, WPARAM(0), LPARAM(0)) };
    });
    send();
}

/// Does what a button on the page asked for.
fn obey(window: HWND, v: &Value) {
    let id = v["id"].as_str().unwrap_or_default();
    match v["cmd"].as_str().unwrap_or_default() {
        "ready" => send(),
        "claim" => drop(claim::open(id, true)),
        "visit" => drop(claim::open(id, false)),
        "got" => claim::set(id, Status::Claimed),
        "skip" => claim::set(id, Status::Skipped),
        "undo" => claim::set(id, Status::New),
        "forget" => {
            sys::update(|s| s.items.retain(|i| i.offer.id != id));
            sys::changed();
        }
        "check" => check(window),
        "welcomed" => {
            sys::update(|s| s.welcomed = true);
            sys::changed();
        }
        "settings" => {
            let before = sys::load().settings;
            let after = sys::update(|s| {
                let mut all = serde_json::to_value(&s.settings).unwrap_or_default();
                if let (Some(all), Some(set)) = (all.as_object_mut(), v["set"].as_object()) {
                    all.extend(set.clone());
                }
                if let Ok(new) = serde_json::from_value(all) {
                    s.settings = new;
                }
                s.settings.clone()
            });
            if after.autostart != before.autostart {
                setup::autostart(after.autostart);
            }
            sys::changed();
            // A store that was just switched on has nothing to show yet.
            if before.off.iter().any(|s| !after.off.contains(s)) {
                check(window);
            }
        }
        "sample" => checker::sample(),
        "link" if v["to"] == "gamerpower" => drop(sys::open("https://www.gamerpower.com/")),
        "quit" => {
            agent::ask_to_quit();
            let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        "remove" => {
            setup::remove();
            let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        _ => {}
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_SIZE => {
                fit(window);
                if let Some(c) = controller() {
                    let _ = c.SetIsVisible(w.0 as u32 != SIZE_MINIMIZED);
                }
            }
            WM_MOVE => {
                if let Some(c) = controller() {
                    let _ = c.NotifyParentWindowPositionChanged();
                }
            }
            WM_SETFOCUS => {
                if let Some(c) = controller() {
                    let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(window).max(96) as i32;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 560 * dpi / 96, y: 520 * dpi / 96 };
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_SETTINGCHANGE => dress(window),
            WM_COMMAND => check(window),
            WM_TIMER => glance(),
            sys::WM_CHANGED => send(),
            WM_CHECKED => {
                WINDOW.with_borrow_mut(|x| x.checking = false);
                send();
            }
            WM_CLOSE => {
                let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                if GetWindowPlacement(window, &mut p).is_ok() {
                    let r = p.rcNormalPosition;
                    let _ = fs::write(placement_file(), format!("[{},{},{},{},{}]", r.left, r.top, r.right - r.left, r.bottom - r.top, IsZoomed(window).as_bool() as i32));
                }
                let _ = DestroyWindow(window);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
}
