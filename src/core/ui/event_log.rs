//! #434: the town hall's Events tab, the newest of the camp's random events first.

use super::faction_demand;
use super::paper::{Opt, Rows, Tone};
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
    "minecraft:bell",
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
            b.empty("minecraft:bell", "ui.foundry_settlements.events_empty", "ui.foundry_settlements.events_empty_hint");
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
            // What happened, and below it the day; good and bad news by the icon and the day's colour.
            let (icon, tone) = match entry.kind {
                LetterKind::Good => ("icon_check", Tone::Good),
                LetterKind::Bad => ("minecraft:tnt", Tone::Bad),
                LetterKind::Neutral => ("minecraft:paper", Tone::Muted),
            };
            let when = Txt::Template { en: "%s - %s".into(), args: vec![day, outcome] };
            b.entry(icon, text(entry), when, tone, None, Vec::new());
        }
    },
)
.group(registry::Group::Home)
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
    let open = Txt::from(line!("ui.foundry_settlements.peace_open", "%s wait for a negotiator (%s days left).", title, days));
    b.entry("minecraft:white_banner", open, Txt::key("ui.foundry_settlements.peace_hint"), Tone::Muted, None, Vec::new());
    for c in camp.colonists.iter().filter(|c| eligible_colonist(camp, c, now)) {
        let skill = Txt::Key { key: "ui.foundry_settlements.peace_skill".into(), args: vec![Txt::lit(c.skill(Work::Warden).to_string())] };
        let tip = Txt::from(line!("ui.foundry_settlements.peace_send", "Send %s (Social %s)", c.name.clone(), c.skill(Work::Warden)));
        let send = Opt::new(Txt::key("ui.foundry_settlements.peace_send_short"), Click::SendNegotiator { id: c.id }).tip(tip);
        b.entry(super::state::face(c.mood), Txt::lit(c.name.clone()), skill, Tone::Muted, None, vec![send]);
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
