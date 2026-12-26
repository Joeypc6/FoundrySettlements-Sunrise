//! The orders and zones window: work orders, power grid, huts and zones; a hut window's Back leads here.

use super::paper::{Opt, Row, Rows, Tile, Tone};
use super::sheet::{Sheet, tab_of};
use super::view::{Body, Txt};
use crate::core::camp::ZoneKind;
use crate::core::line::coords;
use crate::core::screens::{Click, Screen, work_item};
use crate::core::{Line, hall};
use crate::line;

/// The zone kind's icon and name.
fn zone_icon(kind: ZoneKind) -> (&'static str, Line) {
    match kind {
        ZoneKind::Stockpile => ("minecraft:barrel", line!("screen.foundry_settlements.zone_stockpile", "Stockpile")),
        ZoneKind::Farm => ("minecraft:wheat_seeds", line!("screen.foundry_settlements.zone_farm", "Farm")),
        ZoneKind::Restricted => ("minecraft:red_concrete", line!("screen.foundry_settlements.zone_restricted", "Restricted")),
        ZoneKind::Forest => ("minecraft:oak_sapling", line!("screen.foundry_settlements.zone_forest", "Forest")),
        ZoneKind::Mine => ("minecraft:cobblestone", line!("screen.foundry_settlements.zone_mine", "Mine")),
        ZoneKind::Pasture => ("minecraft:lead", line!("screen.foundry_settlements.zone_pasture", "Pasture")),
    }
}

fn joined(parts: Vec<Txt>) -> Txt {
    Txt::Template { en: vec!["%s"; parts.len()].join(" - "), args: parts }
}

pub(super) fn page(mut b: Rows) -> Sheet {
    let camp = b.camp;
    let open = camp.orders.iter().filter(|o| !o.done).count();
    let about = Txt::from(line!("screen.foundry_settlements.work_orders_lore", "%s open orders: priority, cancel and builders", open));
    let view = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), Click::Open(Screen::WorkOrders(0))).tip(about);
    let count = Txt::Key { key: "ui.foundry_settlements.zones_orders_open".into(), args: vec![Txt::lit(open.to_string())] };
    b.entry("minecraft:writable_book", Txt::from(line!("screen.foundry_settlements.work_orders", "Work orders")), count, Tone::Muted, None, vec![view]);
    b.push(Row::Header(Txt::key("ui.foundry_settlements.zones_workplaces")));
    // A card per hut: a press opens it, the tooltip says the rest.
    let mut huts = Vec::new();
    for w in &camp.workplaces {
        let hut = hall::workplace_view(camp, w);
        let mut about = vec![Txt::from(line!("screen.foundry_settlements.workplace_lore", "Tier %s, %s of %s workers", w.tier, hut.workers.len(), hut.room))];
        if w.upgrading.is_some() {
            about.push(Txt::from(&hut.state));
        }
        about.push(Txt::from(coords(w.origin)));
        if !hut.style.is_empty() {
            about.push(Txt::lit(hut.style));
        }
        let title = Txt::from(line!("screen.foundry_settlements.workplace_name", "#%s %s", w.id, w.work.title_line()));
        let value = Txt::Key {
            key: "ui.foundry_settlements.zones_hut".into(),
            args: vec![Txt::lit(w.tier.to_string()), Txt::lit(hut.workers.len().to_string()), Txt::lit(hut.room.to_string())],
        };
        let tone = if hut.workers.is_empty() && hut.room > 0 { Tone::Bad } else { Tone::Ink };
        huts.push((Tile::new(work_item(w.work), title, value).tone(tone).tip(joined(about)), Click::Open(Screen::Hut(w.id))));
    }
    let others: Vec<_> = hall::huts(camp).into_iter().filter(|h| !camp.workplaces.iter().any(|w| w.origin == h.at)).collect();
    for hut in &others {
        huts.push((Tile::new("minecraft:bricks", Txt::from(&hut.title), Txt::from(&hut.state)).tip(Txt::from(coords(hut.at))), Click::Nothing));
    }
    b.tiles(2, huts);
    if camp.workplaces.is_empty() && others.is_empty() {
        b.empty("minecraft:bricks", "ui.foundry_settlements.zones_none_yet", "ui.foundry_settlements.zones_none_yet_hint");
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.zones_zones")));
    let mut zones = Vec::new();
    for z in &camp.zones {
        let (item, name) = zone_icon(z.kind);
        let title = match &z.name {
            Some(own) => line!("screen.foundry_settlements.zone_name", "#%s %s", z.id, own.clone()),
            None => line!("screen.foundry_settlements.zone_name", "#%s %s", z.id, name),
        };
        let side = |k: usize| z.max[k].abs_diff(z.min[k]) + 1;
        let bounds = Txt::from(line!("screen.foundry_settlements.zone_bounds", "From %s to %s", coords(z.min), coords(z.max)));
        zones.push((Tile::new(item, Txt::from(title), Txt::lit(format!("{} x {}", side(0), side(2)))).tip(bounds), Click::Nothing));
    }
    b.tiles(2, zones);
    if camp.zones.is_empty() {
        b.empty("minecraft:map", "ui.foundry_settlements.zones_none_marked", "ui.foundry_settlements.zones_none_marked_hint");
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.mining_targets")));
    let keep = |label: &str| Opt::new(Txt::lit(label), Click::MiningKeep).tip(Txt::key("ui.foundry_settlements.mining_keep_tip"));
    let least = Txt::from(line!("ui.foundry_settlements.mining_keep", "Cobblestone to keep: %s", camp.mining.keep_cobblestone));
    b.entry("minecraft:cobblestone", least, Txt::lit(""), Tone::Muted, None, vec![keep("-").right(), keep("+")]);
    b.entry("minecraft:iron_ore", Txt::key("ui.foundry_settlements.mining_ores"), Txt::lit(""), Tone::Muted, None, vec![Opt::switch(!camp.mining.skip_ores, Click::MiningOres)]);
    Sheet {
        title: Txt::from(line!("screen.foundry_settlements.orders_title", "%s - orders and zones", &camp.name)),
        sub: Txt::from(line!("ui.foundry_settlements.zones_sum", "Workplaces: %s, zones: %s", camp.workplaces.len(), camp.zones.len())),
        rows: b,
        tab: tab_of(Screen::Orders),
        row_h: 20,
        back: Screen::Camp,
        body: Body::Zones,
    }
}
