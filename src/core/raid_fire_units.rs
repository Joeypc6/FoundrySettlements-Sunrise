use super::body::Rng;
use super::camp::Camp;
use super::claims::Claim;
use super::fire::{self, Cause};
use super::mobs::constructs::is_construct;
use super::raid_fate;
use super::raids::{self, Phase, Role};
use super::{Pos, Vec3, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const PHARAOH: &str = "foundry_settlements:pharao";
pub const TORCH_ITEM: &str = "minecraft:torch";
pub const TORCH_COOLDOWN: u64 = 600;
pub const FIRE_ARCHER_ONE_IN: u32 = 5;
pub const FIRE_ARCHER_RAID_SIZE: u32 = 8;
pub const ARROW_FIRE_TICKS: i32 = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TorchCarrier {
    pub uuid: u128,
    pub cooldown_until: u64,
    #[serde(skip)]
    pub working: Option<(Pos, u64)>,
    #[serde(skip)]
    pub shown: bool,
}

impl Default for TorchCarrier {
    fn default() -> TorchCarrier {
        TorchCarrier { uuid: 0, cooldown_until: 0, working: None, shown: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RaidFire {
    pub raid: Option<u64>,
    pub torches: Vec<TorchCarrier>,
    pub fire_archers: Vec<u128>,
    pub rng: u64,
}

impl RaidFire {
    pub fn is_empty(&self) -> bool {
        self.raid.is_none() && self.torches.is_empty() && self.fire_archers.is_empty()
    }

    pub fn is_torch_carrier(&self, uuid: u128) -> bool {
        self.torches.iter().any(|t| t.uuid == uuid)
    }

    pub fn is_fire_archer(&self, uuid: u128) -> bool {
        self.fire_archers.contains(&uuid)
    }

    fn clear(&mut self) {
        self.raid = None;
        self.torches.clear();
        self.fire_archers.clear();
    }
}

pub fn is_pharaoh(kind: &str) -> bool {
    kind == PHARAOH
}

pub fn is_fire_shooter(kind: &str, uuid: Option<u128>, fire_archers: &BTreeSet<u128>) -> bool {
    is_pharaoh(kind) || uuid.is_some_and(|u| fire_archers.contains(&u))
}

pub fn select_one_in(uuids: &[u128], raid_size: u32, min_size: u32, one_in: u32, rng: &mut Rng) -> Vec<u128> {
    if raid_size < min_size || one_in == 0 || uuids.is_empty() {
        return Vec::new();
    }
    let n = uuids.len() as u32;
    let base = n / one_in;
    let rem = n % one_in;
    let extra = u32::from(rem > 0 && (rng.next_u64() % u64::from(one_in)) < u64::from(rem));
    let count = (base + extra) as usize;
    if count == 0 {
        return Vec::new();
    }
    let mut pool: Vec<u128> = uuids.to_vec();
    for i in 0..count {
        let j = i + (rng.next_u64() as usize) % (pool.len() - i);
        pool.swap(i, j);
    }
    pool.truncate(count);
    pool
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

pub(super) fn in_torch_reach(feet: Pos, wall: Pos) -> bool {
    (wall[0] - feet[0]).abs() <= 2 && (wall[2] - feet[2]).abs() <= 2 && (wall[1] - feet[1]).abs() <= 2
}

pub(super) fn adjacent_wall(camp: &Camp, w: &dyn World, claim: &Claim, feet: Pos, now: u64) -> Option<Pos> {
    const CARDINALS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const DIAGONALS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    let mut best: Option<(Pos, f32)> = None;
    for ring in [CARDINALS, DIAGONALS] {
        for dy in [0, 1] {
            for (dx, dz) in ring {
                let p = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
                if !claim.holds(p) || camp.fires.at(p).is_some() || camp.fires.foamed(p, now) {
                    continue;
                }
                let flam = camp.flam_at(w, p);
                if flam > 0.0 && best.is_none_or(|(bp, bf)| flam > bf || (flam == bf && p < bp)) {
                    best = Some((p, flam));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(p, _)| p)
}

fn seed_of(camp: &Camp, started: u64) -> u64 {
    started ^ (camp.center[0] as u64).rotate_left(19) ^ (camp.center[2] as u64).rotate_left(37) ^ 0x544F_5243
}

fn sync(camp: &mut Camp) {
    let Some(raid) = camp.raids.active.as_ref() else {
        if !camp.raid_ai.fire.is_empty() {
            camp.raid_ai.fire.clear();
        }
        return;
    };
    if raid.landing.is_some() {
        return;
    }
    let started = raid.started;
    let initial = raid.initial;
    let members: Vec<(u128, Role)> = raid
        .points
        .iter()
        .flat_map(|p| &p.members)
        .filter(|m| !is_construct(&m.kind))
        .filter_map(|m| raids::member(&m.kind).map(|(_, role)| (m.uuid, role)))
        .collect();
    if camp.raid_ai.fire.raid != Some(started) {
        let mut rng = Rng::new(seed_of(camp, started));
        let all_raiders: Vec<u128> = members.iter().map(|(u, _)| *u).collect();
        let archers: Vec<u128> = members.iter().filter(|(_, r)| *r == Role::Archer).map(|(u, _)| *u).collect();
        let torches = select_one_in(&all_raiders, initial, fire::raider::TORCH_RAID_SIZE, fire::raider::TORCH_ONE_IN, &mut rng)
            .into_iter()
            .map(|uuid| TorchCarrier { uuid, ..TorchCarrier::default() })
            .collect();
        let fire_archers = select_one_in(&archers, initial, FIRE_ARCHER_RAID_SIZE, FIRE_ARCHER_ONE_IN, &mut rng);
        camp.raid_ai.fire = RaidFire { raid: Some(started), torches, fire_archers, rng: rng.0 };
        return;
    }
    let live: BTreeSet<u128> = members.iter().map(|(u, _)| *u).collect();
    camp.raid_ai.fire.torches.retain(|t| live.contains(&t.uuid));
    camp.raid_ai.fire.fire_archers.retain(|u| live.contains(u));
}

pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    sync(camp);
    let Some(phase) = camp.raids.active.as_ref().map(|r| r.phase) else { return };
    if camp.raid_ai.fire.torches.is_empty() {
        return;
    }
    let now = w.time();
    let arson = camp.rt.blaze.settings.arson;
    let claim = Claim::of(camp);
    let mut torches = std::mem::take(&mut camp.raid_ai.fire.torches);
    let mut rng = Rng::new(if camp.raid_ai.fire.rng != 0 { camp.raid_ai.fire.rng } else { seed_of(camp, now) });
    for carrier in &mut torches {
        let active = arson && !raid_fate::out_of_action(camp, carrier.uuid) && w.raider_both_hands(carrier.uuid);
        if carrier.shown != active {
            w.raider_offhand(carrier.uuid, active.then_some(TORCH_ITEM));
            carrier.shown = active;
        }
        if !active || phase != Phase::Raiding {
            carrier.working = None;
            continue;
        }
        let Some(pos) = w.raider_pos(carrier.uuid) else {
            carrier.working = None;
            continue;
        };
        let feet = block_of(pos);
        if let Some((wall, since)) = carrier.working {
            let valid = in_torch_reach(feet, wall) && claim.holds(wall) && camp.fires.at(wall).is_none() && !camp.fires.foamed(wall, now) && camp.flam_at(w, wall) > 0.0;
            if !valid {
                carrier.working = None;
            } else if now >= since.saturating_add(u64::from(fire::raider::TORCH_TICKS)) {
                carrier.working = None;
                carrier.cooldown_until = now.saturating_add(TORCH_COOLDOWN);
                if rng.chance(fire::raider::TORCH_CHANCE) {
                    camp.ignite_at(w, wall, fire::raider::TORCH_SIZE, Cause::Raider);
                }
            }
            continue;
        }
        if now >= carrier.cooldown_until {
            if let Some(wall) = adjacent_wall(camp, w, &claim, feet, now) {
                carrier.working = Some((wall, now));
            }
        }
    }
    camp.raid_ai.fire.torches = torches;
    camp.raid_ai.fire.rng = rng.0;
}

pub fn on_arrow_hit(camp: &mut Camp, w: &mut dyn World, pos: Pos) -> bool {
    if !camp.rt.blaze.settings.arson || !Claim::of(camp).holds(pos) {
        return false;
    }
    let flam = camp.flam_at(w, pos);
    if flam <= 0.0 {
        return false;
    }
    let chance = fire::projectile_chance(flam);
    let seed = if camp.raid_ai.fire.rng != 0 { camp.raid_ai.fire.rng } else { seed_of(camp, w.time()) };
    let mut rng = Rng::new(seed);
    let hit = rng.chance(chance);
    camp.raid_ai.fire.rng = rng.0;
    hit && camp.ignite_at(w, pos, fire::PROJECTILE_SIZE, Cause::Raider)
}
