//! #192: the colonist window's "When threatened" rows (drafting, its own response and the colony's default).

use super::body::OVERVIEW;
use super::paper::Rows;
use super::registry::{SectionDef, TabCtx};
use super::view::Txt;
use crate::core::camp::Colonist;
use crate::core::hostility::Response;
use crate::core::screens::Click;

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
    let tip = Txt::key("ui.foundry_settlements.draft_tip");
    let name = Txt::key(if c.drafted { "status.foundry_settlements.drafted" } else { "ui.foundry_settlements.draft_state" });
    b.button(Some(name), draft, Some(tip), Click::Draft { id: c.id, on: !c.drafted }, true, c.drafted);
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
