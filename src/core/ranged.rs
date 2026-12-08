//! #192: ranged fighting. An archer keeps its distance, spends arrows and holds fire when a colonist is in the way.

use super::camp::{Camp, RUN, Task, block_of};
use super::jobs::{Action, JobKey, Stage};
use super::{ColonistId, Face, Pos, Slot, Vec3, Work, World};

/// The items a colonist shoots with (data tag, so other mods' bows join).
pub const WEAPONS: &str = "foundry_settlements:ranged_weapons";
/// Tipped arrows are left alone: a spawned arrow would lose its potion.
pub const AMMO: [&str; 2] = ["minecraft:arrow", "minecraft:spectral_arrow"];
/// An archer shoots from this far.
pub const RANGE: f64 = 15.0;
/// An archer backs away from anything closer.
pub const KEEP: f64 = 7.0;
/// A threat this close counts as cornering.
pub const CORNERED: f64 = 2.5;
/// Ticks between two shots.
pub const SHOT_EVERY: u64 = 30;
/// Arrows taken from the stockpile at a time.
const BUNDLE: u32 = 16;
/// Blocks per tick (vanilla's full bow draw is 3.0, a skeleton's 1.6).
const SPEED: f64 = 2.5;
/// A colonist this close to the line of fire is in the way.
const IN_THE_WAY: f64 = 0.9;
/// The widest miss in degrees at skill 1.
const SPREAD: f64 = 9.0;

pub fn apart(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// The ranged weapon colonist `c` holds, or carries while its hand holds no melee weapon.
pub fn weapon(w: &dyn World, c: ColonistId) -> Option<String> {
    let held = w.equipment(c).get(&Slot::MainHand).cloned();
    match held {
        Some(h) if w.item_in_tag(&h, WEAPONS) => Some(h),
        Some(h) if super::camp::is_weapon(&h) => None,
        _ => w.cargo(c).keys().find(|k| w.item_in_tag(k, WEAPONS)).cloned(),
    }
}

pub fn is_ammo(item: &str) -> bool {
    AMMO.contains(&item)
}

/// Accuracy comes from the better of the Guard and Hunt skills (there is no Shooting skill).
pub fn spread_degrees(skill: u32) -> f64 {
    let levels = f64::from(super::people::MAX_LEVEL);
    SPREAD * (1.0 - 0.85 * (f64::from(skill.clamp(1, super::people::MAX_LEVEL)) - 1.0) / (levels - 1.0))
}

/// Whether no one in `others` stands in the line from `from` to `to`.
pub fn clear_line(from: Vec3, to: Vec3, others: impl IntoIterator<Item = Vec3>) -> bool {
    let d = [to[0] - from[0], to[2] - from[2]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    others.into_iter().all(|o| {
        let at = [o[0] - from[0], o[2] - from[2]];
        let along = if len2 > 0.0 { (at[0] * d[0] + at[1] * d[1]) / len2 } else { 0.0 };
        if along <= 0.0 || along >= 1.0 {
            return true;
        }
        let side = (at[0] - d[0] * along).hypot(at[1] - d[1] * along);
        let height = from[1] + (to[1] - from[1]) * along - o[1];
        side > IN_THE_WAY || !(-0.5..=2.5).contains(&height)
    })
}

/// The velocity of a shot at `to`, aimed up for the fall and off by up to `spread` degrees (`seed` rolls it).
pub fn aim(from: Vec3, to: Vec3, spread: f64, seed: u64) -> Vec3 {
    let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
    let flat = dx.hypot(dz);
    let ticks = flat / SPEED;
    let roll = |salt: u64| (seed.wrapping_add(salt).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / f64::from(1u32 << 24) * 2.0 - 1.0;
    let yaw = dz.atan2(dx) + (roll(1) * spread).to_radians();
    let pitch = (dy + 0.025 * ticks * ticks).atan2(flat) + (roll(2) * spread).to_radians();
    [SPEED * pitch.cos() * yaw.cos(), SPEED * pitch.sin(), SPEED * pitch.cos() * yaw.sin()]
}

/// A spot `reach` blocks from `pos`, straight away from `threat` turned by `degrees`.
fn away(pos: Vec3, threat: Vec3, degrees: f64, reach: f64) -> Pos {
    let angle = (pos[2] - threat[2]).atan2(pos[0] - threat[0]) + degrees.to_radians();
    block_of([pos[0] + angle.cos() * reach, pos[1], pos[2] + angle.sin() * reach])
}

impl Camp {
    /// Runs an attack stage as an archer; false when colonist `i` has to fight hand to hand.
    pub(crate) fn shoot_stage(&mut self, i: usize, w: &mut dyn World, pos: Vec3, target: u64, now: u64) -> bool {
        let id = self.colonists[i].id;
        let Some(bow) = weapon(&*w, id) else { return false };
        let Some(foe) = self.rt.threats.iter().chain(self.rt.wild.iter()).find(|c| c.handle == target).map(|c| c.pos) else { return false };
        let distance = apart(pos, foe);
        let cargo = w.cargo(id);
        let Some(arrow) = AMMO.into_iter().find(|a| cargo.get(*a).is_some_and(|n| *n > 0)) else {
            return distance > KEEP && self.fetch_arrows(i, w, pos);
        };
        if w.equipment(id).get(&Slot::MainHand) != Some(&bow) && w.equip(id, Slot::MainHand, Some(&bow)).is_err() {
            return false;
        }
        let eye = [pos[0], pos[1] + 1.5, pos[2]];
        let chest = [foe[0], foe[1] + 1.0, foe[2]];
        let others = self.colonists.iter().filter(|c| c.id != id).filter_map(|c| w.colonist_pos(c.id));
        let clear = clear_line(eye, chest, others);
        let sees = w.sees(id, target);
        if clear && sees && distance <= RANGE && self.rt.shots.get(&id).is_none_or(|&at| now >= at + SHOT_EVERY || now < at) {
            let c = &self.colonists[i];
            let skill = c.skill(Work::Guard).max(c.skill(Work::Hunt));
            let velocity = aim(eye, chest, spread_degrees(skill), now ^ u64::from(id.0) << 32);
            let hunt = matches!(c.task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Job(JobKey::Hunt { .. })));
            w.mark_kill(target, super::animals::corpse::keeps_corpse(self, hunt));
            if w.shoot(id, eye, velocity, arrow).is_ok() {
                self.rt.shots.insert(id, now);
            }
        }
        if distance < KEEP {
            w.walk_to(id, away(pos, foe, 0.0, 4.0), RUN);
        } else if !sees || distance > RANGE {
            w.walk_to(id, block_of(foe), RUN);
        } else if !clear {
            w.walk_to(id, away(pos, foe, 90.0, 2.0), RUN);
        } else {
            w.stop(id);
        }
        if let Some(task) = self.colonists[i].task.as_mut() {
            task.since = now;
        }
        true
    }

    /// Puts a trip to the stockpile's arrows in front of the fight; false when there are none.
    fn fetch_arrows(&mut self, i: usize, w: &dyn World, pos: Vec3) -> bool {
        let near = block_of(pos);
        let Some((from, item, n)) = AMMO.into_iter().find_map(|a| self.source(w, a, near, &[]).map(|(from, n)| (from, a, n))) else { return false };
        let count = n.min(BUNDLE);
        self.reserve(from, item, count);
        let Some(task) = self.colonists[i].task.as_mut() else { return false };
        task.reserved.push((from, item.to_owned(), count));
        task.stages.push_front(Stage::new(from, Action::Take { from, face: Face::Up, item: item.to_owned(), count }));
        true
    }

    /// Whether a guard or hunter holds on to `item` when idle.
    pub(crate) fn keeps_ranged(&self, i: usize, w: &dyn World, item: &str) -> bool {
        let c = &self.colonists[i];
        (c.guards() || c.hired == Some(Work::Hunt)) && (is_ammo(item) || w.item_in_tag(item, WEAPONS))
    }

    /// The stockpile trip that arms a hunter, or a guard with no melee weapon to be had, with a bow and arrows.
    pub(crate) fn plan_bow(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        let (id, hunter) = (c.id, c.hired == Some(Work::Hunt));
        if !hunter && !c.guards() {
            return None;
        }
        let worn = w.equipment(id);
        let cargo = w.cargo(id);
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let armed = worn.get(&Slot::MainHand).is_some_and(|h| super::camp::is_weapon(h)) || cargo.keys().any(|k| super::camp::is_weapon(k));
        if !hunter && (armed || self.source_where(w, here, super::camp::is_weapon).is_some()) {
            return None;
        }
        let arrows = AMMO.into_iter().find_map(|a| self.source(w, a, here, &[]).map(|(from, n)| (from, a, n)));
        let carries = AMMO.into_iter().any(|a| cargo.contains_key(a));
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        if weapon(w, id).is_none() {
            if !carries && arrows.is_none() {
                return None;
            }
            let (from, bow) = self.source_where(w, here, |k| w.item_in_tag(k, WEAPONS))?;
            stages.push(Stage::new(from, Action::Take { from, face: Face::Up, item: bow.clone(), count: 1 }));
            stages.push(Stage::new(from, Action::Equip { slot: Slot::MainHand, item: bow.clone() }));
            reserved.push((from, bow, 1));
        }
        if !carries {
            if let Some((from, item, n)) = arrows {
                let count = n.min(BUNDLE);
                stages.push(Stage::new(from, Action::Take { from, face: Face::Up, item: item.to_owned(), count }));
                reserved.push((from, item.to_owned(), count));
            }
        }
        if stages.is_empty() {
            return None;
        }
        for (from, item, n) in &reserved {
            self.reserve(*from, item, *n);
        }
        Some(Task::new(super::camp::TaskKind::Gear, stages, reserved, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colonist_in_the_line_blocks_the_shot_and_one_beside_or_behind_does_not() {
        let (from, to) = ([0.0, 65.5, 0.0], [10.0, 65.0, 0.0]);
        assert!(!clear_line(from, to, [[5.0, 64.0, 0.3]]));
        assert!(clear_line(from, to, [[5.0, 64.0, 2.0], [-3.0, 64.0, 0.0], [12.0, 64.0, 0.0], [5.0, 70.0, 0.0]]));
    }

    #[test]
    fn skill_narrows_the_spread_and_a_true_shot_flies_at_the_mark() {
        assert!(spread_degrees(1) > spread_degrees(5) && spread_degrees(5) > spread_degrees(10));
        let v = aim([0.0, 65.0, 0.0], [10.0, 65.0, 0.0], 0.0, 7);
        assert!(v[0] > 2.4 && v[1] > 0.0 && v[2].abs() < 1e-9, "{v:?}");
    }
}
