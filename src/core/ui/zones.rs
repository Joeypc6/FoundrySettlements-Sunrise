//! The orders and zones window: work orders, power grid, huts and zones; a hut window's Back leads here.

use super::paper::{Row, RowButton, Rows, Tone};
use super::sheet::{Sheet, goods, tab_of};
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
    b.button(
        None,
        Txt::from(line!("screen.foundry_settlements.work_orders", "Work orders")),
        Some(Txt::from(line!("screen.foundry_settlements.work_orders_lore", "%s open orders: priority, cancel and builders", open))),
        Click::Open(Screen::WorkOrders(0)),
        true,
        false,
    );
    b.push(Row::Header(Txt::key("ui.foundry_settlements.zones_workplaces")));
    for w in &camp.workplaces {
        let hut = hall::workplace_view(camp, w);
        let mut sub = vec![Txt::from(line!("screen.foundry_settlements.workplace_lore", "Tier %s, %s of %s workers", w.tier, hut.workers.len(), hut.room))];
        if w.upgrading.is_some() {
            sub.push(Txt::from(&hut.state));
        }
        sub.push(Txt::from(coords(w.origin)));
        if !hut.style.is_empty() {
            sub.push(Txt::lit(hut.style));
        }
        let row = Row::Goods {
            icon: work_item(w.work).to_owned(),
            title: Txt::from(line!("screen.foundry_settlements.workplace_name", "#%s %s", w.id, w.work.title_line())),
            sub: joined(sub),
            value: Txt::lit(""),
            tone: Tone::Muted,
            buttons: vec![RowButton { label: Txt::key("ui.foundry_settlements.sheet_open"), tip: None, right: false, enabled: true, marked: false }],
            tip: None,
        };
        b.act(row, Click::Open(Screen::Hut(w.id)));
    }
    let others: Vec<_> = hall::huts(camp).into_iter().filter(|h| !camp.workplaces.iter().any(|w| w.origin == h.at)).collect();
    for hut in &others {
        b.push(goods("minecraft:bricks", Txt::from(&hut.title), joined(vec![Txt::from(&hut.state), Txt::from(coords(hut.at))]), Txt::lit("")));
    }
    if camp.workplaces.is_empty() && others.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.zones_no_workplaces"), Tone::Muted));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.zones_zones")));
    for z in &camp.zones {
        let (item, name) = zone_icon(z.kind);
        let title = match &z.name {
            Some(own) => line!("screen.foundry_settlements.zone_name", "#%s %s", z.id, own.clone()),
            None => line!("screen.foundry_settlements.zone_name", "#%s %s", z.id, name),
        };
        b.push(goods(
            item,
            Txt::from(title),
            Txt::from(line!("screen.foundry_settlements.zone_bounds", "From %s to %s", coords(z.min), coords(z.max))),
            Txt::lit(""),
        ));
    }
    if camp.zones.is_empty() {
        b.push(Row::text(Txt::key("ui.foundry_settlements.zones_no_zones"), Tone::Muted));
    }
    b.push(Row::Header(Txt::key("ui.foundry_settlements.mining_targets")));
    b.button(
        None,
        Txt::from(line!("ui.foundry_settlements.mining_keep", "Cobblestone to keep: %s", camp.mining.keep_cobblestone)),
        Some(Txt::key("ui.foundry_settlements.mining_keep_tip")),
        Click::MiningKeep,
        true,
        false,
    );
    let ores = if camp.mining.skip_ores {
        line!("ui.foundry_settlements.mining_ores_off", "Mine ores: no")
    } else {
        line!("ui.foundry_settlements.mining_ores_on", "Mine ores: yes")
    };
    b.button(None, Txt::from(ores), None, Click::MiningOres, true, false);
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
