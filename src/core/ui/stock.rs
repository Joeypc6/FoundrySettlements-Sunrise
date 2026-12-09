use super::paper::{Row, Rows, Tone};
use super::sheet::{Sheet, goods_tip, tab_of};
use super::view::{Body, Txt};
use crate::core::modules::item_name;
use crate::core::screens::{Live, Screen};
use crate::core::sculpture::Quality;
use crate::core::stock::{Category, StockEntry, StorageKind, from_counts};
use crate::line;

fn quality_label(idx: u8) -> Option<&'static str> {
    Quality::ALL.get(usize::from(idx)).map(|q| match q {
        Quality::Awful => "Awful",
        Quality::Poor => "Poor",
        Quality::Normal => "Normal",
        Quality::Good => "Good",
        Quality::Excellent => "Excellent",
        Quality::Masterwork => "Masterwork",
        Quality::Legendary => "Legendary",
    })
}

fn location_line(kind: &StorageKind, count: u32) -> String {
    match kind {
        StorageKind::Stockpile => format!("Stockpile: {count}"),
        StorageKind::Hut(name) => format!("Hut ({name}): {count}"),
        StorageKind::IceBox => format!("Ice box: {count}"),
        StorageKind::Freezer => format!("Freezer: {count}"),
        StorageKind::Placed => format!("Placed: {count}"),
        StorageKind::Carried => format!("Carried: {count}"),
    }
}

fn entry_meta(e: &StockEntry) -> (String, Tone) {
    let mut parts = Vec::new();
    if let Some(q) = e.quality.and_then(quality_label) {
        parts.push(q.to_owned());
    }
    if let Some(rot) = e.rot_pct {
        parts.push(format!("Rot {rot}%"));
    }
    if let Some(wear) = e.deterioration_pct {
        parts.push(format!("Wear {wear}%"));
    }
    let bad = e.rot_pct.is_some_and(|r| r >= 60) || e.deterioration_pct.is_some_and(|w| w >= 50);
    (parts.join(" · "), if bad { Tone::Bad } else { Tone::Muted })
}

fn entry_tip(e: &StockEntry, meta: &str) -> Option<Txt> {
    if e.locations.is_empty() && meta.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = e.locations.iter().map(|l| location_line(&l.kind, l.count)).collect();
    if !meta.is_empty() {
        lines.push(meta.to_owned());
    }
    Some(Txt::lit(lines.join("\n")))
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let camp = b.camp;
    let synthesized;
    let entries: &[StockEntry] = if !live.stock_entries.is_empty() {
        &live.stock_entries
    } else {
        synthesized = from_counts(&live.stock);
        &synthesized
    };
    let mut any_sub = false;
    for cat in Category::ALL {
        let group: Vec<&StockEntry> = entries.iter().filter(|e| e.category == cat && e.count > 0).collect();
        if group.is_empty() {
            continue;
        }
        b.push(Row::Header(Txt::key(cat.key())));
        for e in group {
            let (meta, tone) = entry_meta(e);
            if !meta.is_empty() {
                any_sub = true;
            }
            let tip = entry_tip(e, &meta);
            b.push(goods_tip(
                &e.item,
                Txt::lit(item_name(&e.item)),
                Txt::lit(meta),
                Txt::from(line!("screen.foundry_settlements.in_stock", "%s in stock", e.count)),
                tone,
                tip,
            ));
        }
    }
    if entries.is_empty() {
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.empty", "Empty")), Tone::Ink));
        b.push(Row::text(Txt::from(line!("screen.foundry_settlements.empty_lore", "Mark a stockpile zone with chests in it")), Tone::Muted));
    }
    let total: u64 = entries.iter().map(|e| u64::from(e.count)).sum();
    Sheet {
        rows: b,
        title: Txt::from(line!("screen.foundry_settlements.stock_title", "%s - stock", &camp.name)),
        sub: Txt::from(line!("ui.foundry_settlements.stock_sum", "Kinds: %s, items: %s", entries.len(), total)),
        tab: tab_of(Screen::Stock),
        row_h: if any_sub { 22 } else { 18 },
        back: Screen::Camp,
        body: Body::Stock,
    }
}
