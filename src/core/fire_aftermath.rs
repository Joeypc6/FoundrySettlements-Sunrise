//! FIRE-F5: what a fire leaves behind (FIRE.md sections 2.1 and 5). A burning container loses its
//! flammable contents pass by pass and all of them when it burns out (the rest drops with the block, as
//! vanilla). A burnt block leaves ash (a hut's now and then rubble), logs and coal a little charcoal; a
//! burnt bed frees its claim, a burnt corpse is gone, and the colony hears what the fire took.
//!
//! The repair of a burnt building is REPAIR.md's: F5 only calls [`Camp::damage`] before the block goes
//! and counts `burned[workplace]`.

use super::body::Rng;
use super::camp::Camp;
use super::fire::{Incident, WRITES_PER_TICK};
use super::fire_materials::{self as materials, TNT_ID};
use super::{BlockView, Pos, World, blueprint, chronicle, corpses, damage, filth, manhattan};
use crate::line;

/// Items one pass takes from a stack of flammability 1. [chosen]
pub const ITEMS_PER_PASS: f32 = 4.0;
/// A burnt full block leaves ash this often. [chosen]
pub const ASH_CHANCE: f32 = 0.5;
/// A burnt cell of a building leaves rubble instead this often. [chosen]
pub const RUBBLE_CHANCE: f32 = 1.0 / 8.0;
/// A burnt log or coal block drops one charcoal this often. [chosen]
pub const CHARCOAL_CHANCE: f32 = 0.25;
pub const CHARCOAL: &str = "minecraft:charcoal";

/// One slot of a burning block's own contents (a double chest answers for the burning half only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub slot: usize,
    pub item: String,
    pub n: u32,
}

/// What a burnt block took besides itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loss {
    pub items: u32,
    /// It was the colony's: a building's block or a container.
    pub owned: bool,
}

/// How a stored item burns; 0 survives. TNT in a burning container is destroyed without exploding.
fn stored_flam(w: &dyn World, item: &str) -> f32 {
    if item == TNT_ID {
        return 1.0;
    }
    materials::item_flam(item, &|tag| w.item_in_tag(item, tag))
}

/// What `block` at `pos` leaves in charcoal: logs and coal blocks. Read before the block goes.
fn chars(w: &dyn World, pos: Pos, block: &str) -> bool {
    ["minecraft:logs_that_burn", "foundry_settlements:fire/log", "foundry_settlements:fire/coal"].iter().any(|t| w.block_in_tag(pos, t))
        || block == "minecraft:coal_block"
        || block.ends_with("charcoal_block")
}

fn is_bed(block: &str) -> bool {
    blueprint::acts_as(block).ends_with("_bed")
}

impl Camp {
    /// The origin of the standing building whose blueprint holds `pos` (REPAIR.md section 1).
    pub(crate) fn standing_part(&self, pos: Pos) -> Option<Pos> {
        self.standing_orders().into_iter().find(|o| damage::order_cells(o).any(|c| c == pos)).map(|o| o.origin)
    }

    /// Destroys up to `n` of a stored stack, with its ledger rows; how many went.
    fn destroy_stored(&mut self, w: &mut dyn World, pos: Pos, stack: &Stored, n: u32) -> u32 {
        let gone = w.burn_stack(pos, stack.slot, n);
        if gone > 0 {
            self.ledger.take(pos, &stack.item, gone);
        }
        gone
    }

    /// A pass on a burning container: one random flammable stack loses `ceil(4 x flam)` items.
    pub(crate) fn scorch_contents(&mut self, w: &mut dyn World, pos: Pos) -> u32 {
        let burnable: Vec<(Stored, f32)> = w.stored_stacks(pos).into_iter().map(|s| (stored_flam(w, &s.item), s)).filter(|(f, _)| *f > 0.0).map(|(f, s)| (s, f)).collect();
        if burnable.is_empty() {
            return 0;
        }
        let mut rng = Rng(self.fires.rng);
        let (stack, flam) = &burnable[(rng.next_u64() % burnable.len() as u64) as usize];
        self.fires.rng = rng.0;
        let n = ((ITEMS_PER_PASS * flam).ceil() as u32).min(stack.n);
        self.destroy_stored(w, pos, stack, n)
    }

    /// The fuel at `pos` is used up: record the damage, empty it of what burns, take the block away and
    /// leave what is left of it.
    pub(crate) fn burn_out(&mut self, w: &mut dyn World, pos: Pos, block: &str) -> Loss {
        // Read while the block still stands.
        let full = w.sturdy_top(pos);
        let charcoal = chars(w, pos, block);
        let old_filth = w.filth_at(pos).map(|(k, _)| k);
        let building = self.standing_part(pos);
        let mut loss = Loss { items: 0, owned: self.footprint(pos).is_some() || w.container(pos).is_some() };
        self.damage(w, pos, damage::Cause::Fire);
        // The flammable stacks go first, so the block's removal only drops the others.
        for stack in w.stored_stacks(pos) {
            if stored_flam(w, &stack.item) > 0.0 {
                loss.items += self.destroy_stored(w, pos, &stack, stack.n);
            }
        }
        if !w.burn_away(pos, block) {
            return loss;
        }
        if let Some(kind) = old_filth {
            self.filth.remove(pos);
            self.rt.rooms.adjust(pos, Some(kind.id()), None);
        }
        self.ledger.boxes.retain(|b| b.pos != pos);
        if is_bed(block) {
            self.free_burnt_beds(w, pos);
        }
        if block == corpses::BLOCK {
            self.burn_corpse(pos);
        }
        if let Some(origin) = building {
            if let Some(id) = self.workplaces.iter().find(|p| p.origin == origin).map(|p| p.id) {
                *self.fires.burned.entry(id).or_default() += 1;
            }
        }
        let mut rng = Rng(self.fires.rng);
        // A burnt-out puddle just goes.
        if !self.rt.filth.settings.off && filth::Kind::of_block(block).is_none() {
            let below = [pos[0], pos[1] - 1, pos[2]];
            if matches!(w.block(below), BlockView::Block { .. }) && w.sturdy_top(below) {
                let kind = if building.is_some() && rng.chance(RUBBLE_CHANCE) {
                    Some(filth::Kind::Rubble)
                } else {
                    (full && rng.chance(ASH_CHANCE)).then_some(filth::Kind::Ash)
                };
                if let Some(kind) = kind {
                    self.rt.blaze.litter.push((pos, kind));
                }
            }
        }
        if charcoal && rng.chance(CHARCOAL_CHANCE) {
            w.drop_item(pos, CHARCOAL);
        }
        self.fires.rng = rng.0;
        self.fire_litter(w);
        loss
    }

    /// Writes the waiting ash and rubble while the tick has block writes left (they count as FIRE's, not
    /// as new filth).
    pub(crate) fn fire_litter(&mut self, w: &mut dyn World) {
        while !self.rt.blaze.litter.is_empty() {
            let left = self.rt.blaze.spare.unwrap_or(WRITES_PER_TICK);
            if left == 0 {
                break;
            }
            let (at, kind) = self.rt.blaze.litter.remove(0);
            let old = w.filth_at(at).map(|(k, _)| k);
            if let Some(cell) = filth::burnt(w, at, kind) {
                self.rt.blaze.spare = Some(left - 1);
                // As FILTH-FL3's own writes: the room feels it at once (a neighbour waits for the scan).
                if cell == at {
                    self.rt.rooms.adjust(at, old.map(filth::Kind::id), Some(kind.id()));
                }
            }
        }
    }

    /// Whoever claimed the bed at or beside `pos` (either half) loses the claim once no bed stands there.
    fn free_burnt_beds(&mut self, w: &dyn World, pos: Pos) {
        let gone = |b: Pos| manhattan(b, pos) <= 1 && !w.block(b).id().is_some_and(is_bed);
        for c in &mut self.colonists {
            if c.bed.is_some_and(gone) {
                c.bed = None;
            }
            if c.sickbed.is_some_and(gone) {
                c.sickbed = None;
            }
        }
        self.rt.beds.retain(|&b| !gone(b));
        self.rt.doctor_beds.retain(|&b| !gone(b));
    }

    /// The body at `pos` burnt with its marker: the record goes, what it wore drops as for any lost
    /// remains. Its memorial stays.
    fn burn_corpse(&mut self, pos: Pos) {
        while let Some(k) = self.corpses.iter().position(|c| c.placed && c.pos == pos) {
            let mut gone = self.corpses.remove(k);
            gone.placed = false;
            self.rt.removals.push(gone);
        }
    }

    /// An incident's last fire is out: the report to the colony, and into the chronicle.
    pub(crate) fn fire_report(&mut self, incident: &Incident, now: u64) {
        self.rt.jail.notes.push(line!("message.foundry_settlements.fire_report", "The fire is out: %s blocks and %s stored items lost.", incident.blocks, incident.items));
        self.chronicle_add(chronicle::What::Fire, incident.blocks.to_string(), now);
    }
}

#[cfg(test)]
#[path = "tests/fire_aftermath_tests.rs"]
mod tests;
