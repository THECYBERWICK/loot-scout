//! One program, four jobs:
//!   (nothing)      the window
//!   --agent        the icon by the clock, which waits for the next check
//!   --check        one look at the stores, then exit
//!   lootscout:...  a button on a notification
//! The agent does nothing but wait, so it stays tiny. The other jobs exist only
//! while they are needed and give all their memory back.
mod agent;
mod check;
mod claim;
mod http;
mod owned;
mod rights;
mod setup;
mod sys;
mod toast;
mod ui;

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    // A check only reads and saves, and has to stay with the copy that started it.
    if !has("--check") && rights::step_down(&args) {
        return;
    }
    match args.first().map(String::as_str) {
        Some("--agent") => agent::run(),
        Some("--check") => check::run(has("--manual")),
        Some("--quit") => agent::ask_to_quit(),
        Some("--remove") => setup::remove(),
        Some(link) if link.starts_with("lootscout:") => claim::from_link(link),
        _ => ui::open(has("--look")),
    }
}
