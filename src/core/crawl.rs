//! Crawling, as in the colony sim 1.5: a downed colonist who is awake and has a working arm does not just
//! lie there. Left alone for a while they drag themselves to a bed; from a monster or a fire they
//! crawl away at once; and they hold still for whoever comes to carry, tend or feed them. They do no
//! work. Numbers: the CrawlSpeed stat (0.6 cells a second at 100 % manipulation); "after some time"
//! has no published number, so the waits here are ours.

use super::body::{Capacities, DOWNED_BELOW};
use super::camp::{Camp, DANGER, block_of};
use super::jobs::JobKey;
use super::recreation::Pose;
use super::{BlockView, ColonistId, Pos, Vec3, World, short};
use crate::line;

/// Blocks a second at 100 % manipulation (the colony sim's CrawlSpeed).
pub const BLOCKS_PER_SEC: f32 = 0.6;
/// Ticks a downed colonist waits for help before setting off for a bed.
pub const WAIT_TICKS: u64 = 400;
/// Ticks without getting any nearer before they give up ... TODO(sunrise-org/sunrise#8298): with a per-mob path
/// max rise, crawlers would never plan a climb and this give-up could go.
pub const STUCK_TICKS: u64 = 300;
/// ... and how long they then lie before they try again.
pub const RETRY_TICKS: u64 = 1200;
/// Fire or lava this many blocks away drives them off.
pub const FIRE_REACH: i32 = 2;
/// How far ahead they head when getting away.
const FLEE_BLOCKS: f64 = 6.0;
/// The colonist entity's movement speed attribute when unhurt (a villager's).
pub const BASE_SPEED: f64 = 0.5;

/// Blocks a second this body crawls; 0 when it cannot (unconscious, or no arm that works).
pub fn speed(caps: &Capacities) -> f32 {
    if caps.consciousness < DOWNED_BELOW {
        return 0.0;
    }
    BLOCKS_PER_SEC * caps.manipulation.max(0.0)
}

/// The walk-order speed that makes an unhurt colonist entity cover `blocks_per_sec` on level ground.
/// A mob's ground speed goes with the square of (order speed x speed attribute): it is both the
/// acceleration and the length of the move input, and ground friction leaves 2.1586 ticks of it.
pub fn walk_modifier(blocks_per_sec: f32) -> f64 {
    (f64::from(blocks_per_sec.max(0.0)) / 20.0 / 2.1586).sqrt() / BASE_SPEED
}

/// The movement speed attribute for a walk speed relative to a healthy person (0.5 = half as fast):
/// the square root of it, as ground speed goes with the square of the attribute.
pub fn speed_attribute(factor: f32) -> f64 {
    BASE_SPEED * f64::from(factor.max(0.0)).sqrt()
}

/// One downed colonist's crawl (runtime, never saved).
#[derive(Clone, Debug, Default)]
pub struct Crawl {
    /// When they went down.
    pub since: u64,
    /// Whether they are under way now.
    pub moving: bool,
    goal: Pos,
    best: f64,
    progress_at: u64,
    retry_at: u64,
    /// Last cell that received a crawling blood trail stain (NEW-BLOOD1).
    last_trail: Option<Pos>,
}

impl Crawl {
    pub fn new(now: u64) -> Crawl {
        Crawl { since: now, best: f64::INFINITY, progress_at: now, ..Crawl::default() }
    }
}

/// Where a crawl heads: out of danger, or to a bed.
enum Heading {
    Away(Pos),
    Bed(Pos),
}

impl Camp {
    /// Whether the colonist is dragging themselves somewhere now.
    pub fn colonist_crawling(&self, id: ColonistId) -> bool {
        self.rt.crawl.get(&id).is_some_and(|c| c.moving)
    }

    /// Each tick of a downed colonist who is out of bed.
    pub(crate) fn crawl_step(&mut self, i: usize, w: &mut dyn World, pos: Vec3, now: u64) {
        let c = &self.colonists[i];
        let id = c.id;
        let pace = speed(&c.capacities());
        let held = c.prisoner.is_some() || c.leaving.is_some() || self.rt.carrying.iter().any(|(p, _)| *p == id);
        if pace <= 0.0 || held {
            self.stop_crawl(i, w);
            return;
        }
        let heading = match self.crawl_away(&*w, pos) {
            Some(away) => Some(Heading::Away(away)),
            None => {
                // Someone is coming: hold still for them.
                let helped = self.rt.claims.keys().any(|k| matches!(k, JobKey::Rescue { patient } | JobKey::Treat { patient } | JobKey::FeedPatient { patient } if *patient == id.0));
                let state = self.rt.crawl.entry(id).or_insert_with(|| Crawl::new(now));
                let waiting = now < state.since + WAIT_TICKS || now < state.retry_at;
                if helped || waiting { None } else { self.rescue_dest(&self.colonists[i], block_of(pos)).filter(|&b| !super::infest::keeps_out(self, &self.colonists[i], b)).map(Heading::Bed) }
            }
        };
        let (goal, bed) = match heading {
            None => {
                self.stop_crawl(i, w);
                return;
            }
            Some(Heading::Away(p)) => (p, None),
            Some(Heading::Bed(p)) => (p, Some(p)),
        };
        let off = [pos[0] - (goal[0] as f64 + 0.5), pos[1] - goal[1] as f64, pos[2] - (goal[2] as f64 + 0.5)];
        let flat = (off[0] * off[0] + off[2] * off[2]).sqrt();
        if let Some(bed) = bed {
            if flat <= 1.8 && off[1].abs() <= 1.0 {
                self.crawl_into_bed(i, w, bed, now);
                return;
            }
        }
        let state = self.rt.crawl.entry(id).or_insert_with(|| Crawl::new(now));
        if state.goal != goal || !state.moving {
            // A new way to go: the progress clock starts again.
            (state.goal, state.best, state.progress_at) = (goal, f64::INFINITY, now);
        }
        let left = flat + off[1].abs();
        if left < state.best - 0.5 {
            (state.best, state.progress_at) = (left, now);
        } else if now >= state.progress_at + STUCK_TICKS {
            // No way there for one who cannot climb: lie a while.
            state.retry_at = now + RETRY_TICKS;
            self.stop_crawl(i, w);
            return;
        }
        if !state.moving {
            state.moving = true;
            w.set_pose(id, Pose::Crawl as u8);
            w.set_move_speed(id, 1.0);
        }
        // NEW-BLOOD1: crawling bleeding colonists leave a level-1 blood trail along their path.
        if self.colonists[i].body.bleed_rate() > 0.0 {
            let cell = super::filth_sources::feet_cell(pos);
            let leave = self.rt.crawl.get(&id).is_none_or(|s| s.last_trail != Some(cell));
            if leave {
                if let Some(s) = self.rt.crawl.get_mut(&id) {
                    s.last_trail = Some(cell);
                }
                self.add_filth(w, cell, super::filth::Kind::Blood, 1);
            }
        }
        w.set_downed_body(id, true, true);
        w.walk_to(id, goal, walk_modifier(pace));
    }

    /// Ends a crawl under way: they lie where they are.
    pub(crate) fn stop_crawl(&mut self, i: usize, w: &mut dyn World) {
        let id = self.colonists[i].id;
        let Some(state) = self.rt.crawl.get_mut(&id) else { return };
        if !std::mem::take(&mut state.moving) {
            return;
        }
        w.stop(id);
        w.set_pose(id, Pose::Lie as u8);
        w.set_move_speed(id, 0.0);
        w.set_downed_body(id, !self.colonists[i].asleep, false);
    }

    /// Where to crawl to get away from a monster or a fire close by; `None` when all is quiet.
    fn crawl_away(&self, w: &dyn World, pos: Vec3) -> Option<Pos> {
        let flat = |a: Vec3| (a[0] - pos[0]).powi(2) + (a[2] - pos[2]).powi(2);
        let threat = self
            .rt
            .threats
            .iter()
            .filter(|t| !self.sparing(w, t) && flat(t.pos) + (t.pos[1] - pos[1]).powi(2) < DANGER * DANGER)
            .min_by(|a, b| flat(a.pos).total_cmp(&flat(b.pos)))
            .map(|t| t.pos);
        let danger = threat.or_else(|| fire_near(w, block_of(pos)).map(|p| [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]))?;
        let (dx, dz) = (pos[0] - danger[0], pos[2] - danger[2]);
        let len = (dx * dx + dz * dz).sqrt();
        // Right on top of it: any way out will do.
        let (dx, dz) = if len < 0.1 { (1.0, 0.0) } else { (dx / len, dz / len) };
        Some(block_of([pos[0] + dx * FLEE_BLOCKS, pos[1], pos[2] + dz * FLEE_BLOCKS]))
    }

    /// At the bedside: they pull themselves in and stay, as one carried there does.
    fn crawl_into_bed(&mut self, i: usize, w: &mut dyn World, bed: Pos, now: u64) {
        let id = self.colonists[i].id;
        self.stop_crawl(i, w);
        if w.lay_in_bed(id, bed).is_err() {
            if let Some(state) = self.rt.crawl.get_mut(&id) {
                state.retry_at = now + RETRY_TICKS;
            }
            return;
        }
        w.set_downed_body(id, false, false);
        self.settle_in_bed(i, bed, now);
        let name = self.colonists[i].name.clone();
        self.rt.jail.notes.push(line!("message.foundry_settlements.colonist_crawled", "%s crawled to a bed.", name));
    }
}

/// The nearest fire or lava within [`FIRE_REACH`] of `at` (a lit hearth or campfire is not one).
fn fire_near(w: &dyn World, at: Pos) -> Option<Pos> {
    let r = FIRE_REACH;
    (-r..=r)
        .flat_map(|x| (-1..=1).flat_map(move |y| (-r..=r).map(move |z| [x, y, z])))
        .map(|d| [at[0] + d[0], at[1] + d[1], at[2] + d[2]])
        .filter(|&p| matches!(w.block(p), BlockView::Block { ref id, .. } if matches!(short(id), "fire" | "soul_fire" | "lava")))
        .min_by_key(|p| super::manhattan(*p, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Body, Kind, Side};

    fn without(parts: &[(Kind, Side)]) -> Capacities {
        let mut b = Body::new();
        for &(kind, side) in parts {
            let i = b.find(kind, side).expect("part");
            b.force_state(i, crate::core::body::State::Missing);
        }
        b.capacities()
    }

    #[test]
    fn crawl_speed_is_the_references_by_manipulation() {
        let legs = [(Kind::Leg, Side::Left), (Kind::Leg, Side::Right)];
        assert!((speed(&Body::new().capacities()) - 0.6).abs() < 1e-6);
        let caps = without(&legs);
        assert!((speed(&caps) - 0.6 * caps.manipulation).abs() < 1e-6 && speed(&caps) > 0.5, "{}", speed(&caps));
        // An arm fewer: about half the pace.
        let one_arm = speed(&without(&[legs[0], legs[1], (Kind::Arm, Side::Left)]));
        assert!((one_arm - speed(&caps) / 2.0).abs() < 0.02, "{one_arm}");
        assert_eq!(speed(&without(&[legs[0], legs[1], (Kind::Arm, Side::Left), (Kind::Arm, Side::Right)])), 0.0);
    }

    #[test]
    fn the_unconscious_do_not_crawl() {
        let mut b = Body::new();
        b.blood = 0.15;
        assert_eq!(speed(&b.capacities()), 0.0);
    }

    #[test]
    fn walk_speeds_follow_the_square_law() {
        // Ground speed = 2.1586 (order x attribute)^2 blocks a tick.
        let blocks_per_sec = |order: f64, attribute: f64| 2.1586 * (order * attribute).powi(2) * 20.0;
        assert!((blocks_per_sec(walk_modifier(0.6), BASE_SPEED) - 0.6).abs() < 1e-4);
        let full = blocks_per_sec(0.6, speed_attribute(1.0));
        let third = blocks_per_sec(0.6, speed_attribute(0.3));
        assert!((third / full - 0.3).abs() < 1e-4, "{third} of {full}");
        // One peg leg (moving 30 %) walks faster than anyone crawls.
        assert!(third > f64::from(BLOCKS_PER_SEC));
        assert_eq!(speed_attribute(0.0), 0.0);
    }
}
