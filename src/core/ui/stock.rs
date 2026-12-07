//! The stock window (MineColonies' warehouse stock list): what the stockpile holds, most first, each
//! item with its icon and count.

use super::paper::{Row, Rows, Tone};
use super::sheet::{Sheet, goods, tab_of};
use super::view::{Body, Txt};
use crate::core::modules::item_name;
use crate::core::screens::{Live, Screen};
use crate::line;

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let camp = b.camp;
    let mut items: Vec<(&String, &u32)> = live.stock.iter().filter(|(_, n)| **n > 0).collect();
    items.sort_by(|a, c| c.1.cmp(a.1).then(a.0.cmp(c.0)));
    for (item, n) in &items {
        b.push(goods(item, Txt::lit(item_name(item)), Txt::lit(""), Txt::from(line!("screen.foundry_settlements.in_stock", "%s in stock", **n))));
    }
    if items.is_empty() {
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.empty", "Empty")), Tone::Ink));
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.empty_lore", "Mark a stockpile zone with chests in it")), Tone::Muted));
    }
    let total: u64 = items.iter().map(|(_, n)| u64::from(**n)).sum();
    Sheet {
        rows: b,
        title: Txt::from(line!("screen.foundry_settlements.stock_title", "%s - stock", &camp.name)),
        sub: Txt::from(line!("ui.foundry_settlements.stock_sum", "Kinds: %s, items: %s", items.len(), total)),
        tab: tab_of(Screen::Stock),
        row_h: 18,
        back: Screen::Camp,
        body: Body::Stock,
    }
}
