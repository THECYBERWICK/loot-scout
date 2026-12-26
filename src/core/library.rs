//! What the user already owns, as the stores' own apps record it on this PC.
use std::collections::{HashMap, HashSet};

/// Titles compare by letters and digits only, so "Train Sim World® 7: X" is "Train Sim World 7 X".
pub fn key(title: &str) -> String {
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[derive(Default)]
pub struct Library {
    /// Steam apps, add-ons included.
    pub apps: HashSet<u32>,
    pub packages: HashSet<u32>,
    /// Epic games and when each was added.
    epic: HashMap<String, i64>,
}

impl Library {
    pub fn owns_app(&self, app: u32) -> bool {
        self.apps.contains(&app)
    }
    pub fn owns_package(&self, package: u32) -> bool {
        self.packages.contains(&package)
    }
    pub fn add_epic(&mut self, title: &str, since: i64) {
        self.epic.insert(key(title), since);
    }
    pub fn epic_since(&self, title: &str) -> Option<i64> {
        self.epic.get(&key(title)).copied()
    }
}
