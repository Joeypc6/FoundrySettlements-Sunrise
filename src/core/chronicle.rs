//! The camp's chronicle for the town hall's "Recent events": what leaves no dated record anywhere
//! else (a building finished, a research done, raiders). Arrivals and deaths are already dated (a
//! colonist's `joined`, a memorial's `died`), so the overview reads those where they are.

use super::camp::Camp;
use serde::{Deserialize, Serialize};

/// The most entries a save keeps (the overview shows five).
pub const KEEP: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// A building order was finished (`name`: the blueprint).
    Built,
    /// A research was finished (`name`: its title).
    Researched,
    /// Raiders came (`name`: how many).
    Raid,
    /// A fire ended (`name`: how many blocks it burnt; FIRE-F5).
    Fire,
    Infestation,
    Boss,
    /// KIDNAP K7b: a rumour letter revealed a captive's outpost (`name`: the captive).
    Rumour,
    OldDanger(super::mobs::DangerKind),
    MobEvent(super::mobs::MobEventKind),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The game time it happened.
    pub at: u64,
    pub what: What,
    pub name: String,
}

impl Camp {
    /// Writes an event into the chronicle, dropping the oldest past [`KEEP`].
    pub fn chronicle_add(&mut self, what: What, name: impl Into<String>, at: u64) {
        self.chronicle.push(Entry { at, what, name: name.into() });
        let extra = self.chronicle.len().saturating_sub(KEEP);
        self.chronicle.drain(..extra);
    }
}
