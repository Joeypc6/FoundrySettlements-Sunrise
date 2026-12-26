//! #434: the town hall's Events tab, the newest of the camp's random events first.

use super::faction_demand;
use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press, TabDef, Window};
use super::threat;
use super::view::Txt;
use crate::core::event_log::{Entry, LetterArg, Outcome};
use crate::core::Work;
use crate::core::caravan::eligible_colonist;
use crate::core::event_registry::LetterKind;
use crate::core::kidnap::faction_title;
use crate::core::camp::Camp;
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::line;

const ID: &str = "foundry:colony/events";

pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    ID,
    "info",
    "ui.foundry_settlements.events_tab",
    990,
    17,
    |b, _| {
        let camp = b.camp;
        if let Some(owner) = registry::tab_id(ID) {
            faction_demand::rows(b, owner);
        }
        peace_talks(b);
        if let Some(owner) = registry::tab_id(ID) {
            threat::story_rows(b, owner);
        }
        if camp.trade.events.log.is_empty() {
            b.push(Row::text(
                Txt::key("ui.foundry_settlements.events_empty"),
                Tone::Muted,
            ));
        }
        for entry in camp.trade.events.log.iter().rev() {
            let day = Txt::Key {
                key: "ui.foundry_settlements.events_day".into(),
                args: vec![Txt::lit((entry.at / DAY + 1).to_string())],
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
)
.on_click(press);

fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    match p.code {
        threat::TELLER | threat::LEVEL => threat::story_press(camp, p),
        _ => faction_demand::press(camp, p),
    }
}

pub(super) fn peace_talks(b: &mut Rows<'_>) {
    let camp = b.camp;
    let now = camp.rt.last_tick.unwrap_or(0);
    let Some(open) = camp.trade.events.peace_talks.filter(|i| now < i.until) else { return };
    let title = faction_title(camp, open.faction);
    let days = (open.until - now).div_ceil(DAY);
    b.push(Row::text(Txt::from(line!("ui.foundry_settlements.peace_open", "%s wait for a negotiator (%s days left).", title, days)), Tone::Ink));
    for c in camp.colonists.iter().filter(|c| eligible_colonist(camp, c, now)) {
        let label = Txt::from(line!("ui.foundry_settlements.peace_send", "Send %s (Social %s)", c.name.clone(), c.skill(Work::Warden)));
        b.button(None, label, None, Click::SendNegotiator { id: c.id }, true, false);
    }
}

/// Shipped texts translate on the client; a datapack's shows its own fallback.
pub fn text(entry: &Entry) -> Txt {
    if let Some(letter) = &entry.letter {
        return if letter.key.starts_with("message.foundry_settlements.") {
            let args = letter.args.iter().map(|a| match a {
                LetterArg::Text(s) => Txt::lit(s.clone()),
                LetterArg::Key(k) => Txt::key(k),
            });
            Txt::Key { key: letter.key.as_str().into(), args: args.collect() }
        } else {
            Txt::lit(letter.fallback.clone())
        };
    }
    match entry.id.strip_prefix("foundry_settlements:") {
        Some(
            name @ ("crash" | "peace_talks" | "disease_outbreak" | "heart_attack" | "ransom_offer" | "refugee" | "visitor" | "wanderer"),
        ) => Txt::key(&format!("ui.foundry_settlements.event_name_{name}")),
        _ => Txt::lit(entry.id.clone()),
    }
}
