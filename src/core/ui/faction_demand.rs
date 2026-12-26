//! #449: the Events tab's rows that answer an open faction demand.

use super::paper::{Opt, Rows, Tone};
use super::registry::{Press, TabId};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::faction_demand;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::line;

pub const GIVE: u16 = 1;
pub const REFUSE: u16 = 2;

/// Adds nothing without an open demand.
pub fn rows(b: &mut Rows<'_>, owner: TabId) {
    let camp = b.camp;
    let Some(d) = camp.trade.events.demand.as_ref() else {
        return;
    };
    let what = Txt::from(faction_demand::describe(camp, d));
    if d.refused {
        b.entry("minecraft:iron_sword", what, Txt::key("ui.foundry_settlements.demand_refused"), Tone::Bad, None, Vec::new());
        return;
    }
    let hours = Txt::from(line!("ui.foundry_settlements.demand_hours", "%s hours to answer.", d.left.div_ceil(DAY / 24)));
    let answer = |code, key: &str| Opt::new(Txt::key(key), Click::Custom { owner, code, arg: d.serial });
    b.entry("minecraft:iron_sword", what, hours, Tone::Bad, None, vec![
        answer(REFUSE, "ui.foundry_settlements.demand_refuse"),
        answer(GIVE, "ui.foundry_settlements.demand_give"),
    ]);
}

pub fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    if camp.can(p.player, Action::ManageHuts) && matches!(p.code, GIVE | REFUSE) {
        faction_demand::answer(camp, p.arg, p.code == GIVE);
    }
    Some(p.screen)
}
