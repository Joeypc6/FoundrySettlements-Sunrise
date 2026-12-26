//! #434: the camp's log of random events, saved with the schedule and shown on the town hall's Events tab.

use super::event_registry::{EventDef, LetterKind};
use serde::{Deserialize, Serialize};

/// Most events a camp remembers.
pub const MAX_ENTRIES: usize = 30;
/// Longest datapack text kept per entry, so the save and the window stay small.
pub const MAX_TEXT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Every effect took hold.
    Done,
    /// At least one effect could not happen.
    Partial,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    pub key: String,
    pub fallback: String,
    /// What fills the `%s` of a shipped text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<LetterArg>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterArg {
    Text(String),
    /// A lang key, translated on the client.
    Key(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub at: u64,
    pub kind: LetterKind,
    pub letter: Option<Letter>,
    pub outcome: Outcome,
}

fn clip(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

impl Entry {
    pub fn of(def: &EventDef, at: u64, outcome: Outcome) -> Entry {
        let letter = def.letter.as_ref().map(|l| Letter {
            key: clip(&l.key),
            fallback: clip(l.fallback.as_deref().unwrap_or(&l.key)),
            args: Vec::new(),
        });
        Entry {
            id: clip(&def.id),
            at,
            kind: def.letter.as_ref().map(|l| l.kind).unwrap_or_default(),
            letter,
            outcome,
        }
    }
}

/// Appends `entry`, dropping the oldest past [`MAX_ENTRIES`]; the log is oldest first.
pub fn record(log: &mut Vec<Entry>, entry: Entry) {
    log.push(entry);
    let extra = log.len().saturating_sub(MAX_ENTRIES);
    log.drain(..extra);
}
