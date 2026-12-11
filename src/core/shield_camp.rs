//! #529: the camp's side of a colonist's shield and its hop before a strike (the rules are in `shield.rs`).

use super::camp::Camp;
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
        w.equipment(id).get(&Slot::OffHand).is_some_and(|s| shield::is_shield(s))
            && self.rt.shield_disabled.get(&id).is_none_or(|until| now >= *until)
            && shield::should_raise(pos, self.shield_threats())
    }

    /// Raises the shield and turns toward the nearest hostile while one is close; called while the colonist fights.
    pub(crate) fn guard_tick(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let id = self.colonists[i].id;
        let want = self.shield_up(w, i, pos, now) && !self.rt.downed.contains(&id);
        match shield::raise_step(self.rt.shield_raised.contains(&id), want) {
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

    /// Lowers a raised shield (swing, shot, axe hit, no hostile left, downed).
    pub(crate) fn lower_shield(&mut self, i: usize, w: &mut dyn World) {
        let id = self.colonists[i].id;
        if self.rt.shield_raised.remove(&id) {
            let _ = w.lower_shield(id);
        }
    }

    /// Lowers every raised shield whose reason is gone; runs with the threat scan.
    pub(crate) fn guard_upkeep(&mut self, w: &mut dyn World, now: u64) {
        let raised: Vec<_> = self.rt.shield_raised.iter().copied().collect();
        for id in raised {
            let Some(i) = self.index(id) else {
                self.rt.shield_raised.remove(&id);
                continue;
            };
            let keep = w.colonist_pos(id).is_some_and(|pos| self.shield_up(w, i, pos, now) && !self.rt.downed.contains(&id));
            if !keep {
                self.lower_shield(i, w);
            }
        }
    }

    /// Whether a raised shield stopped `hit`; wears it and starts the axe cooldown.
    pub(crate) fn shield_blocks(&mut self, i: usize, w: &mut dyn World, hit: &super::Hit, now: u64) -> bool {
        let id = self.colonists[i].id;
        let (Some(pos), Some(yaw)) = (w.colonist_pos(id), w.facing_yaw(id)) else { return false };
        let offhand = w.equipment(id).get(&Slot::OffHand).cloned();
        let disabled = self.rt.shield_disabled.get(&id).is_some_and(|until| now < *until);
        let raised = self.shield_up(w, i, pos, now) || (!disabled && offhand.as_deref().is_some_and(shield::is_shield) && shield::is_projectile(&hit.source) && hit.from.is_some());
        let Some(blocked) = shield::blocks(hit, offhand.as_deref(), pos, yaw, raised, disabled) else { return false };
        if blocked.wear > 0 {
            let _ = w.wear_offhand(id, blocked.wear);
        }
        if blocked.disabled {
            self.rt.shield_disabled.insert(id, now + shield::DISABLE_TICKS);
            self.lower_shield(i, w);
        }
        true
    }

    /// Hops once at the start of a melee swing when it is cheap and safe, so the strike lands while falling.
    pub(crate) fn crit_hop(&mut self, i: usize, w: &mut dyn World, pos: Vec3, target: Vec3) {
        let id = self.colonists[i].id;
        let Some(m) = w.motion(id) else { return };
        let above = [pos[0].floor() as i32, pos[1].floor() as i32 + 2, pos[2].floor() as i32];
        let safe = !m.climbing && !m.in_water && w.block_id(above).is_none() && !self.rt.downed.contains(&id);
        if shield::should_hop(flat2(pos, target).sqrt(), m.on_ground, safe) {
            let _ = w.hop(id);
        }
    }
}
