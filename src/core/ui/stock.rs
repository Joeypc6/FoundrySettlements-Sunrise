use super::paper::{Opt, Row, Rows, Tone};
use super::sheet::{Sheet, goods_tip, tab_of};
use super::view::{Body, Txt};
use crate::core::screens::{Live, Screen};
use crate::core::sculpture::Quality;
use crate::core::stock::{Category, StockEntry, StorageKind, from_counts};
use crate::{core::Line, line};

fn quality_label(idx: u8) -> Option<Line> {
    Quality::ALL.get(usize::from(idx)).map(|q| match q {
        Quality::Awful => line!("ui.foundry_settlements.stock_quality_awful", "Awful"),
        Quality::Poor => line!("ui.foundry_settlements.stock_quality_poor", "Poor"),
        Quality::Normal => line!("ui.foundry_settlements.stock_quality_normal", "Normal"),
        Quality::Good => line!("ui.foundry_settlements.stock_quality_good", "Good"),
        Quality::Excellent => line!("ui.foundry_settlements.stock_quality_excellent", "Excellent"),
        Quality::Masterwork => line!("ui.foundry_settlements.stock_quality_masterwork", "Masterwork"),
        Quality::Legendary => line!("ui.foundry_settlements.stock_quality_legendary", "Legendary"),
    })
}

fn location_line(kind: &StorageKind, count: u32) -> Txt {
    let line = match kind {
        StorageKind::Stockpile => line!("ui.foundry_settlements.stock_at_stockpile", "Stockpile: %s", count),
        StorageKind::Hut(building) if building.is_empty() => line!("ui.foundry_settlements.stock_at_hut", "Hut: %s", count),
        StorageKind::Hut(building) => return Txt::Template { en: "%s: %s".into(), args: vec![building_name(building), Txt::lit(count.to_string())] },
        StorageKind::Staging => line!("ui.foundry_settlements.stock_at_staging", "Staging: %s", count),
        StorageKind::IceBox => line!("ui.foundry_settlements.stock_at_icebox", "Ice box: %s", count),
        StorageKind::Freezer => line!("ui.foundry_settlements.stock_at_freezer", "Freezer: %s", count),
        StorageKind::Placed => line!("ui.foundry_settlements.stock_at_placed", "Placed: %s", count),
        StorageKind::Carried => line!("ui.foundry_settlements.stock_at_carried", "Carried: %s", count),
        StorageKind::Network => line!("ui.foundry_settlements.stock_at_network", "Network: %s", count),
    };
    Txt::from(line)
}

/// A building's hut name; an id without a hut block (another mod's style) is shown humanised.
fn building_name(building: &str) -> Txt {
    if building == "townhall" || building == "residence" || crate::core::building::canonical(building).is_some() {
        Txt::from(&crate::core::hall::hut_title(building))
    } else {
        Txt::lit(crate::core::modules::item_name(building))
    }
}

/// Joins with `sep`, nesting so that no `Txt` passes the wire's 8 arguments.
pub(super) fn joined(mut parts: Vec<Txt>, sep: &str) -> Txt {
    while parts.len() > 8 {
        parts = parts.chunks(8).map(|c| template(c.to_vec(), sep)).collect();
    }
    match parts.len() {
        1 => parts.remove(0),
        _ => template(parts, sep),
    }
}

fn template(args: Vec<Txt>, sep: &str) -> Txt {
    Txt::Template { en: vec!["%s"; args.len()].join(sep), args }
}

fn entry_meta(e: &StockEntry) -> (Option<Txt>, Tone) {
    let mut parts = Vec::new();
    if let Some(q) = e.quality.and_then(quality_label) {
        parts.push(Txt::from(q));
    }
    if let Some(rot) = e.rot_pct {
        parts.push(Txt::from(line!("ui.foundry_settlements.stock_rot", "Rot %s%%", rot)));
    }
    if let Some(wear) = e.deterioration_pct {
        parts.push(Txt::from(line!("ui.foundry_settlements.stock_wear", "Wear %s%%", wear)));
    }
    let bad = e.rot_pct.is_some_and(|r| r >= 60) || e.deterioration_pct.is_some_and(|w| w >= 50);
    let meta = (!parts.is_empty()).then(|| joined(parts, " · "));
    (meta, if bad { Tone::Bad } else { Tone::Muted })
}

fn entry_tip(e: &StockEntry, meta: Option<&Txt>) -> Option<Txt> {
    let mut lines: Vec<Txt> = e.locations.iter().map(|l| location_line(&l.kind, l.count)).collect();
    lines.extend(meta.cloned());
    (!lines.is_empty()).then(|| joined(lines, "\n"))
}

pub(super) fn page<'a>(mut b: Rows<'a>, live: &Live) -> Sheet<'a> {
    let open = Opt::new(Txt::key("ui.foundry_settlements.sheet_open"), crate::core::screens::Click::Open(Screen::StockStorage(0)));
    b.entry("minecraft:chest", Txt::from(line!("ui.foundry_settlements.storage_access", "Storage access")), Txt::key("ui.foundry_settlements.storage_lore"), Tone::Muted, None, vec![open]);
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
            any_sub |= meta.is_some();
            let tip = entry_tip(e, meta.as_ref());
            b.push(goods_tip(
                &e.item,
                Txt::item(&e.item),
                meta.unwrap_or_else(|| Txt::lit("")),
                Txt::from(line!("screen.foundry_settlements.in_stock", "%s in stock", e.count)),
                tone,
                tip,
            ));
        }
    }
    if entries.is_empty() {
        b.empty("minecraft:barrel", "screen.foundry_settlements.empty", "screen.foundry_settlements.empty_lore");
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

pub(super) fn storage_page<'a>(mut b: Rows<'a>, live: &Live, page: u16) -> Sheet<'a> {
    const PAGE: usize = 100;
    let start = usize::from(page) * PAGE;
    for &(pos, kept_out) in live.storage_access.iter().skip(start).take(PAGE) {
        let label = if kept_out { line!("ui.foundry_settlements.storage_allow", "Allow colonists") } else { line!("ui.foundry_settlements.storage_keep_out", "Keep colonists out") };
        let state = Txt::key(if kept_out { "ui.foundry_settlements.storage_closed" } else { "ui.foundry_settlements.storage_open" });
        let toggle = Opt::new(Txt::from(label), crate::core::screens::Click::ToggleStorage { pos }).marked(kept_out);
        b.entry("minecraft:chest", Txt::from(crate::core::line::coords_comma(pos)), state, if kept_out { Tone::Bad } else { Tone::Good }, None, vec![toggle]);
    }
    if live.storage_access.is_empty() {
        b.empty("minecraft:chest", "ui.foundry_settlements.storage_none", "ui.foundry_settlements.storage_none_hint");
    }
    let more = start + PAGE < live.storage_access.len() && page < u16::MAX;
    let mut turn = Vec::new();
    if page > 0 {
        turn.push(Opt::new(Txt::from(line!("ui.foundry_settlements.storage_previous", "Previous")), crate::core::screens::Click::Open(Screen::StockStorage(page - 1))));
    }
    if more {
        turn.push(Opt::new(Txt::from(line!("ui.foundry_settlements.storage_next", "Next")), crate::core::screens::Click::Open(Screen::StockStorage(page + 1))));
    }
    if !turn.is_empty() {
        b.choice(Txt::Key { key: "ui.foundry_settlements.storage_page".into(), args: vec![Txt::lit((u32::from(page) + 1).to_string())] }, None, turn);
    }
    Sheet { rows: b, title: Txt::from(line!("ui.foundry_settlements.storage_access", "Storage access")), sub: Txt::lit(format!("{}", u32::from(page) + 1)), tab: tab_of(Screen::Stock), row_h: 18, back: Screen::Stock, body: Body::Zones }
}
