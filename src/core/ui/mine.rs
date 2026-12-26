//! #687: the mine building's rows on its hut's home page: its levels, where they stand stopped,
//! what was found, and the choice of the level to work.

use super::paper::{Opt, Row, Rows, Tile, Tone};
use super::registry::{self, Press};
use super::view::Txt;
use crate::core::camp::{Camp, Workplace};
use crate::core::mine_shaft::{self, TUNNEL};
use crate::core::mine_site::{self, Stop};
use crate::core::screens::{Click, Screen};
use crate::core::mine_hazard;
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
    // The level being worked: all in turn, or one of them; the cards show how far each is dug.
    let mut options = vec![Opt::new(Txt::key("ui.foundry_settlements.mine_all"), choose(0)).tip(Txt::key("ui.foundry_settlements.mine_in_order_tip")).marked(site.chosen == 0)];
    let mut cards = Vec::new();
    for level in 1..=shaft.levels {
        let slices = site.reached.get(usize::from(level - 1)).copied().unwrap_or(0);
        let about = Txt::Key { key: "ui.foundry_settlements.mine_level_row".into(), args: vec![num(level), num(shaft.level_y(level)), num(slices), num(TUNNEL * 3)] };
        options.push(Opt::new(num(level), choose(level)).tip(about).marked(site.chosen == level));
        let name = Txt::Key { key: "ui.foundry_settlements.mine_level".into(), args: vec![num(level), num(shaft.level_y(level))] };
        let share = (i32::from(slices) * 100 / (TUNNEL * 3)).clamp(0, 100) as u8;
        cards.push((Tile::new(if site.chosen == level { "icon_check" } else { "minecraft:stone_pickaxe" }, name, Txt::ratio(slices, TUNNEL * 3)).bar(share), Click::Nothing));
    }
    b.choice(Txt::key("ui.foundry_settlements.mine_work"), Some(Txt::key("ui.foundry_settlements.mine_in_order_tip")), options);
    b.tiles(3, cards);
    stops(b, &site.stops);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.mine_finds")));
    if site.finds.is_empty() {
        b.empty("minecraft:raw_iron", "ui.foundry_settlements.mine_no_finds", "ui.foundry_settlements.mine_no_finds_hint");
    }
    finds(b, site.finds.iter().map(|(item, n)| (item.as_str(), u64::from(*n))));
}

/// Where the digging stands stopped, and why.
pub(super) fn stops<'s>(b: &mut Rows, stops: impl IntoIterator<Item = &'s (u8, crate::core::Pos, Stop)>) {
    for (_, at, stop) in stops {
        let [x, y, z] = *at;
        let why = match stop {
            Stop::Hazard(hazard) => mine_hazard::notice(*hazard, *at),
            Stop::Built => line!("ui.foundry_settlements.mine_stopped_built", "Stopped at something built (%s %s %s)", x, y, z),
        };
        b.entry("minecraft:barrier", Txt::from(why), Txt::lit(""), Tone::Bad, None, Vec::new());
    }
}

/// What was dug up, a card a kind.
pub(super) fn finds<'i>(b: &mut Rows, found: impl Iterator<Item = (&'i str, u64)>) {
    b.tiles(3, found.map(|(item, n)| (Tile::new(item, Txt::item(item), num(format!("x{n}"))), Click::Nothing)).collect());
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
