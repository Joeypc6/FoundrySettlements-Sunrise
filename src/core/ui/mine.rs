//! #687: the mine building's rows on its hut's home page: its levels, where they stand stopped,
//! what was found, and the choice of the level to work.

use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press};
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::mine_shaft::{self, TUNNEL};
use crate::core::mine_site::{self, Stop};
use crate::core::screens::{Click, Screen};
use crate::core::{mine_hazard, modules as m};
use crate::line;

const CHOOSE: u16 = 1;

fn num(n: impl ToString) -> Txt {
    Txt::lit(n.to_string())
}

pub(super) fn rows(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let Some(shaft) = mine_shaft::geometry(camp, w) else {
        return;
    };
    let site = mine_site::load(camp, w.id);
    let owner = registry::id_of(&super::hut::HOME);
    let choose = |arg: u8| Click::Custom {
        owner,
        code: CHOOSE,
        arg: u32::from(arg),
    };
    b.push(Row::Header(Txt::key("ui.foundry_settlements.mine_levels")));
    let tip = Some(Txt::key("ui.foundry_settlements.mine_in_order_tip"));
    b.button(
        None,
        Txt::key("ui.foundry_settlements.mine_in_order"),
        tip,
        choose(0),
        true,
        site.chosen == 0,
    );
    for level in 1..=shaft.levels {
        let slices = site
            .reached
            .get(usize::from(level - 1))
            .copied()
            .unwrap_or(0);
        let lead = Txt::Key {
            key: "ui.foundry_settlements.mine_level_row".into(),
            args: vec![
                num(level),
                num(shaft.level_y(level)),
                num(slices),
                num(TUNNEL * 3),
            ],
        };
        b.button(
            Some(lead),
            Txt::key("ui.foundry_settlements.mine_work"),
            None,
            choose(level),
            true,
            site.chosen == level,
        );
        for (_, at, stop) in site.stops.iter().filter(|s| s.0 == level) {
            let [x, y, z] = *at;
            let why = match stop {
                Stop::Hazard(hazard) => mine_hazard::notice(*hazard, *at),
                Stop::Built => line!(
                    "ui.foundry_settlements.mine_stopped_built",
                    "Stopped at something built (%s %s %s)",
                    x,
                    y,
                    z
                ),
            };
            b.push(Row::text(Txt::from(why), Tone::Bad));
        }
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.mine_finds")));
    if site.finds.is_empty() {
        b.push(Row::text(
            Txt::key("ui.foundry_settlements.mine_no_finds"),
            Tone::Muted,
        ));
    }
    for (item, n) in &site.finds {
        b.push(Row::pair(
            Txt::lit(m::item_name(item)),
            num(format!("x{n}")),
        ));
    }
}

/// The workplace of a hut window's screen.
pub(super) fn workplace(screen: Screen) -> Option<u32> {
    match screen {
        Screen::Hut(wp) | Screen::HutTab(wp, _) | Screen::Tab { target: wp, .. } => Some(wp),
        _ => None,
    }
}

/// The hut home page's own clicks: the mine's level and the quarry's buttons.
pub(super) fn press(camp: &mut Camp, press: &Press) -> Option<Screen> {
    if press.code >= super::quarry::PAUSE {
        return super::quarry::press(camp, press);
    }
    let Some(wp) = workplace(press.screen) else {
        return Some(press.screen);
    };
    let shaft = camp
        .workplaces
        .iter()
        .find(|p| p.id == wp)
        .and_then(|p| mine_shaft::geometry(camp, p));
    if let (CHOOSE, Some(shaft), Ok(level)) = (press.code, shaft, u8::try_from(press.arg)) {
        if level <= shaft.levels {
            mine_shaft::choose_level(camp, wp, level);
        }
    }
    Some(press.screen)
}
