//! #449: the Events tab's rows that answer an open faction demand.

use super::paper::{Row, Rows, Tone};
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
    b.push(Row::text(
        Txt::from(faction_demand::describe(camp, d)),
        Tone::Bad,
    ));
    if d.refused {
        b.push(Row::text(
            Txt::key("ui.foundry_settlements.demand_refused"),
            Tone::Bad,
        ));
        return;
    }
    let hours = d.left.div_ceil(DAY / 24);
    b.push(Row::text(
        Txt::from(line!(
            "ui.foundry_settlements.demand_hours",
            "%s hours to answer.",
            hours
        )),
        Tone::Muted,
    ));
    for (code, key) in [
        (GIVE, "ui.foundry_settlements.demand_give"),
        (REFUSE, "ui.foundry_settlements.demand_refuse"),
    ] {
        b.button(
            None,
            Txt::key(key),
            None,
            Click::Custom {
                owner,
                code,
                arg: d.serial,
            },
            true,
            false,
        );
    }
}

pub fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    if camp.can(p.player, Action::ManageHuts) && matches!(p.code, GIVE | REFUSE) {
        faction_demand::answer(camp, p.arg, p.code == GIVE);
    }
    Some(p.screen)
}
