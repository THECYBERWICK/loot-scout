//! Windows notifications, with the game's picture and a Claim button.
use super::{claim::encode, sys};
use loot_scout::{model::Kind, state::Item, text::Message};
use windows::{
    core::{Interface, Result, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::{DateTime, IReference, PropertyValue},
    Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
};

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn picture(i: &Item) -> String {
    let Some(file) = i.art.as_ref().map(|a| sys::art().join(a)).filter(|f| f.exists()) else { return String::new() };
    let path = file.to_string_lossy().replace('\\', "/").replace(' ', "%20");
    format!("<image placement=\"hero\" src=\"{}\"/>", xml(&format!("file:///{path}")))
}

fn button(label: &str, link: &str) -> String {
    format!("<action content=\"{}\" activationType=\"protocol\" arguments=\"{}\"/>", xml(label), xml(link))
}

const LATER: &str = "<action content=\"Not now\" activationType=\"system\" arguments=\"dismiss\"/>";

fn show(m: &Message, picture: &str, buttons: &str, tag: &str, end: Option<i64>) -> Result<()> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(format!(
        "<toast launch=\"lootscout:open\" activationType=\"protocol\" duration=\"long\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{picture}</binding></visual><actions>{buttons}</actions></toast>",
        xml(&m.title),
        xml(&m.body)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from("games"))?;
    // Take it out of the notification centre once the offer is over.
    let gone = end.unwrap_or(i64::MAX).min(sys::now() + 3 * 86_400);
    let gone = PropertyValue::CreateDateTime(DateTime { UniversalTime: (gone + 11_644_473_600) * 10_000_000 })?;
    toast.SetExpirationTime(&gone.cast::<IReference<DateTime>>()?)?;
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(sys::AUMID) };
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(unsafe { sys::AUMID.to_string() }.unwrap_or_default()))?.Show(&toast)
}

/// Windows allows 64 characters; the end of the id is the part that differs.
fn tag(id: &str) -> String {
    id.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect()
}

/// Takes back a notification that has been dealt with some other way.
pub fn clear(id: &str) {
    let app = HSTRING::from(unsafe { sys::AUMID.to_string() }.unwrap_or_default());
    let _ = ToastNotificationManager::History().and_then(|h| h.RemoveGroupedTagWithId(&HSTRING::from(tag(id)), &HSTRING::from("games"), &app));
}

fn short(i: &Item) -> String {
    match i.offer.shop_name() {
        "Epic Games" => "Epic".into(),
        "a smaller store" => "its store".into(),
        n => n.trim_start_matches("the ").into(),
    }
}

/// One game: ask whether to claim it.
pub fn one(i: &Item, m: &Message) -> Result<()> {
    let link = format!("lootscout:claim?id={}", encode(&i.offer.id));
    let label = if i.offer.kind == Kind::Weekend { format!("See it on {}", short(i)) } else { format!("Claim on {}", short(i)) };
    show(m, &picture(i), &format!("{}{LATER}", button(&label, &link)), &tag(&i.offer.id), i.offer.end)
}

/// Several games: offer to show them.
pub fn many(first: &Item, m: &Message) -> Result<()> {
    show(m, &picture(first), &format!("{}{LATER}", button("Show me", "lootscout:open")), "several", None)
}

pub fn plain(m: &Message) -> Result<()> {
    show(m, "", LATER, "sample", None)
}

/// The claim was opened but never confirmed.
pub fn unsure(i: &Item, m: &Message) -> Result<()> {
    let id = encode(&i.offer.id);
    let buttons = button("Yes, got it", &format!("lootscout:got?id={id}")) + &button(&format!("Open {} again", short(i)), &format!("lootscout:claim?id={id}"));
    show(m, &picture(i), &buttons, &tag(&i.offer.id), i.offer.end)
}
