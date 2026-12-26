//! Packs the window's page, styles, script and font into one string, and gives the
//! program its icon, name and manifest.
use std::{env, fs, path::Path, process::Command};

fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=assets");
    let out = env::var("OUT_DIR").unwrap();
    let read = |f: &str| fs::read_to_string(Path::new("ui").join(f)).unwrap();
    let css = read("app.css").replace("/*{archivo}*/", &base64(&fs::read("ui/archivo.woff2").unwrap()));
    let page = read("index.html").replace("/*{app.css}*/", &css).replace("/*{app.js}*/", &read("app.js"));
    fs::write(Path::new(&out).join("index.html"), page).unwrap();

    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        let obj = Path::new(&out).join("app.o");
        let ok = Command::new("x86_64-w64-mingw32-windres")
            .args(["-I", "assets", "assets/app.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
            .expect("windres is part of mingw-w64");
        assert!(ok.success(), "windres could not build the resources");
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    }
}
