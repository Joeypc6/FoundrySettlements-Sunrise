//! #434: the town hall's Events tab, the newest of the camp's random events first.

use super::paper::{Row, Tone};
use super::registry::{TabDef, Window};
use super::view::Txt;
use crate::core::event_log::{Entry, Outcome};
use crate::core::event_registry::LetterKind;
use crate::core::traders::DAY;

pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    "foundry:colony/events",
    "info",
    "ui.foundry_settlements.events_tab",
    990,
    17,
    |b, _| {
        let camp = b.camp;
        if camp.trade.events.log.is_empty() {
            b.push(Row::text(
                Txt::key("ui.foundry_settlements.events_empty"),
                Tone::Muted,
            ));
        }
        for entry in camp.trade.events.log.iter().rev() {
            let day = Txt::Key {
                key: "ui.foundry_settlements.events_day".into(),
                args: vec![Txt::lit((entry.at / DAY).to_string())],
            };
            let outcome = Txt::key(match entry.outcome {
                Outcome::Done => "ui.foundry_settlements.events_done",
                Outcome::Partial => "ui.foundry_settlements.events_partial",
            });
            b.push(Row::pair(day, outcome));
            let tone = match entry.kind {
                LetterKind::Good => Tone::Good,
                LetterKind::Bad => Tone::Bad,
                LetterKind::Neutral => Tone::Ink,
            };
            b.push(Row::text(text(entry), tone));
        }
    },
);

/// Shipped texts translate on the client; a datapack's shows its own fallback.
pub fn text(entry: &Entry) -> Txt {
    if let Some(letter) = &entry.letter {
        return if letter.key.starts_with("message.foundry_settlements.") {
            Txt::key(&letter.key)
        } else {
            Txt::lit(letter.fallback.clone())
        };
    }
    match entry.id.strip_prefix("foundry_settlements:") {
        Some(
            name @ ("crash" | "disease_outbreak" | "heart_attack" | "ransom_offer" | "refugee" | "visitor" | "wanderer"),
        ) => Txt::key(&format!("ui.foundry_settlements.event_name_{name}")),
        _ => Txt::lit(entry.id.clone()),
    }
}
