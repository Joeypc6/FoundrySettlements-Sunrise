//! #192: the colonist window's "When threatened" rows (drafting, its own response and the colony's default).
//! STORY2 (#882): the Events tab's rows on the settlement's threats, with its storyteller and difficulty.

use super::body::OVERVIEW;
use super::paper::{Row, Rows, Tone};
use super::registry::{Press, SectionDef, TabCtx, TabId};
use super::view::Txt;
use crate::core::camp::{Camp, Colonist};
use crate::core::hostility::Response;
use crate::core::screens::{Click, Screen};
use crate::core::storyteller::{ADAPT_MAX, Storyteller, ThreatLevel, clamp_percent};
use crate::line;

/// The Events tab's button codes, after the faction demand's.
pub const TELLER: u16 = 3;
pub const LEVEL: u16 = 4;

pub const THREAT: SectionDef = SectionDef {
    tab: OVERVIEW.id,
    order: 100,
    header: Some("ui.foundry_settlements.response_header"),
    visible: |x: &TabCtx| x.colonist().is_some_and(|c| c.prisoner.is_none()),
    build: |b, x| {
        if let Some(c) = x.colonist() {
            rows(b, c)
        }
    },
};

fn rows(b: &mut Rows, c: &Colonist) {
    let draft = Txt::key(if c.drafted { "ui.foundry_settlements.undraft" } else { "ui.foundry_settlements.draft" });
    let barred = !c.drafted && c.incapable_of_violence();
    let tip = Txt::key(if barred { "message.foundry_settlements.draft_no_violence" } else { "ui.foundry_settlements.draft_tip" });
    let name = Txt::key(if c.drafted { "status.foundry_settlements.drafted" } else { "ui.foundry_settlements.draft_state" });
    b.button(Some(name), draft, Some(tip), Click::Draft { id: c.id, on: !c.drafted }, !barred, c.drafted);
    let colony = b.camp.response;
    let default = Txt::Key { key: "ui.foundry_settlements.response_default".into(), args: vec![Txt::key(colony.name_key())] };
    let choices = std::iter::once((None, default)).chain(Response::ALL.map(|r| (Some(r), Txt::key(r.name_key()))));
    for (response, name) in choices {
        let chosen = c.response == response;
        let label = Txt::key(if chosen { "ui.foundry_settlements.outfit_chosen" } else { "ui.foundry_settlements.outfit_choose" });
        b.button(Some(name), label, None, Click::Response { id: c.id, response }, !chosen, chosen);
    }
    let tip = Txt::key("ui.foundry_settlements.response_colony_tip");
    b.button(Some(Txt::key("ui.foundry_settlements.response_colony")), Txt::key(colony.name_key()), Some(tip), Click::ColonyResponse(colony.next()), true, false);
}

/// The settlement's wealth, raid points, adaptation, storyteller and difficulty; nothing with the rule off.
pub fn story_rows(b: &mut Rows, owner: TabId) {
    let camp = b.camp;
    let rules = &camp.rt.rules;
    if !rules.storyteller {
        return;
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    let manager = camp.is_manager(b.viewer);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.story_header")));
    let wealth = camp.story.wealth;
    for (key, worth) in [
        ("ui.foundry_settlements.wealth_items", wealth.items),
        ("ui.foundry_settlements.wealth_buildings", wealth.buildings),
        ("ui.foundry_settlements.wealth_people", wealth.colonists_and_animals),
        ("ui.foundry_settlements.wealth_total", wealth.total()),
    ] {
        b.push(Row::pair(Txt::key(key), Txt::lit((worth.round() as u64).to_string())));
    }
    b.push(Row::pair(Txt::key("ui.foundry_settlements.raid_points"), Txt::lit(camp.raid_points(1.0, now).to_string())));
    let adaptation = camp.story.adaptation;
    b.push(Row::Meter {
        label: Txt::key("ui.foundry_settlements.adaptation"),
        value: Txt::lit(format!("{:.0}%", adaptation * 100.0)),
        pct: (adaptation / ADAPT_MAX * 100.0).round().clamp(0.0, 100.0) as u8,
        tone: Tone::Ink,
    });
    let telling = camp.storyteller();
    for teller in Storyteller::ALL {
        let chosen = teller == telling;
        let label = Txt::key(if chosen { "ui.foundry_settlements.outfit_chosen" } else { "ui.foundry_settlements.outfit_choose" });
        let click = Click::Custom { owner, code: TELLER, arg: teller as u32 };
        b.button(Some(Txt::from(teller.title())), label, Some(Txt::key(teller.tip_key())), click, manager && !chosen, chosen);
    }
    let level = camp.threat_level();
    let click = Click::Custom { owner, code: LEVEL, arg: level.next() as u32 };
    b.button(Some(Txt::key("ui.foundry_settlements.threat_level")), Txt::from(level.title()), Some(Txt::key("ui.foundry_settlements.threat_level_tip")), click, manager, false);
    let wanted = level.percent() as f32;
    let allowed = clamp_percent(rules, wanted);
    if allowed != wanted {
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.threat_clamped", "The server sets this settlement's threats to %s%%.", allowed as u32)), Tone::Muted));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.events_tab")));
}

/// Only the owner and officers choose, whatever else a rank was given.
pub fn story_press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    if camp.is_manager(p.player) && camp.rt.rules.storyteller {
        let now = camp.rt.last_tick.unwrap_or(0);
        match (p.code, p.arg as usize) {
            (TELLER, i) => {
                if let Some(&teller) = Storyteller::ALL.get(i) {
                    camp.choose_storyteller(teller, now);
                }
            }
            (LEVEL, i) => camp.story.level = ThreatLevel::ALL.get(i).copied().or(camp.story.level),
            _ => {}
        }
    }
    Some(p.screen)
}
