//! AP-quality-stack: a garment's quality on its item stack (`foundry_settlements:quality`).
//!
//! The component is an Int 0..6 ([`Quality::index`]). **Normal is stored as "no component"**, so a
//! recipe garment and a Tailor-made Normal garment stack together; a missing component is Normal and an
//! out-of-range value clamps. All code goes through [`stack_quality`] and [`quality_component`], so how
//! the engine stores the number stays local to `engine::stack_quality`.

use super::garments::{self, Garment, GarmentKind, Material, Quality};
use super::line::Line;
use super::{ColonistId, Counts, Pos, World};
use crate::line;
use std::collections::BTreeMap;

/// The data component's id.
pub const COMPONENT: &str = "foundry_settlements:quality";
/// The mark on an equipment or tool stack taken off a body.
pub const TAINTED_COMPONENT: &str = "foundry_settlements:tainted";

/// The quality a stack's component value stands for (`None`: no component, so Normal).
pub fn stack_quality(component: Option<i32>) -> Quality {
    component.map_or(Quality::Normal, Quality::from_index)
}

/// What to store on a stack of this quality: nothing for Normal.
pub fn quality_component(q: Quality) -> Option<i32> {
    (q != Quality::Normal).then(|| i32::from(q.index()))
}

/// The tooltip colour of a quality as `#rrggbb`: awful and poor grey, normal white, then vanilla's
/// rarity colours (green, aqua, gold, light purple).
pub fn tier_colour(q: Quality) -> &'static str {
    match q {
        Quality::Awful | Quality::Poor => "#9a9a9a",
        Quality::Normal => "#ffffff",
        Quality::Good => "#55ff55",
        Quality::Excellent => "#55ffff",
        Quality::Masterwork => "#ffaa00",
        Quality::Legendary => "#ff55ff",
    }
}

/// The grey of the insulation and hit point lines.
pub const DETAIL_COLOUR: &str = "#aaaaaa";

fn quality_name(q: Quality) -> Line {
    match q {
        Quality::Awful => line!("quality.foundry_settlements.awful", "awful"),
        Quality::Poor => line!("quality.foundry_settlements.poor", "poor"),
        Quality::Normal => line!("quality.foundry_settlements.normal", "normal"),
        Quality::Good => line!("quality.foundry_settlements.good", "good"),
        Quality::Excellent => line!("quality.foundry_settlements.excellent", "excellent"),
        Quality::Masterwork => line!("quality.foundry_settlements.masterwork", "masterwork"),
        Quality::Legendary => line!("quality.foundry_settlements.legendary", "legendary"),
    }
}

/// The tooltip lines of a garment stack, in order, each with its `#rrggbb` colour: quality, insulation
/// (cold and heat shift, one decimal) and the hit points of a fresh piece.
pub fn quality_lines(kind: GarmentKind, material: Material, quality: Quality) -> Vec<(Line, &'static str)> {
    let g = Garment::new(0, kind, material, quality);
    let (cold, heat) = g.insulation();
    vec![
        (line!("tooltip.foundry_settlements.quality", "Quality: %s", quality_name(quality)), tier_colour(quality)),
        (line!("tooltip.foundry_settlements.insulation", "Insulation: cold +%s C / heat +%s C", format!("{cold:.1}"), format!("{heat:.1}")), DETAIL_COLOUR),
        (line!("tooltip.foundry_settlements.hit_points", "Hit points: %s", format!("{}", g.max_hp as i64)), DETAIL_COLOUR),
    ]
}

/// The tooltip lines for a garment item id and the stack's component value; none for other items.
pub fn lines_for_item(item: &str, component: Option<i32>) -> Vec<(Line, &'static str)> {
    match garments::parse_item_id(item) {
        Some((kind, material)) => quality_lines(kind, material, stack_quality(component)),
        None => Vec::new(),
    }
}

/// The stock a world reports by default: every item at Normal quality, from the stockpile
/// containers' and the colonists' cargo counts. Worlds whose stacks carry the component override
/// [`World::garment_stock`].
pub fn stock_from_counts<W: World + ?Sized>(w: &W, stockpiles: &[Pos], colonists: &[ColonistId]) -> Vec<(String, Quality, bool, u32)> {
    let mut have = Counts::new();
    let mut count = |c: Counts| {
        for (k, n) in c {
            *have.entry(k).or_default() += n;
        }
    };
    for &p in stockpiles {
        if let Some(c) = w.container(p) {
            count(c);
        }
    }
    for &c in colonists {
        count(w.cargo(c));
    }
    have.into_iter()
        .flat_map(|(k, n)| {
            let marked: u32 = stockpiles.iter().map(|&p| w.tainted_in(p, &k)).chain(colonists.iter().map(|&c| w.tainted_cargo(c, &k))).sum();
            let marked = marked.min(n);
            [(k.clone(), Quality::Normal, false, n - marked), (k, Quality::Normal, true, marked)]
        })
        .filter(|row| row.3 > 0)
        .collect()
}

/// How the ledger pieces of one garment item and the real stacks match up.
#[derive(Debug, Default, PartialEq)]
pub struct Reconcile {
    /// Ledger pieces to drop (taken out by someone, or no stack of their quality exists).
    pub remove: Vec<u32>,
    /// Real garments without a piece: their quality, once each.
    pub add: Vec<Quality>,
}

/// Matches `held` ledger pieces `(id, quality)` against the real stack counts `real` per quality.
/// Pieces and stacks of the same quality pair first. What is left over of a Normal stack
/// (an item without the component: a legacy item, a recipe garment) keeps the nearest piece, so a
/// legacy piece's stored quality and wear survive; every other leftover stack is a new piece of the
/// stack's quality, and a leftover piece is removed.
pub fn reconcile(held: &[(u32, Quality)], real: &BTreeMap<Quality, u32>) -> Reconcile {
    let mut out = Reconcile::default();
    let mut free: Vec<(u32, Quality)> = Vec::new();
    let mut need: BTreeMap<Quality, u32> = BTreeMap::new();
    for q in Quality::ALL {
        let mine: Vec<(u32, Quality)> = held.iter().copied().filter(|h| h.1 == q).collect();
        let n = real.get(&q).copied().unwrap_or(0) as usize;
        free.extend(mine.iter().skip(n).copied());
        if n > mine.len() {
            need.insert(q, (n - mine.len()) as u32);
        }
    }
    // Leftover Normal stacks adopt the nearest leftover piece (best fit by quality).
    if let Some(n) = need.get(&Quality::Normal).copied() {
        let mut left = n;
        while left > 0 {
            let normal = Quality::Normal.index() as i32;
            let Some(at) = free.iter().enumerate().min_by_key(|(_, h)| ((h.1.index() as i32 - normal).abs(), h.0)).map(|(i, _)| i) else { break };
            free.remove(at);
            left -= 1;
        }
        if left == 0 {
            need.remove(&Quality::Normal);
        } else {
            need.insert(Quality::Normal, left);
        }
    }
    out.remove = free.into_iter().map(|h| h.0).collect();
    for (q, n) in need {
        for _ in 0..n {
            out.add.push(q);
        }
    }
    out
}
