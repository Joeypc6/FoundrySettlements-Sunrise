//! #449: the town hall tab that answers a faction demand, shown only while one is open.

use super::paper::{Row, Tone};
use super::registry::{self, Press, TabDef, Window};
use super::view::Txt;
use crate::core::camp::Camp;
use crate::core::faction_demand;
use crate::core::permissions::Action;
use crate::core::screens::{Click, Screen};
use crate::core::traders::DAY;
use crate::line;

pub const GIVE: u16 = 1;
pub const REFUSE: u16 = 2;
const ID: &str = "foundry:colony/faction_demand";

pub const TAB: TabDef = TabDef::rows(
    Window::Colony,
    ID,
    "requests",
    "ui.foundry_settlements.demand_tab",
    991,
    17,
    |b, _| {
        let camp = b.camp;
        let Some(d) = camp.trade.events.demand.as_ref() else {
            b.push(Row::text(
                Txt::key("ui.foundry_settlements.demand_none"),
                Tone::Muted,
            ));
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
        let Some(owner) = registry::tab_id(ID) else {
            return;
        };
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
    },
)
.visible(|x| x.camp.trade.events.demand.is_some())
.on_click(press);

fn press(camp: &mut Camp, p: &Press) -> Option<Screen> {
    if camp.can(p.player, Action::ManageHuts) && matches!(p.code, GIVE | REFUSE) {
        faction_demand::answer(camp, p.arg, p.code == GIVE);
    }
    Some(p.screen)
}
