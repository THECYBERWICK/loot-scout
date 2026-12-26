//! Web requests through WinHTTP, which is part of Windows: it follows the system's
//! proxy and certificate settings and adds nothing to the size of the program.
use loot_scout::links;
use std::{ffi::c_void, ptr};
use windows::{
    core::{w, Error, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

const LIMIT: usize = 12 * 1024 * 1024;
const AGENT: &str = concat!("LootScout/", env!("CARGO_PKG_VERSION"), " (checks for free games twice a day)");

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn some(h: *mut c_void) -> Result<Handle, String> {
    if h.is_null() { Err(why()) } else { Ok(Handle(h)) }
}

fn why() -> String {
    let code = Error::from_thread().code().0 as u32 & 0xffff;
    match code {
        12002 => "it took too long to answer".into(),
        12007 => "its address could not be found".into(),
        12029 | 12030 => "the connection failed".into(),
        12175 => "a secure connection could not be made".into(),
        c => format!("network error {c}"),
    }
}

pub struct Reply {
    pub status: u32,
    pub body: Vec<u8>,
    pub location: Option<String>,
}

fn request(url: &str, cookie: Option<&str>, follow: bool) -> Result<Reply, String> {
    let (host, path) = links::split(url).ok_or("not a web address")?;
    // The test rig answers for every store from one local address.
    #[cfg(feature = "rig")]
    let rigged = std::env::var("LOOTSCOUT_RIG").ok();
    #[cfg(not(feature = "rig"))]
    let rigged: Option<String> = None;
    let (connect_to, port, path, flags) = match &rigged {
        Some(at) => {
            let (h, p) = at.split_once(':').ok_or("bad rig address")?;
            (h.to_string(), p.parse().map_err(|_| "bad rig port")?, format!("/{host}{path}"), WINHTTP_OPEN_REQUEST_FLAGS(0))
        }
        None => (host.to_string(), INTERNET_DEFAULT_HTTPS_PORT, if path.is_empty() { "/".into() } else { path.to_string() }, WINHTTP_FLAG_SECURE),
    };
    unsafe {
        let session = some(WinHttpOpen(&HSTRING::from(AGENT), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(session.0, 8000, 8000, 8000, 20000);
        let set = |h: *mut c_void, option: u32, v: u32| {
            let _ = WinHttpSetOption(Some(h), option, Some(&v.to_ne_bytes()));
        };
        set(session.0, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE);
        set(session.0, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2);
        let link = some(WinHttpConnect(session.0, &HSTRING::from(connect_to.as_str()), port, 0))?;
        let req = some(WinHttpOpenRequest(link.0, w!("GET"), &HSTRING::from(path.as_str()), PCWSTR::null(), PCWSTR::null(), ptr::null(), flags))?;
        // No saved cookies or logins: these are public pages, read as a stranger.
        set(req.0, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | if follow { 0 } else { WINHTTP_DISABLE_REDIRECTS });
        let mut headers = "Accept: text/html,application/json,application/xml,image/jpeg,image/png,*/*\r\nAccept-Language: en-US,en;q=0.9\r\n".to_string();
        if let Some(c) = cookie {
            headers += &format!("Cookie: {c}\r\n");
        }
        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(req.0, Some(&headers), None, 0, 0, 0).map_err(|_| why())?;
        WinHttpReceiveResponse(req.0, ptr::null_mut()).map_err(|_| why())?;

        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut c_void), &mut size, ptr::null_mut()).map_err(|_| why())?;
        let mut name = vec![0u16; 2048];
        let mut size = (name.len() * 2) as u32;
        let location = WinHttpQueryHeaders(req.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(name.as_mut_ptr() as *mut c_void), &mut size, ptr::null_mut())
            .is_ok()
            .then(|| String::from_utf16_lossy(&name[..size as usize / 2]));

        let mut body = vec![];
        let mut chunk = vec![0u8; 65536];
        loop {
            let mut got = 0u32;
            WinHttpReadData(req.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut got).map_err(|_| why())?;
            if got == 0 {
                return Ok(Reply { status, body, location });
            }
            body.extend_from_slice(&chunk[..got as usize]);
            if body.len() > LIMIT {
                return Err("the answer was far too big".into());
            }
        }
    }
}

/// Fetches a page, trying a second time if the first attempt fails.
pub fn get(url: &str, cookie: Option<&str>) -> Result<Vec<u8>, String> {
    let once = || match request(url, cookie, true) {
        Ok(r) if r.status == 200 => Ok(r.body),
        Ok(r) => Err(format!("it answered with error {}", r.status)),
        Err(e) => Err(e),
    };
    once().or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        once()
    })
}

pub fn text(url: &str, cookie: Option<&str>) -> Result<String, String> {
    get(url, cookie).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Follows a GamerPower link just far enough to learn which store page it leads to.
pub fn leads_to(url: &str) -> Option<String> {
    let mut at = url.to_string();
    for _ in 0..5 {
        if links::split(&at)?.0 != "www.gamerpower.com" && links::split(&at)?.0 != "gamerpower.com" {
            return Some(at);
        }
        let next = request(&at, None, false).ok()?.location?;
        at = if next.starts_with('/') { format!("https://www.gamerpower.com{next}") } else { next };
    }
    None
}
