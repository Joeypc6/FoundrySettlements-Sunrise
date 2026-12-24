//! #688: a quarry's rows on its hut's home page: the layer worked, the progress, the stone left,
//! where it stands stopped, and pausing, the lowest layer and closing it.

use super::paper::{Row, Rows, Tone};
use super::registry::{self, Press};
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::mine_site::{self, Stop};
use crate::core::screens::{Click, Screen};
use crate::core::{mine_hazard, modules as m, quarry};
use crate::line;

pub(super) const PAUSE: u16 = 10;
const SHALLOWER: u16 = 11;
const DEEPER: u16 = 12;
const CLOSE: u16 = 13;
/// Layers one press moves the lowest layer by.
const STEP: u8 = 4;

fn num(n: impl ToString) -> Txt {
    Txt::lit(n.to_string())
}

pub(super) fn rows(b: &mut Rows, w: &Workplace) {
    let camp = b.camp;
    let Some(pit) = quarry::geometry(camp, w) else {
        return;
    };
    let site = mine_site::load(camp, w.id);
    let owner = registry::id_of(&super::hut::HOME);
    let button = |code: u16| Click::Custom {
        owner,
        code,
        arg: 0,
    };
    let depth = quarry::depth_of(&pit, &site);
    let (dug, total) = quarry::progress(&pit, &site);
    let finished = site.layer >= depth;
    b.push(Row::Header(Txt::key("ui.foundry_settlements.quarry_pit")));
    let state = if site.closed {
        Some("ui.foundry_settlements.quarry_closed")
    } else if finished {
        Some("ui.foundry_settlements.quarry_dug_out")
    } else if site.paused {
        Some("ui.foundry_settlements.quarry_paused")
    } else {
        None
    };
    if let Some(key) = state {
        b.push(Row::text(Txt::key(key), Tone::Muted));
    }
    b.push(Row::pair(
        Txt::key("ui.foundry_settlements.quarry_layer"),
        Txt::ratio(usize::from((site.layer + 1).min(depth)), usize::from(depth)),
    ));
    let pct = (dug * 100).checked_div(total).unwrap_or(0) as u8;
    b.push(Row::Meter {
        label: Txt::key("ui.foundry_settlements.quarry_progress"),
        value: Txt::lit(format!("{pct}%")),
        pct,
        tone: Tone::Ink,
    });
    b.push(Row::pair(
        Txt::key("ui.foundry_settlements.quarry_stone_left"),
        num(total - dug),
    ));
    for (_, at, stop) in &site.stops {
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
    for (item, n) in &site.finds {
        b.push(Row::pair(
            Txt::lit(m::item_name(item)),
            num(format!("x{n}")),
        ));
    }
    if site.closed {
        return;
    }
    if !finished {
        let label = if site.paused {
            "ui.foundry_settlements.quarry_resume"
        } else {
            "ui.foundry_settlements.quarry_pause"
        };
        b.button(
            None,
            Txt::key(label),
            None,
            button(PAUSE),
            true,
            site.paused,
        );
    }
    let lowest = Txt::Key {
        key: "ui.foundry_settlements.quarry_lowest".into(),
        args: vec![num(depth), num(pit.top - i32::from(depth) + 1)],
    };
    b.button(
        Some(lowest.clone()),
        Txt::key("ui.foundry_settlements.quarry_shallower"),
        None,
        button(SHALLOWER),
        depth > 1,
        false,
    );
    b.button(
        Some(lowest),
        Txt::key("ui.foundry_settlements.quarry_deeper"),
        None,
        button(DEEPER),
        depth < pit.depth,
        false,
    );
    if finished {
        let tip = Some(Txt::key("ui.foundry_settlements.quarry_close_tip"));
        let label = Txt::key("ui.foundry_settlements.quarry_close");
        b.button(None, label, tip, button(CLOSE), true, false);
    }
}

pub(super) fn press(camp: &mut Camp, press: &Press) -> Option<Screen> {
    let Some(wp) = super::mine::workplace(press.screen) else {
        return Some(press.screen);
    };
    let pit = camp
        .workplaces
        .iter()
        .find(|p| p.id == wp)
        .and_then(|p| quarry::geometry(camp, p));
    if let Some(pit) = pit {
        let mut site = mine_site::load(camp, wp);
        let depth = quarry::depth_of(&pit, &site);
        if !site.closed {
            match press.code {
                PAUSE => site.paused = !site.paused,
                SHALLOWER => site.lowest = depth.saturating_sub(STEP).max(1),
                DEEPER => {
                    let deeper = depth.saturating_add(STEP);
                    site.lowest = if deeper >= pit.depth { 0 } else { deeper };
                }
                CLOSE if site.layer >= depth => site.closed = true,
                _ => {}
            }
            mine_site::store(camp, site);
        }
    }
    Some(press.screen)
}
