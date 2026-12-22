//! PVP2: the colony window's raid rows: opt-in, party, targets and recall.

use super::paper::{Row, Rows, Tone};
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
    let toggle = Txt::key(if opted { "ui.foundry_settlements.pvp_opt_out" } else { "ui.foundry_settlements.pvp_opt_in" });
    b.button(Some(state), toggle, None, Click::Pvp(PvpClick::OptIn(!opted)), true, opted);
    if let Some(raid) = &camp.pvp.outgoing {
        let key = match raid.phase {
            PvpPhase::Marching => "ui.foundry_settlements.pvp_marching",
            PvpPhase::Arrived => "ui.foundry_settlements.pvp_at_target",
            PvpPhase::Returning => "ui.foundry_settlements.pvp_returning",
        };
        let text = Txt::Key { key: key.into(), args: vec![Txt::lit(raid.target_name.clone()), Txt::lit(raid.party.len().to_string())] };
        b.push(Row::text(text, Tone::Ink));
        let recall = Txt::key("ui.foundry_settlements.pvp_recall");
        b.button(None, recall, None, Click::Pvp(PvpClick::Recall), raid.phase != PvpPhase::Returning, false);
        return;
    }
    for i in (0..camp.colonists.len()).filter(|&i| camp.pvp_candidate(i)).take(MAX_PARTY_ROWS) {
        let c = &camp.colonists[i];
        let picked = camp.rt.pvp.party.contains(&c.id);
        let label = Txt::key(if picked { "ui.foundry_settlements.pvp_picked" } else { "ui.foundry_settlements.pvp_pick" });
        b.button(Some(Txt::from(&camp.shown_name(c))), label, None, Click::Pvp(PvpClick::Toggle(c.id)), true, picked);
    }
    for target in camp.rt.pvp.targets.iter().take(MAX_TARGET_ROWS) {
        let tip = target.refusal.map(|r| Txt::from(r.line()));
        let click = Click::Pvp(PvpClick::Launch { owner: target.owner, name: target.name.clone() });
        let ok = target.refusal.is_none() && !camp.rt.pvp.party.is_empty();
        b.button(Some(Txt::lit(target.name.clone())), Txt::key("ui.foundry_settlements.pvp_launch"), tip, click, ok, false);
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
