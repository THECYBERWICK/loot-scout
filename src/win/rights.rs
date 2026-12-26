//! Started "as administrator", the app would hand those rights to every store and
//! browser it opens. It needs none of them, so it starts itself again without.
use super::sys;
use std::ffi::c_void;
use windows::{
    core::{Interface, Result, BSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TOKEN_ELEVATION_TYPE, TOKEN_QUERY},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, IDispatch, IServiceProvider, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED},
            Threading::{GetCurrentProcess, OpenProcessToken},
            Variant::VARIANT,
        },
        UI::{
            Shell::*,
            WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL},
        },
    },
};

/// Marks the second start, so a PC that always runs the app as administrator can't loop.
const AGAIN: &str = "--as-is";

/// True if a normal copy has taken over and this one should end.
pub fn step_down(args: &[String]) -> bool {
    if args.iter().any(|a| a == AGAIN) || !raised() {
        return false;
    }
    let line = args.iter().map(|a| format!("\"{a}\" ")).collect::<String>() + AGAIN;
    match unsafe { start_from_desktop(&line) } {
        Ok(()) => true,
        Err(e) => {
            sys::log(&format!("could not drop administrator rights: {e}"));
            false
        }
    }
}

/// Raised above the user's everyday rights. False where there is nothing to step down to.
fn raised() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let (mut kind, mut size) = (TOKEN_ELEVATION_TYPE::default(), 0u32);
        let ok = GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as *mut c_void), 4, &mut size).is_ok();
        let _ = CloseHandle(token);
        ok && kind == TokenElevationTypeFull
    }
}

/// Asks the desktop, which runs with everyday rights, to start the program for us.
unsafe fn start_from_desktop(line: &str) -> Result<()> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
    let mut handle = 0;
    let desktop: IDispatch = windows.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut handle, SWFO_NEEDDISPATCH)?;
    let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
    let background: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
    let shell: IShellDispatch2 = background.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
    let text = |s: &str| VARIANT::from(BSTR::from(s));
    shell.ShellExecute(&BSTR::from(sys::exe().to_string_lossy().as_ref()), &text(line), &text(&sys::home().to_string_lossy()), &text("open"), &VARIANT::from(SW_SHOWNORMAL.0))
}
