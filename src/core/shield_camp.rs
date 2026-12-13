//! #529: the camp's side of a colonist's shield and its hop before a strike (the rules are in `shield.rs`).

use super::camp::{Camp, TaskKind};
use super::shield;
use super::{Slot, Vec3, World};

/// Mobs that shoot, so their blows count from far away.
fn shoots(kind: &str) -> bool {
    let short = kind.rsplit(':').next().unwrap_or(kind);
    matches!(short, "skeleton" | "stray" | "bogged" | "pillager" | "blaze" | "ghast" | "witch" | "llama" | "snow_golem" | "breeze")
}

fn flat2(a: Vec3, b: Vec3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

impl Camp {
    fn shield_threats(&self) -> Vec<(Vec3, bool)> {
        self.rt.threats.iter().filter(|t| t.hostile).map(|t| (t.pos, shoots(&t.kind))).collect()
    }

    fn shield_up(&self, w: &dyn World, i: usize, pos: Vec3, now: u64) -> bool {
        let id = self.colonists[i].id;
        self.rt.shield_disabled.get(&id).is_none_or(|until| now >= *until)
            && !self.rt.threats.is_empty()
            && w.equipment(id).get(&Slot::OffHand).is_some_and(|s| shield::is_shield(s))
            && shield::should_raise(pos, self.shield_threats())
    }

    /// Raises the shield and turns toward the nearest hostile while one is close; called while the colonist fights.
    pub(crate) fn guard_tick(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let id = self.colonists[i].id;
        let up = self.rt.shield_raised.contains(&id);
        if !up && !w.equipment(id).get(&Slot::OffHand).is_some_and(|s| shield::is_shield(s)) {
            return;
        }
        let want = !self.rt.downed.contains(&id) && self.shield_up(w, i, pos, now);
        match shield::raise_step(up, want) {
            shield::Raise::Up => {
                if w.raise_shield(id) {
                    self.rt.shield_raised.insert(id);
                }
            }
            shield::Raise::Down => self.lower_shield(i, w),
            shield::Raise::Keep => {}
        }
        if want {
            if let Some(near) = self.rt.threats.iter().filter(|t| t.hostile).min_by(|a, b| flat2(pos, a.pos).total_cmp(&flat2(pos, b.pos))).map(|t| t.pos) {
                w.gesture(id, near, false);
            }
        }
    }

    /// Whether the colonist is asleep, being carried, eating or carrying someone: no shield raising.
    fn shield_busy(&self, i: usize) -> bool {
        let id = self.colonists[i].id;
        matches!(self.colonists[i].task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep | TaskKind::Eat)) || self.colonists[i].asleep || self.rt.carrying.iter().any(|(p, c)| *p == id || *c == id)
    }

    /// Lowers a raised shield (swing, shot, axe hit, no hostile left, downed).
    pub(crate) fn lower_shield(&mut self, i: usize, w: &mut dyn World) {
        let id = self.colonists[i].id;
        if self.rt.shield_raised.remove(&id) {
            let _ = w.lower_shield(id);
        }
    }

    /// Lowers every raised shield whose reason is gone and raises the shield of a colonist with a hostile close by; runs with the threat scan.
    pub(crate) fn guard_upkeep(&mut self, w: &mut dyn World, now: u64) {
        let raised: Vec<_> = self.rt.shield_raised.iter().copied().collect();
        for id in raised {
            let Some(i) = self.index(id) else {
                self.rt.shield_raised.remove(&id);
                continue;
            };
            let keep = w.colonist_pos(id).is_some_and(|pos| !self.rt.downed.contains(&id) && !self.shield_busy(i) && self.shield_up(w, i, pos, now));
            if !keep {
                self.lower_shield(i, w);
            }
        }
        let alive: Vec<_> = self.colonists.iter().map(|c| c.id).collect();
        self.rt.hopped.retain(|id| alive.contains(id));
        if !self.rt.threats.iter().any(|t| t.hostile) {
            return;
        }
        for i in 0..self.colonists.len() {
            let id = self.colonists[i].id;
            if self.rt.shield_raised.contains(&id) || self.shield_busy(i) {
                continue;
            }
            if let Some(pos) = w.colonist_pos(id) {
                self.guard_tick(i, w, pos, now);
            }
        }
    }

    /// Whether a raised shield stopped `hit`; wears it and starts the axe cooldown.
    pub(crate) fn shield_blocks(&mut self, i: usize, w: &mut dyn World, hit: &super::Hit, now: u64) -> bool {
        let id = self.colonists[i].id;
        let (Some(pos), Some(yaw)) = (w.colonist_pos(id), w.facing_yaw(id)) else { return false };
        let offhand = w.equipment(id).get(&Slot::OffHand).cloned();
        let disabled = self.rt.shield_disabled.get(&id).is_some_and(|until| now < *until);
        let raised = self.rt.shield_raised.contains(&id) && !self.rt.downed.contains(&id);
        let Some(blocked) = shield::blocks(hit, offhand.as_deref(), pos, yaw, raised, disabled) else { return false };
        if blocked.wear > 0 && matches!(w.wear_offhand(id, blocked.wear), Ok(true)) {
            self.lower_shield(i, w);
        }
        if blocked.disabled {
            self.rt.shield_disabled.insert(id, now + shield::DISABLE_TICKS);
            self.lower_shield(i, w);
        }
        true
    }

    /// Hops once per swing, timed so the strike lands while falling, when it is cheap and safe; whether it hopped.
    pub(crate) fn crit_hop(&mut self, i: usize, w: &mut dyn World, pos: Vec3, target: Vec3) -> bool {
        let id = self.colonists[i].id;
        let Some(m) = w.motion(id) else { return false };
        if m.climbing || m.in_water || self.rt.downed.contains(&id) || !shield::should_hop(flat2(pos, target).sqrt(), m.on_ground, true) {
            return false;
        }
        let cell = |p: Vec3, dy: i32| [p[0].floor() as i32, p[1].floor() as i32 + dy, p[2].floor() as i32];
        let (dx, dz) = (target[0] - pos[0], target[2] - pos[2]);
        let len = dx.hypot(dz).max(1e-6);
        let ahead = [pos[0] + dx / len, pos[1], pos[2] + dz / len];
        let hazard = |id: &str| shield::hazardous_block(id);
        let solid_under = |p: Vec3| w.block_id(cell(p, -1)).is_some_and(|b| !hazard(&b));
        let clear_at = |p: Vec3| (0..=1).all(|dy| w.block_id(cell(p, dy)).is_none_or(|b| !hazard(&b)));
        let headroom = w.block_id(cell(pos, 2)).is_none();
        if !(headroom && solid_under(pos) && solid_under(ahead) && clear_at(pos) && clear_at(ahead)) {
            return false;
        }
        w.stop(id);
        w.hop(id)
    }
}
