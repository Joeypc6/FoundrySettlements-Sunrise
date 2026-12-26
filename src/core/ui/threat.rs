//! #192: the colonist window's "When threatened" rows (drafting, its own response and the colony's default).
//! STORY2 (#882): the Events tab's rows on the settlement's threats, with its storyteller and difficulty.

use super::body::OVERVIEW;
use super::paper::{Opt, Row, Rows, Tile, Tone};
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

/// What the colonist does when enemies come: their own choice, and the colony's for everyone without one.
/// (Drafting stands at the top of the page.)
fn rows(b: &mut Rows, c: &Colonist) {
    let colony = b.camp.response;
    let default = Txt::Key { key: "ui.foundry_settlements.response_default".into(), args: vec![Txt::key(colony.name_key())] };
    let own = |r: crate::core::hostility::Response| Opt::new(Txt::key(r.name_key()), Click::Response { id: c.id, response: Some(r) }).marked(c.response == Some(r));
    let follow = Opt::new(Txt::key("ui.foundry_settlements.response_follow"), Click::Response { id: c.id, response: None }).tip(default).marked(c.response.is_none());
    b.choice(Txt::key("ui.foundry_settlements.response_own"), None, std::iter::once(follow).chain(Response::ALL.map(own)).collect());
    let tip = Txt::key("ui.foundry_settlements.response_colony_tip");
    let all = Response::ALL.map(|r| Opt::new(Txt::key(r.name_key()), Click::ColonyResponse(r)).tip(tip.clone()).marked(colony == r));
    b.choice(Txt::key("ui.foundry_settlements.response_colony"), Some(tip.clone()), all.into());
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
    let telling = camp.storyteller();
    let only = |ok: bool, o: Opt| if ok { o } else { o.ok_or(false, Txt::key("ui.foundry_settlements.story_leaders_only")) };
    let tellers = Storyteller::ALL.map(|teller| {
        let click = Click::Custom { owner, code: TELLER, arg: teller as u32 };
        only(manager, Opt::new(Txt::from(teller.title()), click).tip(Txt::key(teller.tip_key())).marked(teller == telling))
    });
    b.choice(Txt::key("ui.foundry_settlements.story_teller"), None, tellers.into());
    let level = camp.threat_level();
    let levels = ThreatLevel::ALL.map(|l| {
        let click = Click::Custom { owner, code: LEVEL, arg: l as u32 };
        only(manager, Opt::new(Txt::from(l.title()), click).tip(Txt::lit(format!("{}%", l.percent()))).marked(l == level))
    });
    b.choice(Txt::key("ui.foundry_settlements.threat_level"), Some(Txt::key("ui.foundry_settlements.threat_level_tip")), levels.into());
    let wanted = level.percent() as f32;
    let allowed = clamp_percent(rules, wanted);
    if allowed != wanted {
        b.push(Row::text(Txt::from(line!("ui.foundry_settlements.threat_clamped", "The server sets this settlement's threats to %s%%.", allowed as u32)), Tone::Muted));
    }
    let wealth = camp.story.wealth;
    // As a whole number: an empty settlement is worth 0, never -0.
    let worth = |n: f32| Txt::lit((n.round() as u64).to_string());
    let card = |icon: &str, key: &str, value: Txt| (Tile::new(icon, Txt::key(&format!("ui.foundry_settlements.{key}")), value), Click::Nothing);
    let part = |icon: &str, key: &str, n: f32| {
        let (tile, click) = card(icon, key, worth(n));
        (tile.tip(Txt::key("ui.foundry_settlements.wealth_part_tip")), click)
    };
    let adaptation = camp.story.adaptation;
    let share = (adaptation / ADAPT_MAX * 100.0).round().clamp(0.0, 100.0) as u8;
    let grown = Tile::new("minecraft:shield", Txt::key("ui.foundry_settlements.adaptation"), Txt::lit(format!("{:.0}%", adaptation * 100.0))).bar(share);
    b.tiles(3, vec![
        card("minecraft:gold_ingot", "wealth_total", worth(wealth.total())),
        card("minecraft:iron_sword", "raid_points", Txt::lit(camp.raid_points(1.0, now).to_string())),
        (grown.tip(Txt::key("ui.foundry_settlements.adaptation_tip")), Click::Nothing),
        part("minecraft:chest", "wealth_items", wealth.items),
        part("minecraft:bricks", "wealth_buildings", wealth.buildings),
        part("workers", "wealth_people", wealth.colonists_and_animals),
    ]);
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
