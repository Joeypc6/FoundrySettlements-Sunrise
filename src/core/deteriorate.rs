//! TS2-deterioration: unroofed storage deteriorates, five times faster in rain; indoors is safe.
//!
//! Every ledger lot has `hp` 0..1; the wiki's HP/day becomes `hp -= rate/100` per day (max HP 100 for
//! everything, a speccer choice). The roof test is the block above the container (24 blocks), not the
//! sky light. Numbers: the colony-sim wiki Deterioration / Deterioration_Rate (see the spec); the
//! vanilla-id mapping and the "100 max HP" are ours.

use super::camp::Camp;
use super::line::Line;
use super::modules::{Reason as Why, RequestKind, RequestSource, Scope};
use super::perish::{Lot, DAY as DAY_TICKS};
use super::thoughts::{ThoughtDef, DAY};
use super::{BlockView, Pos, Work, World};
use crate::line;
use serde::{Deserialize, Serialize};

/// Blocks above a container that count as its roof.
pub const ROOF_REACH: i32 = 24;
/// Ticks between roof probes of a container.
pub const ROOF_EVERY: u64 = 1200;
/// Rain multiplier (the wiki's top value; we only know "raining").
pub const RAIN_MULT: f32 = 5.0;
/// Hp below which a dry exposed container is a complaint.
pub const COMPLAIN_HP: f32 = 0.80;
/// The request's item.
pub const ROOF_ITEM: &str = "roof";

/// "Stock is rotting in the rain": raw -2 for haulers while the request is open (unverified).
pub const STOCK_RAIN: ThoughtDef = ThoughtDef {
    key: "stock_rain",
    lang: "thought.foundry_settlements.stock_rain",
    en: "Stock is rotting in the rain",
    raw: -2,
    span: DAY,
    stack_limit: 1,
    stack_mult: super::thoughts::DEFAULT_MULT,
    nullified_by: &[],
};

/// HP lost per day of an item exposed, by wiki row (unlisted = 0: metals, stone, glass, blocks).
pub fn base_rate(item: &str) -> f32 {
    let s = super::short(item);
    if item.starts_with("foundry_settlements:") {
        return super::infest::jelly::deteriorate_rate(item);
    }
    match s {
        "bread" | "baked_potato" | "mushroom_stew" | "beetroot_soup" | "rabbit_stew" | "pumpkin_pie" => 10.0,
        _ if s.starts_with("cooked_") => 10.0,
        "beef" | "porkchop" | "chicken" | "mutton" | "rabbit" => 6.0,
        "potato" | "poisonous_potato" | "carrot" | "beetroot" | "wheat" | "apple" | "sweet_berries" | "glow_berries" | "melon_slice" | "hay_block" => 6.0,
        _ if s.ends_with("_seeds") => 6.0,
        "cod" | "salmon" | "tropical_fish" | "pufferfish" => 3.0,
        "egg" | "dried_kelp" | "cookie" | "redstone" | "comparator" | "repeater" => 2.0,
        "book" | "writable_book" | "written_book" | "enchanted_book" | "paper" | "filled_map" | "map" => 5.0,
        "string" | "leather" | "rabbit_hide" => 4.0,
        _ if s.ends_with("_carpet") => 4.0,
        _ if s.ends_with("_wool") => 3.4,
        "phantom_membrane" => 3.0,
        "stick" | "bamboo" => 0.5,
        _ if s.ends_with("_log") || s.ends_with("_planks") => 0.5,
        _ => 0.0,
    }
}

/// The wiki's quality factor on the rate (AP1 `Quality::index` 0..6; None = normal).
pub fn quality_mult(q: Option<u8>) -> f32 {
    match q {
        Some(0) => 2.0,
        Some(1) => 1.5,
        None | Some(2) => 1.0,
        Some(3) => 0.8,
        Some(4) => 0.6,
        Some(5) => 0.3,
        Some(_) => 0.1,
    }
}

/// Where a container stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub roofed: bool,
    pub shelf: bool,
    pub raining: bool,
}

/// 0 when roofed or on a shelf, 5 in rain, else 1.
pub fn multiplier(s: Site) -> f32 {
    if s.roofed || s.shelf {
        0.0
    } else if s.raining {
        RAIN_MULT
    } else {
        1.0
    }
}

/// Advances every lot by `dt` ticks; lots reaching hp 0 are destroyed whole and returned.
pub fn advance(lots: &mut Vec<Lot>, item: &str, s: Site, dt: u64) -> Vec<Lot> {
    let m = multiplier(s);
    let base = base_rate(item);
    if m == 0.0 || base == 0.0 {
        return Vec::new();
    }
    let mut gone = Vec::new();
    for l in lots.iter_mut() {
        l.hp -= base * quality_mult(l.q) * m / 100.0 * dt as f32 / DAY_TICKS;
    }
    let mut keep = Vec::new();
    for l in lots.drain(..) {
        if l.hp <= 0.0 {
            gone.push(l);
        } else {
            keep.push(l);
        }
    }
    *lots = keep;
    gone
}

/// Whether a block lies above within [`ROOF_REACH`]; `above(dy)` says whether the cell `dy` up is solid.
pub fn roof_scan(above: impl Fn(i32) -> bool) -> bool {
    (1..=ROOF_REACH).any(above)
}

/// A shelf keeps what it holds from deteriorating even unroofed.
pub fn is_shelf(id: &str) -> bool {
    id.ends_with("_shelf") || id.ends_with("bookshelf") || id == "foundry_settlements:shelf"
}

/// Jade: "Exposed to the weather" and up to two condition lines.
pub fn jade_lines(camp: &Camp, pos: Pos) -> Vec<Line> {
    let Some(b) = camp.ledger.at(pos) else { return Vec::new() };
    if multiplier(b.site) == 0.0 {
        return Vec::new();
    }
    let mut lines = vec![line!("message.foundry_settlements.jade_exposed", "Exposed to the weather")];
    let mut worn: Vec<(&String, f32)> = b.lots.iter().filter(|(i, _)| base_rate(i) > 0.0).flat_map(|(i, ls)| ls.iter().map(move |l| (i, l.hp))).filter(|(_, hp)| *hp < 0.999).collect();
    worn.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (item, hp) in worn.into_iter().take(2) {
        let n: u32 = b.lots.get(item).map_or(0, |ls| ls.iter().filter(|l| (l.hp - hp).abs() < 1e-6).map(|l| l.n).sum());
        lines.push(line!("message.foundry_settlements.jade_condition", "%s x%s (condition %s%%)", super::modules::item_name(item), n, format!("{:.0}", hp * 100.0)));
    }
    lines
}

impl Camp {
    /// The site of a container, re-probed when never probed, every [`ROOF_EVERY`] ticks, and when a block
    /// changed within 2 blocks horizontally in its column.
    pub(crate) fn refresh_site(&mut self, w: &dyn World, pos: Pos, now: u64) -> Site {
        let near = |c: &Pos| (c[0] - pos[0]).abs() <= 2 && (c[2] - pos[2]).abs() <= 2 && c[1] > pos[1];
        let dirty = self.rt.roof_dirty.iter().any(near);
        let raining = w.climate_at(pos).is_some_and(|c| c.raining);
        let b = self.ledger.at_mut(pos, now);
        if b.roof_checked == 0 || now >= b.roof_checked + ROOF_EVERY || now < b.roof_checked || dirty {
            b.roof_checked = now.max(1);
            b.site.roofed = roof_scan(|dy| matches!(w.block([pos[0], pos[1] + dy, pos[2]]), BlockView::Block { .. }));
            b.site.shelf = w.block(pos).id().is_some_and(is_shelf);
        }
        b.site.raining = raining;
        b.site
    }

    /// Exposed containers holding things that wear and (raining or worn below 80 %) raise one request a
    /// day on the board; roofing a container cancels it. Haulers dislike stock rotting in the rain.
    pub(crate) fn exposure_requests(&mut self, w: &dyn World, now: u64) {
        let _ = w;
        self.rt.roof_dirty.clear();
        let mut any_open = false;
        for k in 0..self.ledger.boxes.len() {
            let (pos, exposed, complain) = {
                let b = &self.ledger.boxes[k];
                let wears = b.lots.iter().any(|(i, ls)| base_rate(i) > 0.0 && !ls.is_empty());
                let worn = b.lots.iter().any(|(i, ls)| base_rate(i) > 0.0 && ls.iter().any(|l| l.hp < COMPLAIN_HP));
                (b.pos, multiplier(b.site) > 0.0 && wears, multiplier(b.site) > 0.0 && wears && (b.site.raining || worn))
            };
            let from = RequestSource::Station(pos);
            let open: Option<u32> = self.modules.board.list(Scope::From(from)).iter().find(|r| r.kind == RequestKind::Item && r.item == ROOF_ITEM).map(|r| r.id);
            if let Some(id) = open {
                if !exposed {
                    let _ = self.modules.board.cancel(id, now);
                    continue;
                }
                any_open = true;
            } else if complain && self.ledger.boxes[k].complained.is_none_or(|t| now >= t + DAY || now < t) {
                let why = Why::Note(format!("The storage at {} {} {} is open to the weather", pos[0], pos[1], pos[2]));
                if self.modules.board.raise(from, RequestKind::Item, ROOF_ITEM, 1, why, now).is_some() {
                    self.ledger.boxes[k].complained = Some(now);
                    any_open = true;
                }
            }
        }
        self.rt.exposed = self.ledger.boxes.iter().filter(|b| multiplier(b.site) > 0.0 && b.lots.keys().any(|i| base_rate(i) > 0.0)).count() as u32;
        if any_open {
            for c in &mut self.colonists {
                if c.priorities.get(Work::Haul).is_some() && !c.thoughts.list.iter().any(|t| t.key == STOCK_RAIN.key && t.until > now) {
                    let traits = c.traits.clone();
                    c.thoughts.add(&STOCK_RAIN, now, &traits);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/deteriorate_tests.rs"]
mod tests;
