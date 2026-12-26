//! PVP2: the colony window's raid rows: opt-in, party, targets and recall.

use super::paper::{Opt, Rows, Tone};
use super::registry::{SectionDef, TabCtx};
use super::sheet;
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::pvp::{Ask, PvpPhase};
use crate::core::screens::{Click, Screen};
use crate::core::ColonistId;

const MAX_PARTY_ROWS: usize = 32;
const MAX_TARGET_ROWS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PvpClick {
    OptIn(bool),
    Toggle(ColonistId),
    Launch { owner: u128, name: String },
    Recall,
}

pub const SECTION: SectionDef = SectionDef {
    tab: sheet::ROSTER.id,
    order: 100,
    header: Some("ui.foundry_settlements.pvp_header"),
    visible: |x: &TabCtx| x.camp.rt.rules.pvp_raids_enabled,
    build: |b, x| rows(b, x.camp),
};

fn rows(b: &mut Rows, camp: &Camp) {
    let opted = camp.pvp.pvp_opt_in;
    let state = Txt::key(if opted { "ui.foundry_settlements.pvp_opted_in" } else { "ui.foundry_settlements.pvp_opted_out" });
    b.entry("minecraft:iron_sword", state, Txt::key("ui.foundry_settlements.pvp_about"), Tone::Muted, None, vec![Opt::switch(opted, Click::Pvp(PvpClick::OptIn(!opted)))]);
    if let Some(raid) = &camp.pvp.outgoing {
        let key = match raid.phase {
            PvpPhase::Marching => "ui.foundry_settlements.pvp_marching",
            PvpPhase::Arrived => "ui.foundry_settlements.pvp_at_target",
            PvpPhase::Returning => "ui.foundry_settlements.pvp_returning",
        };
        let text = Txt::Key { key: key.into(), args: vec![Txt::lit(raid.target_name.clone()), Txt::lit(raid.party.len().to_string())] };
        let home = Txt::key("ui.foundry_settlements.pvp_heading_home");
        let recall = Opt::new(Txt::key("ui.foundry_settlements.pvp_recall"), Click::Pvp(PvpClick::Recall)).ok_or(raid.phase != PvpPhase::Returning, home);
        b.entry("minecraft:white_banner", text, Txt::lit(""), Tone::Muted, None, vec![recall]);
        return;
    }
    // Everyone who may go, by name: a press picks them or leaves them at home.
    let party: Vec<Opt> = (0..camp.colonists.len())
        .filter(|&i| camp.pvp_candidate(i))
        .take(MAX_PARTY_ROWS)
        .map(|i| {
            let c = &camp.colonists[i];
            let picked = camp.rt.pvp.party.contains(&c.id);
            let tip = Txt::key(if picked { "ui.foundry_settlements.pvp_picked" } else { "ui.foundry_settlements.pvp_pick" });
            Opt::new(Txt::from(&camp.shown_name(c)), Click::Pvp(PvpClick::Toggle(c.id))).tip(tip).marked(picked)
        })
        .collect();
    if party.is_empty() {
        b.choice(Txt::key("ui.foundry_settlements.pvp_nobody"), None, Vec::new());
    } else {
        b.choice(Txt::key("ui.foundry_settlements.pvp_party"), None, party);
    }
    for target in camp.rt.pvp.targets.iter().take(MAX_TARGET_ROWS) {
        let why = target.refusal.map(|r| Txt::from(r.line())).or_else(|| camp.rt.pvp.party.is_empty().then(|| Txt::key("message.foundry_settlements.pvp_empty_party")));
        let click = Click::Pvp(PvpClick::Launch { owner: target.owner, name: target.name.clone() });
        let sub = target.refusal.map_or_else(|| Txt::lit(""), |r| Txt::from(r.line()));
        let raid = Opt::new(Txt::key("ui.foundry_settlements.pvp_launch"), click).ok_or(why.is_none(), why.unwrap_or_else(|| Txt::lit("")));
        b.entry("minecraft:red_banner", Txt::lit(target.name.clone()), sub, Tone::Muted, None, vec![raid]);
    }
}

pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &PvpClick) -> Option<Screen> {
    match click {
        PvpClick::OptIn(on) => camp.rt.pvp.asks.push(Ask::OptIn(*on)),
        PvpClick::Toggle(id) => camp.pvp_toggle_member(*id),
        PvpClick::Launch { owner, name } => camp.rt.pvp.asks.push(Ask::Launch { owner: *owner, name: name.clone() }),
        PvpClick::Recall => camp.rt.pvp.asks.push(Ask::Recall),
    }
    Some(screen)
}
