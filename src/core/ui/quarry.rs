//! #688: a quarry's rows on its hut's home page: the layer worked, the progress, the stone left,
//! where it stands stopped, and pausing, the lowest layer and closing it.

use super::paper::{Opt, Pill, Row, Rows, Tile, Tone};
use super::registry::{self, Press};
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::mine_site;
use crate::core::screens::{Click, Screen};
use crate::core::quarry;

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
    b.pills(state.map(|key| Pill::new(Txt::key(key), Tone::Off)).into_iter().collect());
    let share = |n: u64, of: u64| (n * 100).checked_div(of).unwrap_or(0).min(100) as u8;
    let layer = usize::from((site.layer + 1).min(depth));
    let dug_pct = share(dug as u64, total as u64);
    b.tiles(3, vec![
        (Tile::new("minecraft:ladder", Txt::key("ui.foundry_settlements.quarry_layer"), Txt::ratio(layer, usize::from(depth))).bar(share(layer as u64, depth.into())), Click::Nothing),
        (Tile::new("minecraft:iron_pickaxe", Txt::key("ui.foundry_settlements.quarry_progress"), Txt::lit(format!("{dug_pct}%"))).bar(dug_pct), Click::Nothing),
        (Tile::new("minecraft:stone", Txt::key("ui.foundry_settlements.quarry_stone_left"), num(total - dug)).bar(100 - dug_pct), Click::Nothing),
    ]);
    super::mine::stops(b, &site.stops);
    super::mine::finds(b, site.finds.iter().map(|(item, n)| (item.as_str(), u64::from(*n))));
    if site.closed {
        return;
    }
    if !finished {
        let label = if site.paused { "ui.foundry_settlements.quarry_resume" } else { "ui.foundry_settlements.quarry_pause" };
        b.choice(Txt::key("ui.foundry_settlements.quarry_digging"), None, vec![Opt::new(Txt::key(label), button(PAUSE)).marked(site.paused)]);
    }
    let lowest = Txt::Key { key: "ui.foundry_settlements.quarry_lowest".into(), args: vec![num(depth), num(pit.top - i32::from(depth) + 1)] };
    b.choice(lowest, None, vec![
        Opt::new(Txt::key("ui.foundry_settlements.quarry_shallower"), button(SHALLOWER)).ok_or(depth > 1, Txt::key("ui.foundry_settlements.quarry_least")),
        Opt::new(Txt::key("ui.foundry_settlements.quarry_deeper"), button(DEEPER)).ok_or(depth < pit.depth, Txt::key("ui.foundry_settlements.quarry_most")),
    ]);
    if finished {
        let close = Opt::new(Txt::key("ui.foundry_settlements.quarry_close"), button(CLOSE)).tip(Txt::key("ui.foundry_settlements.quarry_close_tip"));
        b.choice(Txt::key("ui.foundry_settlements.quarry_dug_out"), None, vec![close]);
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
