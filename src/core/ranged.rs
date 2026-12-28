//! #192: ranged fighting. An archer keeps its distance, spends arrows and holds fire when a colonist is in the way.

use super::body::Rng;
use super::camp::{Camp, RUN, SPEED, Task, block_of};
use super::hand_use::{working_hands, Requirement};
use super::jobs::{Action, JobKey, Stage};
use super::weapon_profiles::AccuracyPoint;
use super::{ColonistId, Pos, Reason, Slot, Vec3, Work, World};

/// The items a colonist shoots with (data tag, so other mods' bows join).
pub const WEAPONS: &str = "foundry_settlements:ranged_weapons";
pub const AMMO: [&str; 3] = ["minecraft:arrow", "minecraft:spectral_arrow", "minecraft:tipped_arrow"];
/// An archer shoots from this far with a bow.
pub const RANGE: f64 = 15.0;
/// A crossbow reaches farther than a bow.
pub const CROSSBOW_RANGE: f64 = 18.0;
/// An archer backs away from anything closer.
pub const KEEP: f64 = 7.0;
/// A threat this close counts as cornering.
pub const CORNERED: f64 = 2.5;
/// Ticks between two bow shots.
pub const SHOT_EVERY: u64 = 30;
/// Vanilla's crossbow charge time in ticks, before Quick Charge.
pub const CROSSBOW_CHARGE: u64 = 25;
/// Ticks Quick Charge takes off per level.
const QUICK_CHARGE_STEP: u64 = 5;
/// A load not seen for this many ticks started over (the colonist stopped shooting).
const LOAD_STALE: u64 = 5;
/// Ticks before a refused crossbow shot is tried again, doubled per refusal.
const REFUSED_RETRY: u64 = 20;
/// The longest wait between tries of a refused crossbow shot.
const REFUSED_RETRY_MAX: u64 = 1200;
/// Arrows taken from the stockpile at a time.
pub(crate) const BUNDLE: u32 = 16;
/// Blocks per tick for a bow (vanilla's full bow draw is 3.0, a skeleton's 1.6).
const BOW_SPEED: f64 = 2.5;
/// Blocks per tick for a crossbow (matches vanilla crossbow arrow speed).
const CROSSBOW_SPEED: f64 = 3.15;
/// A colonist this close to the line of fire is in the way.
const IN_THE_WAY: f64 = 0.9;
/// The widest miss in degrees at skill 1.
const SPREAD: f64 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotSpec {
    pub speed: f64,
    pub cooldown: u64,
    pub spread_scale: f64,
    pub range: f64,
}

/// Ticks a colonist draws a crossbow, as a player does.
pub fn crossbow_charge_ticks(quick_charge: u32) -> u64 {
    CROSSBOW_CHARGE.saturating_sub(QUICK_CHARGE_STEP * u64::from(quick_charge))
}

/// Items that are loaded and then fired (data tag).
pub const CROSSBOWS: &str = "foundry_settlements:crossbows";

pub fn is_crossbow(w: &dyn World, item: &str) -> bool {
    w.item_in_tag(item, CROSSBOWS)
}

pub(crate) fn is_ranged(w: &dyn World, item: &str) -> bool {
    w.ranged_profile(item).is_some() || w.item_in_tag(item, WEAPONS) || is_crossbow(w, item)
}

impl ShotSpec {
    pub fn for_weapon(crossbow: bool) -> Self {
        if crossbow {
            Self { speed: CROSSBOW_SPEED, cooldown: 0, spread_scale: 0.6, range: CROSSBOW_RANGE }
        } else {
            Self { speed: BOW_SPEED, cooldown: SHOT_EVERY, spread_scale: 1.0, range: RANGE }
        }
    }
}

pub fn arrow_entity_kind(arrow: &str) -> &'static str {
    if arrow == "minecraft:spectral_arrow" { "minecraft:spectral_arrow" } else { "minecraft:arrow" }
}

pub fn shot_sound(crossbow: bool) -> &'static str {
    if crossbow {"minecraft:item.crossbow.shoot" } else { "minecraft:entity.arrow.shoot" }
}

pub fn apart(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// The ranged weapon colonist `c` holds, or carries while its hand holds no melee weapon.
pub fn weapon(w: &dyn World, c: ColonistId) -> Option<String> {
    let held = w.equipment(c).get(&Slot::MainHand).cloned();
    match held {
        Some(h) if is_ranged(w, &h) => Some(h),
        Some(h) if super::camp::melee_rank(w, &h).is_some() => None,
        _ => w.cargo(c).keys().find(|k| is_ranged(w, k)).cloned(),
    }
}

pub fn weapon_for(w: &dyn World, c: ColonistId, body: &super::body::Body, min_efficiency: f32) -> Option<String> {
    if !working_hands(body, min_efficiency).supports(Requirement::TwoHanded) {
        return None;
    }
    weapon(w, c)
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
    aim_at(from, to, BOW_SPEED, spread, seed)
}

pub fn aim_at(from: Vec3, to: Vec3, speed: f64, spread: f64, seed: u64) -> Vec3 {
    let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
    let flat = dx.hypot(dz);
    let ticks = flat / speed;
    // Two draws of their own. Taken one salt apart from one multiplication, the pitch error always sat 0.62 of the
    // range above the yaw error: a shot true to the side was never true in height, and a low skill never hit far off.
    let mut rng = Rng::new(seed);
    let mut roll = || f64::from(rng.f32()) * 2.0 - 1.0;
    let yaw = dz.atan2(dx) + (roll() * spread).to_radians();
    let pitch = (dy + 0.025 * ticks * ticks).atan2(flat) + (roll() * spread).to_radians();
    [speed * pitch.cos() * yaw.cos(), speed * pitch.sin(), speed * pitch.cos() * yaw.sin()]
}

/// How far over the chest a shot lost to the weapon's accuracy flies: clear of the tallest raider.
const MISS_BY: f64 = 2.5;
const MISS_SEED: u64 = 0xA5C3_1F07_9B2D_6E41;

/// The weapon's chance to shoot true at `distance`, straight between its points; certain without a curve.
pub fn hit_chance(curve: &[AccuracyPoint], distance: f64) -> f64 {
    let Some(last) = curve.last() else { return 1.0 };
    let Some(i) = curve.iter().position(|p| distance <= p.distance) else { return last.chance };
    let b = &curve[i];
    let Some(a) = i.checked_sub(1).map(|j| &curve[j]) else { return b.chance };
    a.chance + (b.chance - a.chance) * (distance - a.distance) / (b.distance - a.distance)
}

/// The arrow's velocity at `chest`, or over the head when the weapon's accuracy times `steady` loses the shot.
pub fn loose(eye: Vec3, chest: Vec3, speed: f64, spread: f64, curve: &[AccuracyPoint], steady: f64, seed: u64) -> Vec3 {
    let distance = apart(eye, chest);
    let mut at = chest;
    // Without a curve no shot is lost, however unsteady the hand.
    let chance = if curve.is_empty() { 1.0 } else { hit_chance(curve, distance) * steady };
    if f64::from(Rng::new(seed ^ MISS_SEED).f32()) >= chance {
        at[1] += MISS_BY + distance * spread.to_radians();
    }
    aim_at(eye, at, speed, spread, seed)
}

/// A spot `reach` blocks from `pos`, straight away from `threat` turned by `degrees`.
fn away(pos: Vec3, threat: Vec3, degrees: f64, reach: f64) -> Pos {
    let angle = (pos[2] - threat[2]).atan2(pos[0] - threat[0]) + degrees.to_radians();
    block_of([pos[0] + angle.cos() * reach, pos[1], pos[2] + angle.sin() * reach])
}

impl Camp {
    pub fn bow_draw_target(&self, id: ColonistId) -> Option<u128> {
        self.rt.bow_draws.target(self.colonists[self.index(id)?].uuid)
    }

    pub fn bow_last_release(&self, id: ColonistId) -> Option<&str> {
        self.rt.bow_draws.last_release(self.colonists[self.index(id)?].uuid)
    }

    pub fn bow_draw_cue(&self, id: ColonistId, now: u64) -> Option<super::bow_draw::DrawCue> {
        let i = self.index(id)?;
        let cue = self.rt.bow_draws.get(self.colonists[i].uuid)?;
        (now >= cue.started_at).then_some(cue)
    }

    /// Settles a shot the world queued: a refusal frees the cooldown so the archer tries again.
    pub fn shot_resolved(&mut self, id: ColonistId, result: Result<(), Reason>) {
        let Some(i) = self.index(id) else { return };
        let uuid = self.colonists[i].uuid;
        match result {
            Ok(()) => self.rt.bow_draws.record_release(uuid, "fired".to_owned()),
            Err(reason) => {
                self.rt.shots.remove(&id);
                self.crossbow_refused(id, uuid, &reason);
                self.rt.bow_draws.record_release(uuid, format!("refused: {reason:?}"));
            }
        }
    }

    /// Backs off a refused crossbow shot, logging only the first refusal in a row.
    fn crossbow_refused(&mut self, id: ColonistId, uuid: u128, reason: &Reason) {
        let Some((_, refusals, _)) = self.rt.crossbow_refusals.get_mut(&uuid) else { return };
        *refusals = refusals.saturating_add(1);
        if *refusals == 1 {
            log::warn!("foundry: {}: colonist c{} crossbow shot refused, retrying less often: {reason:?}", self.name, id.0);
        }
    }

    fn crossbow_due(&self, uuid: u128, now: u64) -> bool {
        self.rt.crossbow_refusals.get(&uuid).is_none_or(|&(at, refusals, _)| {
            let wait = (REFUSED_RETRY << refusals.min(6)).min(REFUSED_RETRY_MAX);
            refusals == 0 || now < at || now >= at.saturating_add(wait)
        })
    }

    /// Runs an attack stage as an archer; false when colonist `i` has to fight hand to hand.
    pub(crate) fn shoot_stage(&mut self, i: usize, w: &mut dyn World, pos: Vec3, target: u64, now: u64) -> bool {
        let id = self.colonists[i].id;
        let uuid = self.colonists[i].uuid;
        let Some(foe) = self.rt.threats.iter().chain(self.rt.pvp.foes.iter()).chain(self.rt.wild.iter()).find(|c| c.handle == target).map(|c| c.pos) else { self.rt.bow_draws.cancel(uuid); return false };
        let distance = apart(pos, foe);
        let two_hands = working_hands(&self.colonists[i].body, super::hand_use::threshold(&self.rt.rules)).supports(Requirement::TwoHanded);
        let warded = self.warded(i, now);
        if w.stowed_ranged(id).is_some() {
            self.rt.bow_draws.cancel(uuid);
            if warded || distance < KEEP || !two_hands || w.restore_stowed_ranged(id).is_err() {
                return false;
            }
        } else if warded || distance <= CORNERED || !two_hands {
            let held = w.equipment(id).get(&Slot::MainHand).cloned();
            let melee = w.cargo(id).into_iter().filter(|(item, count)| *count > 0 && super::camp::melee_rank(w, item).is_some()).map(|(item, _)| item).max_by_key(|item| super::camp::melee_rank(w, item));
            if held.as_ref().is_some_and(|item| is_ranged(w, item))
                && super::hand_use::check_equip(&self.colonists[i].body, Slot::MainHand, Some("weapon"), super::hand_use::threshold(&self.rt.rules)).is_ok()
            {
                if let Some(melee) = melee {
                    self.rt.bow_draws.cancel(uuid);
                    if w.stow_ranged_for_melee(id, &melee).is_ok() {
                        return false;
                    }
                }
            }
        }
        // A ward keeps shots in as well as out.
        if warded {
            self.cancel_draw(uuid);
            return false;
        }
        let Some(bow) = weapon_for(&*w, id, &self.colonists[i].body, super::hand_use::threshold(&self.rt.rules)) else { self.rt.bow_draws.cancel(uuid); return false };
        if self.rt.bow_draws.get(uuid).is_some() && w.equipment(id).get(&Slot::MainHand) != Some(&bow) {
            self.rt.bow_draws.cancel(uuid);
            return true;
        }
        if w.equipment(id).get(&Slot::MainHand) != Some(&bow) && w.equip(id, Slot::MainHand, Some(&bow)).is_err() {
            self.rt.bow_draws.cancel(uuid);
            return false;
        }
        let crossbow = is_crossbow(&*w, &bow);
        let loaded = crossbow && w.crossbow_loaded(id);
        let arrow = match w.ranged_ammo(id) {
            Some(arrow) => arrow,
            None if loaded => "minecraft:arrow".to_owned(),
            None => {
                self.rt.bow_draws.cancel(uuid);
                self.rt.crossbow_loads.remove(&uuid);
                return distance > KEEP && self.fetch_arrows(i, w, pos);
            }
        };
        let mut spec = ShotSpec::for_weapon(crossbow);
        let profile = w.ranged_profile(&bow);
        if let Some(profile) = &profile {
            spec.range = profile.range;
            spec.cooldown = profile.cooldown_ticks;
        }
        let eye = [pos[0], pos[1] + 1.5, pos[2]];
        let chest = [foe[0], foe[1] + 1.0, foe[2]];
        let smoke = self.smoke_steady(eye, chest);
        let others = self.colonists.iter().filter(|c| c.id != id).filter_map(|c| w.colonist_pos(c.id));
        let clear = clear_line(eye, chest, others);
        let sees = w.sees(id, target);
        let target_uuid = w.ranged_target_uuid(target);
        let ready = clear && sees && eye.iter().chain(chest.iter()).all(|v| v.is_finite())
            && distance <= spec.range && target_uuid.is_some()
            && (crossbow || self.rt.shots.get(&id).is_none_or(|&at| now >= at.saturating_add(spec.cooldown) || now < at));
        // The back-off belongs to one crossbow: another loaded one starts clean.
        if !loaded || self.rt.crossbow_refusals.get(&uuid).is_some_and(|&(_, _, of)| of != w.crossbow_stamp(id)) {
            self.rt.crossbow_refusals.remove(&uuid);
        }
        if crossbow {
            if !loaded {
                self.draw_crossbow(i, w, now);
            } else if ready && self.crossbow_due(uuid, now) {
                self.rt.crossbow_loads.remove(&uuid);
                let c = &self.colonists[i];
                let skill = c.skill(Work::Guard).max(c.skill(Work::Hunt));
                let steady = f64::from(c.frenzy(super::inspirations::Kind::ShootFrenzy, now) * c.tonics.effects(now).aim) * smoke;
                let velocity = aim_at(eye, chest, spec.speed, spread_degrees(skill) * spec.spread_scale / steady, now ^ u64::from(id.0) << 32);
                let hunt = matches!(c.task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Job(JobKey::Hunt { .. })));
                w.mark_kill(target, super::animals::corpse::keeps_corpse(self, hunt));
                let wear = super::research_effects::tool_wear(self, 1, now);
                let stamp = w.crossbow_stamp(id);
                self.rt.crossbow_refusals.entry(uuid).or_insert((now, 0, stamp)).0 = now;
                match w.crossbow_shoot(id, eye, velocity, &bow, wear) {
                    Ok(()) => {
                        self.rt.shots.insert(id, now);
                    }
                    Err(reason) => self.crossbow_refused(id, uuid, &reason),
                }
            }
        } else if !ready {
            self.rt.bow_draws.cancel(uuid);
        } else {
            let target_uuid = target_uuid.unwrap();
            if !self.rt.bow_draws.matches(uuid, &bow, target_uuid) {
                self.rt.bow_draws.cancel(uuid);
                self.rt.bow_draws.start(uuid, now, profile.as_ref().and_then(|p| p.warmup_ticks).unwrap_or(20), &bow, target_uuid, chest);
            }
            self.rt.bow_draws.aim(uuid, chest);
            if self.rt.bow_draws.finish(uuid, now).is_some() {
                let c = &self.colonists[i];
                let skill = c.skill(Work::Guard).max(c.skill(Work::Hunt));
                let curve = profile.as_ref().map_or(&[][..], |p| &p.accuracy);
                let steady = f64::from(c.frenzy(super::inspirations::Kind::ShootFrenzy, now) * c.tonics.effects(now).aim) * smoke;
                let velocity = loose(eye, chest, spec.speed, spread_degrees(skill) * spec.spread_scale / steady, curve, steady, now ^ u64::from(id.0) << 32);
                let hunt = matches!(c.task.as_ref().map(|t| &t.kind), Some(super::camp::TaskKind::Job(JobKey::Hunt { .. })));
                w.mark_kill(target, super::animals::corpse::keeps_corpse(self, hunt));
                let wear = super::research_effects::tool_wear(self, 1, now);
                let result = w.shoot(id, eye, velocity, &arrow, &bow, wear);
                if profile.is_some() {
                    let outcome = match &result { Ok(()) => "fired".to_owned(), Err(reason) => format!("refused: {reason:?}") };
                    self.rt.bow_draws.record_release(uuid, outcome);
                }
                if result.is_ok() {
                    self.rt.shots.insert(id, now);
                }
            }
        }
        let target = if distance < KEEP {
            Some(away(pos, foe, 0.0, 4.0))
        } else if !sees || distance > spec.range {
            Some(block_of(foe))
        } else if !clear {
            Some(away(pos, foe, 90.0, 2.0))
        } else {
            None
        };
        if let Some(target) = target {
            if self.colonists[i].body.can_sprint() {
                w.sprint_to(id, target, RUN);
            } else {
                w.walk_to(id, target, SPEED);
            }
        } else {
            w.stop(id);
        }
        if let Some(task) = self.colonists[i].task.as_mut() {
            task.since = now;
        }
        true
    }

    /// Drops the colonist's bow draw and crossbow load.
    pub(crate) fn cancel_draw(&mut self, uuid: u128) {
        self.rt.bow_draws.cancel(uuid);
        self.rt.crossbow_loads.remove(&uuid);
    }

    /// Draws the crossbow in hand; once the charge time has passed the colonist loads one arrow.
    fn draw_crossbow(&mut self, i: usize, w: &mut dyn World, now: u64) {
        let (id, uuid) = (self.colonists[i].id, self.colonists[i].uuid);
        let draw = self.rt.crossbow_loads.entry(uuid).or_insert((now, now));
        if now < draw.0 || now.saturating_sub(draw.1) > LOAD_STALE {
            *draw = (now, now);
        }
        draw.1 = now;
        if now - draw.0 >= crossbow_charge_ticks(w.crossbow_quick_charge(id)) {
            self.rt.crossbow_loads.remove(&uuid);
            let _ = w.crossbow_load(id);
        }
    }

    /// Puts a trip to the stockpile's arrows in front of the fight; false when there are none.
    fn fetch_arrows(&mut self, i: usize, w: &dyn World, pos: Vec3) -> bool {
        let near = block_of(pos);
        let Some((from, item, n)) = AMMO.into_iter().find_map(|a| self.source(w, a, near, &[]).map(|(from, n)| (from, a, n))) else { return false };
        let count = n.min(BUNDLE);
        self.reserve(from, item, count);
        let stage = self.supply_take_stage(w, from, item.to_owned(), count);
        let Some(task) = self.colonists[i].task.as_mut() else { return false };
        task.reserved.push((from, item.to_owned(), count));
        task.stages.push_front(stage);
        true
    }

    /// Whether a guard or hunter holds on to `item` when idle.
    pub(crate) fn keeps_ranged(&self, i: usize, w: &dyn World, item: &str) -> bool {
        let c = &self.colonists[i];
        (c.guards() || c.hired == Some(Work::Hunt)) && (is_ammo(item) || is_ranged(w, item))
    }

    /// The stockpile trip that arms a hunter, or a guard with no melee weapon to be had, with a bow and arrows.
    pub(crate) fn plan_bow(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        if !working_hands(&c.body, super::hand_use::threshold(&self.rt.rules)).supports(Requirement::TwoHanded) {
            return None;
        }
        let (id, hunter) = (c.id, c.hired == Some(Work::Hunt));
        if !hunter && (!c.guards() || self.wears_ward(i)) {
            return None;
        }
        let worn = w.equipment(id);
        let cargo = w.cargo(id);
        let here = w.colonist_pos(id).map(block_of).unwrap_or(self.center);
        let armed = worn.get(&Slot::MainHand).is_some_and(|h| super::camp::melee_rank(w, h).is_some()) || cargo.keys().any(|k| super::camp::melee_rank(w, k).is_some());
        if !hunter && (armed || self.source_where(w, here, |k| super::camp::melee_rank(w, k).is_some()).is_some()) {
            return None;
        }
        let arrows = AMMO.into_iter().find_map(|a| self.source(w, a, here, &[]).map(|(from, n)| (from, a, n)));
        let carries = AMMO.into_iter().any(|a| cargo.contains_key(a));
        let mut stages = Vec::new();
        let mut reserved = Vec::new();
        if weapon_for(w, id, &c.body, super::hand_use::threshold(&self.rt.rules)).is_none() {
            if !carries && arrows.is_none() {
                return None;
            }
            let (from, bow) = self.source_where(w, here, |k| is_ranged(w, k))?;
            stages.push(self.supply_take_stage(w, from, bow.clone(), 1));
            stages.push(Stage::new(from, Action::Equip { slot: Slot::MainHand, item: bow.clone() }));
            reserved.push((from, bow, 1));
        }
        if !carries {
            if let Some((from, item, n)) = arrows {
                let count = n.min(BUNDLE);
                stages.push(self.supply_take_stage(w, from, item.to_owned(), count));
                reserved.push((from, item.to_owned(), count));
            }
        }
        if stages.is_empty() {
            return None;
        }
        for (from, item, n) in &reserved {
            self.reserve(*from, item, *n);
        }
        super::infest::hive_free(self, i, Task::new(super::camp::TaskKind::Gear, stages, reserved, now))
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
    fn the_sideways_and_height_errors_of_a_shot_do_not_go_together() {
        let angles = |v: Vec3| (v[2].atan2(v[0]).to_degrees(), v[1].atan2(v[0].hypot(v[2])).to_degrees());
        let (from, to) = ([0.0, 65.0, 0.0], [29.0, 65.0, 0.0]);
        let (_, level) = angles(aim_at(from, to, BOW_SPEED, 0.0, 0));
        // Within a fifth of the spread both ways: one shot in 25.
        let true_both = (0..4_000u64)
            .map(|seed| angles(aim_at(from, to, BOW_SPEED, 5.0, seed)))
            .filter(|(yaw, pitch)| yaw.abs() < 1.0 && (pitch - level).abs() < 1.0)
            .count();
        assert!((110..=210).contains(&true_both), "{true_both} of 4000");
    }

    #[test]
    fn skill_narrows_the_spread_and_a_true_shot_flies_at_the_mark() {
        assert!(spread_degrees(1) > spread_degrees(5) && spread_degrees(5) > spread_degrees(10));
        let v = aim([0.0, 65.0, 0.0], [10.0, 65.0, 0.0], 0.0, 7);
        assert!(v[0] > 2.4 && v[1] > 0.0 && v[2].abs() < 1e-9, "{v:?}");
    }

    #[test]
    fn crossbow_shoots_faster_flatter_and_slower_to_reload_than_bow() {
        let bow = ShotSpec::for_weapon(false);
        let xbow = ShotSpec::for_weapon(true);
        assert!(xbow.speed > bow.speed);
        assert!(xbow.spread_scale < bow.spread_scale);
        assert!(xbow.range > bow.range);
        let v_bow = aim_at([0.0, 65.0, 0.0], [12.0, 65.0, 0.0], bow.speed, 0.0, 1);
        let v_xbow = aim_at([0.0, 65.0, 0.0], [12.0, 65.0, 0.0], xbow.speed, 0.0, 1);
        assert!(v_xbow[0] > v_bow[0], "crossbow flies faster: {v_xbow:?} vs {v_bow:?}");
        assert!(v_xbow[1] / v_xbow[0] < v_bow[1] / v_bow[0], "crossbow has a flatter arc");
        assert_eq!(shot_sound(false), "minecraft:entity.arrow.shoot");
        assert_eq!(shot_sound(true), "minecraft:item.crossbow.shoot");
    }

    #[test]
    fn firework_rockets_are_never_crossbow_ammo() {
        assert!(!is_ammo("minecraft:firework_rocket"));
    }

    #[test]
    fn tipped_arrows_are_ammo_and_summon_as_arrow_entities() {
        assert!(is_ammo("minecraft:tipped_arrow"));
        assert_eq!(arrow_entity_kind("minecraft:tipped_arrow"), "minecraft:arrow");
        assert_eq!(arrow_entity_kind("minecraft:arrow"), "minecraft:arrow");
        assert_eq!(arrow_entity_kind("minecraft:spectral_arrow"), "minecraft:spectral_arrow");
    }
}
