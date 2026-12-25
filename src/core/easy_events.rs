//! World effects, gatherings and letters of the easy random events (#173).

use super::camp::{Camp, block_of};
use super::claims::Claim;
use super::event_log::{self, Outcome};
use super::events::{FestivalEffect, FestivalKind};
use super::garments::Quality;
use super::power::PowerNode;
use super::recreation::roll;
use super::thoughts::{DAY, DEFAULT_MULT};
use super::traders;
use super::{BlockView, Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};

pub(crate) const BLIGHT_SEARCH: i32 = 32;
pub(crate) const BLIGHT_MAX: u32 = 48;
/// Ticks an infected crop lives before it dies and passes the blight on.
pub(crate) const BLIGHT_STEP: u64 = 1200;
/// Blocks from the gathering spot that count as being at the feast.
const FEAST_REACH2: f64 = 36.0;
pub(crate) const FEAST_THOUGHT: &str = "attended_feast";
const SKY_THOUGHT: &str = "saw_night_lights";
const GRASS_SEARCH: i32 = 16;

const NATURAL: [&str; 17] = [
    "grass_block",
    "dirt",
    "coarse_dirt",
    "rooted_dirt",
    "podzol",
    "mud",
    "stone",
    "deepslate",
    "granite",
    "diorite",
    "andesite",
    "gravel",
    "sand",
    "red_sand",
    "sandstone",
    "short_grass",
    "snow_block",
];

fn is_natural(id: &str) -> bool {
    id.strip_prefix("minecraft:")
        .is_some_and(|name| NATURAL.contains(&name))
}

fn offset(p: Pos, dx: i32, dy: i32, dz: i32) -> Pos {
    [p[0] + dx, p[1] + dy, p[2] + dz]
}

/// The first air cell above solid ground in the column of `at`, within a few blocks of its height.
fn ground(w: &dyn World, at: Pos) -> Option<Pos> {
    (-6..=6).rev().map(|dy| offset(at, 0, dy, 0)).find(|&p| {
        matches!(w.block(p), BlockView::Air)
            && matches!(w.block(offset(p, 0, -1, 0)), BlockView::Block { .. })
    })
}

/// Sparks at one cable, buffer or machine within `radius` of `at`: fire beside an exposed one, or a
/// soaked cable burns.
pub(crate) fn short_circuit(w: &mut dyn World, at: Pos, radius: u32, seed: u64) -> bool {
    let r = radius.min(32) as i32;
    let mut sparks = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            for dy in -6..=6 {
                let p = offset(at, dx, dy, dz);
                let BlockView::Block { id, .. } = w.block(p) else {
                    continue;
                };
                let Some(node) = PowerNode::from_block(&id, None).filter(|n| !matches!(n, PowerNode::BurntCable | PowerNode::NetworkCable)) else {
                    continue;
                };
                let around = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]].map(|[x, y, z]| offset(p, x, y, z));
                // Water is replaceable, so it reads as air: no fire can stand in it.
                match around.iter().find(|&&n| matches!(w.block(n), BlockView::Air) && !w.is_water(n)) {
                    Some(&air) => sparks.push((air, "minecraft:fire")),
                    None if matches!(node, PowerNode::Cable { .. }) && around.iter().any(|&n| w.is_water(n)) => {
                        sparks.push((p, super::power::BURNT_CABLE_BLOCK));
                    }
                    None => {}
                }
            }
        }
    }
    if sparks.is_empty() {
        return false;
    }
    let (spot, block) = sparks[(roll(seed) % sparks.len() as u64) as usize];
    w.event_set_block(spot, block)
}

/// A blight still at work: the crops that are infected but not yet dead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blight {
    pub sick: Vec<Pos>,
    /// Crops infected so far, dead ones included.
    pub taken: u32,
    pub radius: u32,
    pub next: u64,
}

fn is_crop(w: &dyn World, p: Pos) -> bool {
    matches!(w.block(p), BlockView::Block { ref id, .. } if super::crops::def(id).is_some())
}

/// Infects the healthy crops within reach of `from`.
fn infect(w: &dyn World, from: Pos, heart: Pos, blight: &mut Blight) {
    let r = blight.radius.min(32) as i32;
    for dx in -r..=r {
        for dz in -r..=r {
            for dy in -1..=1 {
                let p = offset(from, dx, dy, dz);
                if p != from && blight.taken < BLIGHT_MAX && !blight.sick.contains(&p) && is_crop(w, p) && !w.foreign_claim(p, heart) {
                    blight.sick.push(p);
                    blight.taken += 1;
                }
            }
        }
    }
}

/// Sets fire to tall grass near `near`, outside every claim, with `chance` percent.
pub(crate) fn grass_fire(camp: &Camp, w: &mut dyn World, near: Pos, chance: u8, seed: u64) -> bool {
    if roll(seed) % 100 >= u64::from(chance) {
        return false;
    }
    let claim = Claim::of(camp);
    let heart = claim.heart();
    let mut grass = Vec::new();
    for dx in -GRASS_SEARCH..=GRASS_SEARCH {
        for dz in -GRASS_SEARCH..=GRASS_SEARCH {
            for dy in -6..=6 {
                let p = offset(near, dx, dy, dz);
                if matches!(w.block(p), BlockView::Block { ref id, .. } if id == "minecraft:short_grass" || id == "minecraft:tall_grass")
                    && !claim.holds(p)
                    && !w.foreign_claim(p, heart)
                {
                    grass.push(p);
                }
            }
        }
    }
    if grass.is_empty() {
        return false;
    }
    let spot = grass[(roll(seed ^ 0x6A55) % grass.len() as u64) as usize];
    w.event_set_block(spot, "minecraft:fire")
}

/// What a falling crate smashes through.
fn fragile(id: &str) -> bool {
    id.ends_with("_leaves") || id.contains("glass") || id == "minecraft:ice"
}

fn ore(seed: u64) -> &'static str {
    match roll(seed) % 100 {
        0..45 => "minecraft:iron_ore",
        45..80 => "minecraft:copper_ore",
        80..97 => "minecraft:gold_ore",
        _ => "minecraft:diamond_ore",
    }
}

const CRATE_HEIGHT: i32 = 24;
pub const CRATE_FALL: u64 = 60;
pub(crate) const CRATE_RETRY: u64 = 200;
/// Crates on their way at once; those over unloaded ground wait without a limit in time.
pub(crate) const CRATES_MAX: usize = 64;
/// A day of refused fills and the crate is given up.
const CRATE_TRIES: u16 = (DAY / CRATE_RETRY) as u16;
const MAD_FORGET: u64 = 10 * DAY;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallingCrate {
    pub spot: Pos,
    pub table: String,
    /// When it lands, or is tried again after a refused fill.
    pub due: u64,
    /// Refused fills so far.
    #[serde(default)]
    pub tries: u16,
    /// The barrel at `spot` is filled; only the drop of what did not fit is left.
    #[serde(default)]
    pub rest: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadAnimal {
    pub uuid: u128,
    pub since: u64,
    #[serde(default)]
    pub saw_day: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MadState {
    #[default]
    Unloaded,
    Gone,
    Awake,
    Asleep,
}

/// Where the crate was set down; `None` while it cannot be yet.
fn land(w: &mut dyn World, c: &FallingCrate) -> Option<Pos> {
    let mut spot = c.spot;
    let mut shell = false;
    match w.block(spot) {
        BlockView::Unloaded => return None,
        BlockView::Air => {}
        BlockView::Block { ref id, .. } if id == "minecraft:barrel" && w.container(spot).is_some_and(|held| held.is_empty()) => {
            // The falling block's own barrel is filled as it stands, unless it has leaves or glass to smash.
            if !matches!(w.block(offset(spot, 0, -1, 0)), BlockView::Block { ref id, .. } if fragile(id)) {
                return w.event_crate(spot, &c.table).then_some(spot);
            }
            shell = true;
        }
        BlockView::Block { .. } => {
            spot = ground(w, spot)?;
        }
    }
    let under = offset(spot, 0, -1, 0);
    let lands = match w.block(under) {
        BlockView::Block { ref id, .. } if fragile(id) => under,
        _ => spot,
    };
    if !w.event_crate(lands, &c.table) {
        return None;
    }
    // Only once the crate is down, so that a refused try changes nothing.
    if shell {
        w.event_set_block(spot, "minecraft:air");
    }
    Some(lands)
}

impl Camp {
    /// Loaded ground just past the claim's edge, far enough that the whole crater lies outside it.
    pub(crate) fn meteor_spot(&self, w: &dyn World, radius: u32, seed: u64) -> Option<Pos> {
        let claim = Claim::of(self);
        let heart = claim.heart();
        let (cx, cz) = (heart[0].div_euclid(16), heart[2].div_euclid(16));
        let margin = radius as i32 + 1;
        let low = |c: i32| (c - claim.radius) * 16 - margin;
        let high = |c: i32| (c + claim.radius) * 16 + 15 + margin;
        (0..16u64).find_map(|k| {
            let pick = roll(seed ^ k.wrapping_mul(0x51));
            let along = ((pick >> 8) % 33) as i32 - 16;
            let (x, z) = match (pick % 4 + k) % 4 {
                0 => (low(cx), heart[2] + along),
                1 => (high(cx), heart[2] + along),
                2 => (heart[0] + along, low(cz)),
                _ => (heart[0] + along, high(cz)),
            };
            let spot = traders::ground(w, x, z, self.center[1])?;
            let r = radius.min(8) as i32;
            let taken = [-r, 0, r].into_iter().any(|dx| [-r, 0, r].into_iter().any(|dz| w.foreign_claim(offset(spot, dx, 0, dz), heart)));
            (!taken).then_some(spot)
        })
    }

    /// Carves a bowl of natural ground around `at` and lines it with ore; claimed ground and built blocks are spared.
    pub(crate) fn meteor_strike(
        &mut self,
        w: &mut dyn World,
        at: Pos,
        radius: u32,
        seed: u64,
    ) -> bool {
        let r = radius.min(8) as i32;
        let claim = Claim::of(self);
        let mut ores = 0;
        for dx in -r..=r {
            for dz in -r..=r {
                let out = dx * dx + dz * dz;
                if out > r * r {
                    continue;
                }
                let Some(top) = ground(w, offset(at, dx, 0, dz)) else {
                    continue;
                };
                if claim.holds(top) || w.foreign_claim(top, claim.heart()) {
                    continue;
                }
                let depth = 1 + (r * r - out) * (r - 1) / (r * r);
                let mut floor = 1;
                while floor <= depth
                    && matches!(w.block(offset(top, 0, -floor, 0)), BlockView::Block { ref id, .. } if is_natural(id))
                {
                    w.event_set_block(offset(top, 0, -floor, 0), "minecraft:air");
                    floor += 1;
                }
                let under = offset(top, 0, -floor, 0);
                if floor > 1
                    && matches!(w.block(under), BlockView::Block { ref id, .. } if is_natural(id))
                {
                    let cell = (dx as u64) << 32 ^ (dz as u64 & 0xFFFF_FFFF);
                    ores += usize::from(w.event_set_block(under, ore(seed ^ cell)));
                }
            }
        }
        ores > 0
    }

    /// Sends `count` loot crates down from the sky around `at`.
    pub(crate) fn drop_crates(
        &mut self,
        w: &mut dyn World,
        at: Pos,
        loot_table: &str,
        count: u32,
        now: u64,
    ) -> bool {
        let before = self.trade.events.falling.len();
        for k in 0..count as i32 {
            if self.trade.events.falling.len() >= CRATES_MAX {
                break;
            }
            let Some(spot) = ground(w, offset(at, (k % 3) * 2, 0, (k / 3) * 2)) else {
                continue;
            };
            let clear = (1..=CRATE_HEIGHT).take_while(|&h| matches!(w.block(offset(spot, 0, h, 0)), BlockView::Air)).last();
            if let Some(height) = clear {
                w.event_falling_crate(offset(spot, 0, height, 0));
            }
            self.trade.events.falling.push(FallingCrate { spot, table: loot_table.to_owned(), due: now + CRATE_FALL, tries: 0, rest: false });
        }
        let any = self.trade.events.falling.len() > before;
        if any {
            w.persist_soon();
        }
        any
    }

    /// Crates that have had time to fall become filled barrels, smashing leaves or glass under them.
    pub(crate) fn crate_step(&mut self, w: &mut dyn World, now: u64) {
        let mut changed = false;
        for mut c in std::mem::take(&mut self.trade.events.falling) {
            if now < c.due {
                self.trade.events.falling.push(c);
            } else if matches!(w.block(c.spot), BlockView::Unloaded) {
                // Nobody is there to see it: it waits, however long.
                c.due = now + CRATE_RETRY;
                self.trade.events.falling.push(c);
            } else if c.rest {
                // Held items are never given up.
                if w.event_crate_rest(c.spot) {
                    changed = true;
                } else {
                    c.due = now + CRATE_RETRY;
                    self.trade.events.falling.push(c);
                }
            } else if let Some(at) = land(w, &c) {
                changed = true;
                if !w.event_crate_rest(at) {
                    self.trade.events.falling.push(FallingCrate { spot: at, due: now + CRATE_RETRY, rest: true, ..c });
                }
            } else {
                changed = true;
                c.tries = c.tries.saturating_add(1);
                c.due = now + CRATE_RETRY;
                if c.tries < CRATE_TRIES {
                    self.trade.events.falling.push(c);
                }
            }
        }
        // The filled barrel and the crate taken off the list go into one save, or a reload would fill it again.
        if changed {
            w.persist_soon();
        }
    }

    pub(crate) fn mad_animal_step(&mut self, w: &mut dyn World, now: u64) {
        let night = w.is_night();
        self.trade.events.mad.retain_mut(|m| match w.mad_animal(m.uuid) {
            MadState::Unloaded => now < m.since + MAD_FORGET,
            MadState::Gone => false,
            state => {
                m.saw_day |= !night;
                let asleep = state == MadState::Asleep || (night && m.saw_day);
                if asleep {
                    w.calm_animal(m.uuid);
                }
                !asleep
            }
        });
    }

    /// Kills one crop near `at` and leaves its neighbours infected; false when no crop is there.
    pub(crate) fn start_blight(&mut self, w: &mut dyn World, at: Pos, radius: u32, seed: u64, now: u64) -> bool {
        let heart = Claim::of(self).heart();
        let mut crops = Vec::new();
        for dx in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
            for dz in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
                for dy in -6..=6 {
                    let p = offset(at, dx, dy, dz);
                    if is_crop(w, p) && !w.foreign_claim(p, heart) {
                        crops.push(p);
                    }
                }
            }
        }
        if crops.is_empty() {
            return false;
        }
        let first = crops[(roll(seed) % crops.len() as u64) as usize];
        let mut blight = Blight { sick: Vec::new(), taken: 1, radius, next: now + BLIGHT_STEP };
        infect(w, first, heart, &mut blight);
        if !w.event_set_block(first, "minecraft:air") {
            return false;
        }
        self.trade.events.blight = (!blight.sick.is_empty()).then_some(blight);
        true
    }

    /// Kills a random planted crop near `at` and the crops within `radius` of it, up to [`BLIGHT_MAX`].
    pub(crate) fn wither_crops(&mut self, w: &mut dyn World, at: Pos, radius: u32, seed: u64) -> bool {
        let heart = Claim::of(self).heart();
        let mut crops = Vec::new();
        for dx in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
            for dz in -BLIGHT_SEARCH..=BLIGHT_SEARCH {
                for dy in -6..=6 {
                    let p = offset(at, dx, dy, dz);
                    if is_crop(w, p) && !w.foreign_claim(p, heart) {
                        crops.push(p);
                    }
                }
            }
        }
        if crops.is_empty() {
            return false;
        }
        let first = crops[(roll(seed) % crops.len() as u64) as usize];
        let mut patch = Blight { sick: Vec::new(), taken: 1, radius, next: 0 };
        infect(w, first, heart, &mut patch);
        patch.sick.push(first);
        patch.sick.into_iter().filter(|&p| w.event_set_block(p, "minecraft:air")).count() > 0
    }

    /// A harvested sick crop is gone: whatever is planted there next is healthy.
    pub(crate) fn blight_harvested(&mut self, at: Pos) {
        if let Some(blight) = &mut self.trade.events.blight {
            blight.sick.retain(|p| *p != at);
        }
    }

    /// The infected crops die and pass the blight on; one harvested in time passes nothing on.
    pub(crate) fn blight_step(&mut self, w: &mut dyn World, now: u64) {
        for &p in self.trade.events.blight.iter().flat_map(|b| &b.sick) {
            w.blight_mark(p);
        }
        if self.trade.events.blight.as_ref().is_none_or(|b| now < b.next) {
            return;
        }
        let heart = Claim::of(self).heart();
        let Some(mut blight) = self.trade.events.blight.take() else { return };
        blight.next = now + BLIGHT_STEP;
        for p in std::mem::take(&mut blight.sick) {
            if w.block(p) == BlockView::Unloaded {
                blight.sick.push(p);
            } else if is_crop(w, p) && w.event_set_block(p, "minecraft:air") {
                infect(w, p, heart, &mut blight);
            }
        }
        self.trade.events.blight = (!blight.sick.is_empty()).then_some(blight);
    }

    /// A free colonist hosts a gathering at the Tavern, else the Town Hall.
    pub(crate) fn host_feast(&mut self, w: &mut dyn World, now: u64, until: u64, event: &str, seed: u64) -> bool {
        let Some(at) = self.tavern_spot().or(self.hall) else { return false };
        let free: Vec<usize> = (0..self.colonists.len())
            .filter(|&i| {
                let c = &self.colonists[i];
                c.prisoner.is_none() && c.leaving.is_none() && !c.sick && !c.asleep && !c.is_child(now)
                    && !self.off_board(i) && c.mind.active.is_none() && c.order.is_none()
                    && !self.rt.downed.contains(&c.id)
                    && matches!(c.task.as_ref().map(|t| &t.kind), None | Some(super::camp::TaskKind::Loiter | super::camp::TaskKind::Recreate { .. }))
            })
            .collect();
        if free.is_empty() {
            return false;
        }
        let host = free[(roll(seed) % free.len() as u64) as usize];
        self.trade.events.festivals.push(FestivalEffect { id: event.to_owned(), until, kind: FestivalKind::Feast { at } });
        if let Some(task) = self.plan_feast(host, w, now) {
            self.abort(host);
            self.colonists[host].task = Some(task);
        }
        self.gathering_step(w, now);
        true
    }

    /// Gives colonist `i` the mood of a gathering, once while it lasts in memory.
    pub(crate) fn remember_gathering(&mut self, i: usize, key: &str, raw: i32, span: u64, now: u64) {
        let thoughts = &mut self.colonists[i].thoughts;
        if !thoughts.list.iter().any(|t| t.key == key && t.active(now)) {
            thoughts.add_raw(key, raw, span, 1, DEFAULT_MULT, now, None);
        }
    }

    /// Everyone at a running feast, or outdoors under the night lights, gets its mood.
    pub(crate) fn gathering_step(&mut self, w: &dyn World, now: u64) {
        let running: Vec<FestivalKind> = self.trade.events.festivals.iter().filter(|f| f.until > now).map(|f| f.kind).collect();
        for kind in running {
            for i in 0..self.colonists.len() {
                let c = &self.colonists[i];
                if c.prisoner.is_some() || c.asleep || self.rt.downed.contains(&c.id) {
                    continue;
                }
                let Some(p) = w.colonist_pos(c.id) else { continue };
                match kind {
                    FestivalKind::Lights => {}
                    FestivalKind::Sky => {
                        if w.open_sky(block_of(p)) {
                            self.remember_gathering(i, SKY_THOUGHT, 7, DAY, now);
                        }
                    }
                    FestivalKind::Feast { at } => {
                        if super::dist2(p, at) <= FEAST_REACH2 {
                            self.remember_gathering(i, FEAST_THOUGHT, 4, 10 * DAY, now);
                        }
                    }
                }
            }
        }
    }

    /// The masterwork letter and pride of colonist `i`, when what they made is Excellent or better.
    pub(crate) fn masterwork_made(&mut self, i: usize, quality: Quality, now: u64) {
        if !self.event_settings().enabled || quality < Quality::Excellent {
            return;
        }
        let Some(def) = self.event_registry().get("masterwork").cloned() else {
            return;
        };
        let name = self.colonists[i].name.clone();
        let letter: Line = match quality {
            Quality::Legendary => line!(
                "message.foundry_settlements.made_legendary",
                "%s crafted a legendary piece!",
                name
            ),
            Quality::Masterwork => line!(
                "message.foundry_settlements.made_masterwork",
                "%s crafted a masterwork piece!",
                name
            ),
            _ => line!(
                "message.foundry_settlements.made_excellent",
                "%s crafted an excellent piece!",
                name
            ),
        };
        self.colonists[i].thoughts.add_raw(
            "crafted_masterwork",
            4,
            3 * DAY,
            1,
            DEFAULT_MULT,
            now,
            None,
        );
        event_log::record(
            &mut self.trade.events.log,
            event_log::Entry::of(&def, now, Outcome::Done),
        );
        self.rt.jail.notes.push(letter);
    }
}
