//! EV8: ash fall. Whoever has no roof overhead suffers for it: colonists and planted crops.

use super::body::Capacities;
use super::camp::{Camp, SOCIAL_EVERY, ZoneKind};
use super::claims::{self, Claim};
use super::recreation::roll;
use super::{Pos, World, deteriorate, exposure, thoughts};
use serde::{Deserialize, Serialize};

pub const ASH_TICKS: u64 = 60_000;
/// Unroofed ticks from healthy to the worst sickness.
pub const SICKEN_TICKS: f32 = 120_000.0;
/// Sheltered (or ash-free) ticks from the worst sickness to healthy.
pub const RECOVER_TICKS: f32 = 48_000.0;
/// Severity from which the sickness is felt.
pub const FELT: f32 = 0.2;
pub const WITHER_EVERY: u64 = 1_200;
/// One in this many unroofed crops withers each pass.
const WITHER_ODDS: u64 = 10;
/// Ticks between two rows of the claim read for crops outside farm zones; one row keeps each tick cheap.
const SWEEP_EVERY: u64 = 50;
/// One in this many unroofed crops withers each time the sweep reaches it.
const SWEEP_ODDS: u64 = 2;
/// How far below and above the claim's heart the sweep looks.
const SWEEP_DEPTH: i32 = 16;
const SWEEP_HEIGHT: i32 = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AshState {
    pub until: u64,
    pub last: u64,
    pub next_wither: u64,
    /// The next row of the claim the sweep reads.
    pub row: u32,
    pub next_sweep: u64,
}

impl AshState {
    pub fn active(&self, now: u64) -> bool {
        self.until > now
    }

    pub fn start(&mut self, now: u64, span: u64) {
        self.until = self.until.max(now.saturating_add(span));
        self.next_wither = now.saturating_add(WITHER_EVERY);
    }
}

/// Lowers breathing and consciousness by the ash sickness.
pub fn apply(c: &mut Capacities, severity: f32) {
    if severity >= FELT {
        c.breathing *= 1.0 - 0.3 * severity;
        c.consciousness *= 1.0 - 0.2 * severity;
    }
}

fn roofed(w: &dyn World, p: Pos) -> bool {
    deteriorate::roof_scan(|dy| w.block([p[0], p[1] + dy, p[2]]).id().is_some())
}

fn wither_seed(now: u64, at: Pos) -> u64 {
    now ^ (at[0] as u64).wrapping_mul(0x9E37_79B9) ^ (at[2] as u64).wrapping_mul(0x85EB_CA6B)
}

impl Camp {
    pub(crate) fn ash_pass(&mut self, w: &mut dyn World, now: u64) {
        let ash = &mut self.trade.events.ash;
        let active = ash.active(now);
        let last = std::mem::replace(&mut ash.last, now);
        let ticks = if last == 0 {
            SOCIAL_EVERY
        } else {
            now.saturating_sub(last)
                .min(u64::from(exposure::OFFLINE_CAP))
        } as f32;
        for c in &mut self.colonists {
            if !active && c.ash_sickness == 0.0 {
                continue;
            }
            let Some(pos) = w.colonist_pos(c.id) else {
                continue;
            };
            let spot = [
                pos[0].floor() as i32,
                pos[1].floor() as i32,
                pos[2].floor() as i32,
            ];
            // Two up from the feet: the block at head height is not a roof.
            let out = active && !roofed(w, [spot[0], spot[1] + 1, spot[2]]);
            let change = if out {
                ticks / SICKEN_TICKS
            } else {
                -ticks / RECOVER_TICKS
            };
            c.ash_sickness = (c.ash_sickness + change).clamp(0.0, 1.0);
            if out {
                c.thoughts.add(&thoughts::ASH_OUTDOORS, now, &c.traits);
            }
            if c.ash_sickness >= FELT {
                c.thoughts.add(&thoughts::ASH_SICKNESS, now, &c.traits);
            }
        }
        if active && now >= self.trade.events.ash.next_wither {
            self.trade.events.ash.next_wither = now + WITHER_EVERY;
            self.ash_wither(w, now);
        }
    }

    /// Withers open-sky crops the player planted outside farm zones, one row of the claim at a time.
    pub(crate) fn ash_sweep(&mut self, w: &mut dyn World, now: u64) {
        let ash = &mut self.trade.events.ash;
        if !ash.active(now) || (now < ash.next_sweep && ash.next_sweep <= now + SWEEP_EVERY) {
            return;
        }
        ash.next_sweep = now + SWEEP_EVERY;
        let claim = Claim::of(self);
        let heart = claim.heart();
        let [cx, cz] = claims::chunk(heart);
        let width = (2 * claim.radius + 1) * 16;
        let (x0, z0) = ((cx - claim.radius) * 16, (cz - claim.radius) * 16);
        let farmed = |p: Pos| {
            let soil = [p[0], p[1] - 1, p[2]];
            self.zones
                .iter()
                .any(|z| z.kind == ZoneKind::Farm && (z.contains(p) || z.contains(soil)))
        };
        let row = self.trade.events.ash.row % width.max(1) as u32;
        let z = z0 + row as i32;
        let mut hit = Vec::new();
        for x in x0..x0 + width {
            // The first block from above: anything under it is sheltered.
            let top = (heart[1] - SWEEP_DEPTH..=heart[1] + SWEEP_HEIGHT)
                .rev()
                .find_map(|y| Some(([x, y, z], w.block([x, y, z]).id()?.to_owned())));
            let Some((at, id)) = top else { continue };
            if super::crops::def(&id).is_some()
                && !farmed(at)
                && !w.foreign_claim(at, heart)
                && roll(wither_seed(now, at)) % SWEEP_ODDS == 0
                && !roofed(w, at)
            {
                hit.push(at);
            }
        }
        self.trade.events.ash.row = (row + 1) % width.max(1) as u32;
        for at in hit {
            w.event_set_block(at, "minecraft:air");
        }
    }

    fn ash_wither(&mut self, w: &mut dyn World, now: u64) {
        let mut hit = Vec::new();
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Farm) {
            for p in z.cells() {
                // A zone may mark the soil only, leaving its crop one above.
                for at in [p, [p[0], p[1] + 1, p[2]]] {
                    let crop = w
                        .block(at)
                        .id()
                        .is_some_and(|id| super::crops::def(id).is_some());
                    if crop
                        && !hit.contains(&at)
                        && roll(wither_seed(now, at)) % WITHER_ODDS == 0
                        && !roofed(w, at)
                    {
                        hit.push(at);
                    }
                }
            }
        }
        for at in hit {
            w.event_set_block(at, "minecraft:air");
        }
    }
}
