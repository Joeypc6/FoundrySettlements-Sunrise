//! RAIDS R4: raider fate (damage rules, death and corpses, the downed roll, bleed-out, capture, low-morale
//! flight and looting). Damage rules are MineColonies' (`AbstractEntityRaiderMob.java`, GPL-3.0; see
//! NOTICE); downed and flight rules are B-downed's.

use super::body::Rng;
use super::camp::Camp;
use super::corpses::Origin;
use super::downed_fate::{self, BLEED_OUT, DAY, Fate, HIT_WINDOW, HitCtx, RollCtx};
use super::line::Line;
use super::mobs::constructs::is_construct;
use super::prison::{self, Kind};
use super::raid_ai::{self, LOOT_RADIUS, LOOT_STACKS};
use super::raid_run;
use super::raids::{self, Culture, Phase};
use super::{Pos, Vec3, World, short};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Raider bodies kept per camp (server tick cost).
pub const CORPSE_CAP: usize = 40;
/// A player's hit counts at most this much of itself against the raider's health...
const PLAYER_PART: f32 = 7.0;
/// ...as this share of the maximum health per point.
const PLAYER_SHARE: f32 = 0.03;
/// A harder hit than this may come back.
const THORNS_OVER: f32 = 30.0;
/// Ticks between two hits from the surroundings.
pub const ENV_EVERY: u64 = 30;
/// A chief barbarian's war cry: how often, how long, how far, from which difficulty.
pub const CRY_EVERY: u64 = 120;
pub const CRY_TICKS: i32 = 60;
const CRY_RANGE: f64 = 7.0;
const CRY_FROM: f64 = 2.0;
const CHIEF_BARBARIAN: &str = "chiefbarbarian";
/// How often downed raiders are looked at, and how often morale and flight are.
const LOOK: u64 = 10;
const STEP: u64 = 20;
const FLEE_SPEED: f64 = 1.2;
/// A fleeing raider reaches this close to lift a downed ally.
const LIFT: f64 = 2.0;
/// A downed raider that never loads again is forgotten after this long.
const FORGET: u64 = BLEED_OUT + DAY;
pub const HIT_BLOOD_P: f32 = 0.35;
pub const DEATH_BLOOD: u8 = 3;

/// `final = max(d, (d - min(d,7)) + min(d,7) x 0.03 x maxHealth)`: a player's hit on a raider.
pub fn player_hit(damage: f32, max_health: f32) -> f32 {
    let part = damage.min(PLAYER_PART);
    damage.max(damage - part + part * PLAYER_SHARE * max_health)
}

/// What a hard hit returns to the player who dealt it; `roll` picks one in five.
pub fn thorns(damage: f32, roll: u64) -> Option<f32> {
    (damage > THORNS_OVER && roll % 5 == 0).then_some(damage / 2.0)
}

/// The share of maximum health the surroundings never take a raider below.
pub fn env_floor(diff_mod: f64) -> f32 {
    (diff_mod / 10.0 + 0.2).min(0.6) as f32
}

/// The damage the surroundings may deal now.
pub fn env_hit(damage: f32, health: f32, max_health: f32, floor: f32) -> f32 {
    damage.min((health - floor * max_health).max(0.0))
}

/// A downed raider (saved: it lies on with its AI off after the raid is over, until captured or dead).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Down {
    pub uuid: u128,
    /// Entity type id.
    pub kind: String,
    #[serde(default)]
    pub faction: Option<u8>,
    pub since: u64,
    /// KIDNAP K10: captive record id when this downed raider is a turned colonist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned_record: Option<u32>,
    /// GEAR: stunned until then, whatever its health.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stunned: Option<u64>,
}

/// Supplies a fleeing raider carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loot {
    pub carrier: u128,
    pub items: Vec<(String, u32)>,
}

/// What the camp remembers about its raiders' fates (kept in [`raid_ai::RaidAi`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fates {
    /// The start tick of the raid the groups belong to.
    pub raid: Option<u64>,
    pub downed: Vec<Down>,
    /// Raiders that have had their one death roll.
    pub rolled: BTreeSet<u128>,
    /// `(carrier, downed ally)`.
    pub carrying: Vec<(u128, u128)>,
    pub loot: Vec<Loot>,
    /// What dead looters leave on the ground, at the next tick.
    pub spill: Vec<(Pos, String, u32)>,
    /// The latest hits on each raider, for its death roll.
    #[serde(skip)]
    pub hits: BTreeMap<u128, Vec<HitCtx>>,
    /// The colonist that last swung at each target handle, for title counters.
    #[serde(skip)]
    pub attackers: BTreeMap<u64, super::ColonistId>,
    /// Each colonist's last credited hunt kill: one death counts once, and its hunt stage ends.
    #[serde(skip)]
    pub hunt_kills: BTreeMap<super::ColonistId, u64>,
}

impl Fates {
    pub fn is_down(&self, uuid: u128) -> bool {
        self.downed.iter().any(|d| d.uuid == uuid)
    }

    pub(crate) fn forget(&mut self, uuid: u128) {
        self.downed.retain(|d| d.uuid != uuid);
        self.carrying.retain(|(a, b)| *a != uuid && *b != uuid);
        self.hits.remove(&uuid);
        self.rolled.remove(&uuid);
    }
}

/// The group handle of a raider.
pub fn handle(uuid: u128) -> u64 {
    (uuid as u64) ^ ((uuid >> 64) as u64)
}

/// Whether the raider's group is running for it.
pub fn fleeing(camp: &Camp, uuid: u128) -> bool {
    let h = handle(uuid);
    camp.raid_ai.groups.iter().any(|g| g.fleeing && g.members.contains(&h))
}

/// Downed, running or busy kidnapping: not to be marched on the colony.
pub fn out_of_action(camp: &Camp, uuid: u128) -> bool {
    camp.raid_ai.fates.is_down(uuid) || fleeing(camp, uuid) || super::kidnap::busy(camp, uuid) || camp.raid_ai.frenzied.iter().any(|f| f.uuid == uuid)
}

/// What a dead raider's body is called; None for a beast or a machine, which leaves none.
pub fn body_name(kind: &str) -> Option<&'static str> {
    if let Some((culture, _)) = raids::raider(kind) {
        return match culture {
            Culture::Barbarian => Some("Barbarian"),
            Culture::Pirate => Some("Pirate"),
            Culture::Egyptian => Some("Mummy"),
            Culture::Norsemen => Some("Norse raider"),
            Culture::Amazon => Some("Amazon"),
            Culture::Illager => Some("Illager"),
            Culture::Construct => None,
        };
    }
    match short(kind) {
        "witch" => Some("Witch"),
        "evoker" => Some("Evoker"),
        _ => None,
    }
}

/// Whether the raid itself lays the body of this dead mob ([`died`]), so the mob must not stay behind as a second one.
pub fn lays_body(kind: &str, in_raid: bool) -> bool {
    in_raid && (body_name(kind).is_some() || kind == super::turned::ENTITY)
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn flat(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Caps the camp's raider bodies, oldest first.
fn cap_bodies(camp: &mut Camp) {
    while camp.corpses.iter().filter(|c| c.origin == Origin::Raider).count() > CORPSE_CAP {
        let Some(k) = camp.corpses.iter().position(|c| c.origin == Origin::Raider && !camp.rt.carried_corpse.contains_key(&c.id)) else { return };
        let gone = camp.corpses.remove(k);
        camp.rt.removals.push(gone);
    }
}

fn drop_loot(camp: &mut Camp, uuid: u128, at: Pos) {
    let fates = &mut camp.raid_ai.fates;
    if let Some(i) = fates.loot.iter().position(|l| l.carrier == uuid) {
        let loot = fates.loot.remove(i);
        fates.spill.extend(loot.items.into_iter().map(|(item, n)| (at, item, n)));
    }
}

impl Camp {
    /// Drops `n` of `item` at `at`; what the world refuses waits in the saved spill queue and is tried again.
    pub(crate) fn drop_or_queue(&mut self, w: &mut dyn World, at: Pos, item: &str, n: u32) {
        let left = n.saturating_sub(w.stock_spill(at, item, n));
        if left > 0 {
            self.raid_ai.fates.spill.push((at, item.to_owned(), left));
        }
    }
}

/// Spills every remaining looted stack onto the ground (called before discarding raiders at raid end).
pub fn spill_all_loot(camp: &mut Camp, w: &mut dyn World) {
    for loot in std::mem::take(&mut camp.raid_ai.fates.loot) {
        let at = w.raider_pos(loot.carrier).map(block_of).unwrap_or(camp.center);
        for (item, n) in loot.items {
            camp.drop_or_queue(w, at, &item, n);
        }
    }
}

/// A raider died; false when it is none of this camp's (so a second notice changes nothing).
pub fn died(camp: &mut Camp, uuid: u128, kind: &str, at: Option<Vec3>, now: u64) -> bool {
    let down = camp.raid_ai.fates.downed.iter().find(|d| d.uuid == uuid).map(|d| (d.faction, d.turned_record));
    let roster_turned = camp
        .raids
        .active
        .as_ref()
        .and_then(|r| r.points.iter().flat_map(|p| &p.members).find(|m| m.uuid == uuid))
        .and_then(|m| m.turned_record);
    let turned_record = roster_turned.or_else(|| down.and_then(|(_, t)| t));
    let faction = down.map(|(f, _)| f).unwrap_or_else(|| camp.raids.active.as_ref().and_then(|r| r.faction));
    let torch = camp.raid_ai.fire.is_torch_carrier(uuid);
    let besieger = camp.siege_defender_died(uuid) || camp.ambush_foe_died(uuid);
    if !raid_run::died(camp, uuid) && down.is_none() {
        return besieger;
    }
    let filth_at = at.map(super::filth_sources::feet_cell);
    let at = at.map(block_of);
    camp.raid_ai.fates.forget(uuid);
    camp.raid_ai.fire.torches.retain(|t| t.uuid != uuid);
    drop_loot(camp, uuid, at.unwrap_or(camp.center));
    camp.rocketeer_died(uuid, at.unwrap_or(camp.center));
    if let Some(pos) = filth_at {
        // Fuel goes first so blood spills beside it rather than being overwritten.
        if torch {
            camp.defer_filth(pos, super::filth::Kind::Fuel, 1);
        }
        if !is_construct(kind) {
            camp.defer_filth(pos, super::filth::Kind::Blood, DEATH_BLOOD);
        }
    }
    if let Some(rec_id) = turned_record {
        let info = camp.kidnapped.iter().find(|r| r.info.record_id == rec_id).map(|r| {
            let look = super::corpses::appearance_of_colonist(&r.colonist, "none", r.look);
            (r.info.name.clone(), r.info.faction, look)
        });
        if let (Some((name, rf, look)), Some(at)) = (info, at) {
            camp.raider_died(&name, Some(rf), at, now);
            let body = camp.next_corpse;
            camp.set_corpse_look(body, look);
            cap_bodies(camp);
        }
        super::turned::on_killed(camp, rec_id, now);
    } else if let (Some(name), Some(at)) = (body_name(kind), at) {
        camp.raider_died(name, faction, at, now);
        let body = camp.next_corpse;
        camp.set_corpse_look(body, super::corpses::appearance_of_raider(kind, uuid));
        cap_bodies(camp);
    }
    true
}

/// A raider was carried off to a cell: it neither bleeds nor leaves a body.
pub fn captured(camp: &mut Camp, uuid: u128) -> bool {
    let was = camp.raid_ai.fates.is_down(uuid);
    let center = camp.center;
    drop_loot(camp, uuid, center);
    camp.raid_ai.fates.forget(uuid);
    was
}

/// A hit on a raider of this camp; the last few weigh on its death roll.
pub fn hurt(camp: &mut Camp, uuid: u128, hit: HitCtx) -> bool {
    let betrayed = camp
        .kidnapped
        .iter()
        .any(|r| matches!(r.state, super::kidnap::CaptiveState::Betrayed { entity } if entity == uuid));
    if !raid_run::on_roster(camp, uuid) && !betrayed {
        return false;
    }
    let hits = camp.raid_ai.fates.hits.entry(uuid).or_default();
    hits.push(hit);
    if hits.len() > HIT_WINDOW {
        hits.remove(0);
    }
    true
}

fn roster(camp: &Camp) -> Vec<(u128, String)> {
    let mut out: Vec<(u128, String)> = camp
        .raids
        .active
        .as_ref()
        .map(|raid| raid.points.iter().flat_map(|p| p.members.iter().map(|m| (m.uuid, m.kind.clone()))).collect())
        .unwrap_or_default();
    for rec in &camp.kidnapped {
        if let super::kidnap::CaptiveState::Betrayed { entity } = rec.state {
            out.push((entity, super::turned::ENTITY.to_owned()));
        }
    }
    out
}

/// First sight of a raider at a third of its health, or put down by its body: it dies of it, or lies there.
fn go_down(camp: &mut Camp, w: &mut dyn World, now: u64) {
    let prisoners = camp.colonists.iter().filter(|c| c.prisoner.is_some()).count();
    let pop = downed_fate::effective_pop(camp.colonists.len() - prisoners, prisoners);
    for (uuid, kind) in roster(camp) {
        if camp.raid_ai.fates.is_down(uuid) || Kind::of_entity(&kind).is_none() {
            continue;
        }
        let Some((health, max)) = w.raider_health(uuid) else { continue };
        if !(prison::is_downed(health, max) || health > 0.0 && w.raider_body_down(uuid)) {
            continue;
        }
        let fate = if camp.raid_ai.fates.rolled.insert(uuid) {
            if let Some(i) = camp.raid_ai.fates.attackers.get(&handle(uuid)).and_then(|id| camp.index(*id)) {
                camp.colonists[i].title_progress.record("raiders_downed", 1, now / 24_000);
            }
            let hits = camp.raid_ai.fates.hits.get(&uuid).map_or(&[][..], Vec::as_slice);
            let ctx = RollCtx { pop, difficulty: w.difficulty_id(), hits };
            downed_fate::roll_death(&ctx, &mut Rng::new(handle(uuid) ^ now.rotate_left(32)))
        } else {
            Fate::Downed
        };
        match fate {
            Fate::Dies => w.raider_kill(uuid),
            Fate::Downed => lay_down(camp, w, uuid, kind, now, None),
        }
    }
}

/// GEAR: a stun rod's arc lays a raider down unhurt.
pub(super) fn stun(camp: &mut Camp, w: &mut dyn World, uuid: u128, now: u64) {
    let Some((_, kind)) = roster(camp).into_iter().find(|m| m.0 == uuid) else { return };
    if !camp.raid_ai.fates.is_down(uuid) {
        lay_down(camp, w, uuid, kind, now, Some(now + super::utility_gear::STUN_TICKS));
    }
}

/// GEAR: whoever only a stun keeps down leaves with the raid that ends.
pub(super) fn drop_stunned(camp: &mut Camp, w: &mut dyn World) {
    for down in camp.raid_ai.fates.downed.clone().into_iter().filter(|d| d.stunned.is_some()) {
        let hurt = w.raider_health(down.uuid).is_some_and(|(health, max)| prison::is_downed(health, max)) || w.raider_body_down(down.uuid);
        if !hurt {
            camp.raid_ai.fates.forget(down.uuid);
            w.raider_remove(down.uuid);
        }
    }
}

fn lay_down(camp: &mut Camp, w: &mut dyn World, uuid: u128, kind: String, now: u64, stunned: Option<u64>) {
    let betrayed = camp.kidnapped.iter().find_map(|r| match r.state {
        super::kidnap::CaptiveState::Betrayed { entity } if entity == uuid => Some((r.info.faction, r.info.record_id)),
        _ => None,
    });
    let faction = betrayed
        .map(|(f, _)| f)
        .or_else(|| camp.raids.active.as_ref().and_then(|r| r.faction));
    let turned_record = betrayed.map(|(_, id)| id).or_else(|| {
        camp.raids
            .active
            .as_ref()
            .and_then(|r| r.points.iter().flat_map(|p| &p.members).find(|m| m.uuid == uuid))
            .and_then(|m| m.turned_record)
    });
    camp.raid_ai.fates.downed.push(Down { uuid, kind, faction, since: now, turned_record, stunned });
    let dropped: Vec<u128> = camp.raid_ai.fates.carrying.iter().filter(|c| c.0 == uuid).map(|c| c.1).collect();
    if !dropped.is_empty() {
        camp.raid_ai.fates.carrying.retain(|c| c.0 != uuid);
        for ally in dropped {
            w.raider_dismount(ally);
        }
    }
    let at = w.raider_pos(uuid).map(block_of).unwrap_or(camp.center);
    drop_loot(camp, uuid, at);
    w.raider_down(uuid, true);
}

/// The downed: up again if healed, held down, dead when their time runs out.
fn lie_there(camp: &mut Camp, w: &mut dyn World, now: u64) {
    for down in camp.raid_ai.fates.downed.clone() {
        let carried = camp.raid_ai.fates.carrying.iter().any(|c| c.1 == down.uuid);
        let stunned = down.stunned.is_some_and(|t| now < t);
        match w.raider_health(down.uuid) {
            Some((health, max)) if !stunned && health > 0.0 && !prison::is_downed(health, max) && !w.raider_body_down(down.uuid) => {
                camp.raid_ai.fates.downed.retain(|d| d.uuid != down.uuid);
                if carried {
                    camp.raid_ai.fates.carrying.retain(|c| c.1 != down.uuid);
                    w.raider_dismount(down.uuid);
                }
                w.raider_down(down.uuid, false);
            }
            Some(_) if !carried && now >= down.since + BLEED_OUT => w.raider_kill(down.uuid),
            // A reload forgets the pose, so it is laid down again.
            Some(_) if now % STEP == 0 => w.raider_down(down.uuid, true),
            None if now >= down.since + FORGET => camp.raid_ai.fates.forget(down.uuid),
            _ => {}
        }
    }
}

/// One morale group for each spawn point of the running raid, kept to its living members.
fn morale(camp: &mut Camp, now: u64) {
    let Some(raid) = camp.raids.active.as_ref().filter(|r| r.landing.is_none()) else { return };
    let (started, faction, preparing) = (raid.started, raid.faction.unwrap_or(0), raid.phase == Phase::Preparing);
    let machines = raid.culture == Culture::Construct;
    let points: Vec<Vec<u64>> = raid.points.iter().map(|p| p.members.iter().map(|m| handle(m.uuid)).collect()).collect();
    let seed = started ^ (camp.center[0] as u64).rotate_left(21) ^ (camp.center[2] as u64).rotate_left(42);
    if camp.raid_ai.fates.raid != Some(started) {
        camp.raid_ai.groups.clear();
        // Machines know no fear: without a group they neither run nor carry anybody off.
        for (i, members) in points.iter().enumerate().filter(|_| !machines) {
            camp.raid_ai.register(i as u32, faction, members.clone(), now, seed);
        }
        camp.raid_ai.fates.raid = Some(started);
    }
    for group in &mut camp.raid_ai.groups {
        let Some(members) = points.get(group.id as usize) else { continue };
        group.members.clone_from(members);
        // The clock of the attack starts when they leave their camp fires.
        if preparing {
            group.started = now;
        }
    }
    let down: BTreeSet<u64> = camp.raid_ai.fates.downed.iter().map(|d| handle(d.uuid)).collect();
    camp.raid_ai.update(now, |h| down.contains(&h));
}

fn got_away() -> Line {
    line!("message.foundry_settlements.raid_got_away", "Fleeing raiders made off with supplies from your stockpile.")
}

/// A raider that reached the edge is gone, with what and whom it carries.
fn leave(camp: &mut Camp, w: &mut dyn World, uuid: u128) {
    let ally = camp.raid_ai.fates.carrying.iter().find(|c| c.0 == uuid).map(|c| c.1);
    for gone in ally.into_iter().chain([uuid]) {
        let turned_rec = camp
            .raids
            .active
            .as_ref()
            .and_then(|r| r.points.iter().flat_map(|p| &p.members).find(|m| m.uuid == gone))
            .and_then(|m| m.turned_record)
            .or_else(|| camp.raid_ai.fates.downed.iter().find(|d| d.uuid == gone).and_then(|d| d.turned_record));
        w.raider_remove(gone);
        raid_run::drop_member(camp, gone);
        camp.raid_ai.fates.forget(gone);
        if let Some(rec_id) = turned_rec {
            super::turned::on_raid_ended(camp, rec_id);
        }
    }
    let before = camp.raid_ai.fates.loot.len();
    camp.raid_ai.fates.loot.retain(|l| l.carrier != uuid);
    if camp.raid_ai.fates.loot.len() < before {
        camp.rt.jail.notes.push(got_away());
    }
}

/// Once each: up to two stacks from a stockpile in reach.
fn plunder(camp: &mut Camp, w: &mut dyn World, uuid: u128, pos: Vec3) {
    if camp.raid_ai.fates.loot.iter().any(|l| l.carrier == uuid) {
        return;
    }
    let near = camp.rt.stockpiles.iter().copied().map(|p| (p, dist(pos, centre(p)))).filter(|(_, d)| *d <= LOOT_RADIUS).min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((at, d)) = near else { return };
    let items = w.raider_loot(at, raid_ai::loot_stacks(d, LOOT_STACKS));
    if !items.is_empty() {
        camp.raid_ai.fates.loot.push(Loot { carrier: uuid, items });
    }
}

/// A fleeing raider's step: leave, plunder in passing, fetch a downed ally, or head for the way out.
fn run_for_it(camp: &mut Camp, w: &mut dyn World, uuid: u128, exit: Pos) {
    let Some(pos) = w.raider_pos(uuid) else { return };
    if raid_ai::leaves_map(flat(pos, centre(exit)), flat(pos, centre(camp.center))) {
        return leave(camp, w, uuid);
    }
    plunder(camp, w, uuid, pos);
    if !camp.raid_ai.fates.carrying.iter().any(|c| c.0 == uuid) {
        let lying: Vec<(u64, Vec3)> = camp
            .raid_ai
            .fates
            .downed
            .iter()
            .filter(|d| !camp.raid_ai.fates.carrying.iter().any(|c| c.1 == d.uuid))
            .filter_map(|d| Some((handle(d.uuid), w.raider_pos(d.uuid)?)))
            .collect();
        if let Some(h) = raid_ai::downed_ally_to_carry(pos, &lying) {
            let found = camp.raid_ai.fates.downed.iter().find(|d| handle(d.uuid) == h).map(|d| d.uuid);
            if let Some((ally, at)) = found.and_then(|a| Some((a, w.raider_pos(a)?))) {
                if dist(pos, at) > LIFT {
                    return w.raider_walk(uuid, block_of(at), FLEE_SPEED);
                }
                if w.raider_carry(uuid, ally) {
                    camp.raid_ai.fates.carrying.push((uuid, ally));
                }
            }
        }
    }
    w.raider_walk(uuid, exit, FLEE_SPEED);
}

fn flee(camp: &mut Camp, w: &mut dyn World) {
    let Some(raid) = camp.raids.active.as_ref() else { return };
    let running: Vec<(u128, Pos)> = raid
        .points
        .iter()
        .enumerate()
        .filter(|(i, _)| camp.raid_ai.groups.iter().any(|g| g.id as usize == *i && g.fleeing))
        .flat_map(|(_, p)| p.members.iter().map(move |m| (m.uuid, p.spawn)))
        .collect();
    for (uuid, exit) in running {
        // Gone already as somebody's burden, lying itself, or carrying off a captive colonist.
        if raid_run::on_roster(camp, uuid) && !camp.raid_ai.fates.is_down(uuid) && !super::kidnap::is_carrying(camp, uuid) {
            run_for_it(camp, w, uuid, exit);
        }
    }
    // Everyone who could run has: the ones left lying no longer hold the raid open.
    let all_ran = !camp.raid_ai.groups.is_empty() && camp.raid_ai.groups.iter().all(|g| g.fleeing);
    let left = roster(camp);
    if all_ran && left.iter().all(|(u, _)| camp.raid_ai.fates.is_down(*u)) {
        for (uuid, _) in left {
            raid_run::drop_member(camp, uuid);
        }
    }
}

/// A chief barbarian's war cry (MineColonies' chief sword): raiders about it run.
fn war_cry(camp: &Camp, w: &mut dyn World) {
    let Some(raid) = camp.raids.active.as_ref().filter(|r| r.diff_mod > CRY_FROM) else { return };
    let near: Vec<(u128, String, Vec3)> = raid.points.iter().flat_map(|p| &p.members).filter_map(|m| Some((m.uuid, m.kind.clone(), w.raider_pos(m.uuid)?))).collect();
    let chiefs: Vec<Vec3> = near.iter().filter(|(u, k, _)| short(k) == CHIEF_BARBARIAN && !camp.raid_ai.fates.is_down(*u)).map(|c| c.2).collect();
    for (uuid, _, pos) in &near {
        if chiefs.iter().any(|c| dist(*c, *pos) <= CRY_RANGE) {
            w.raider_speed(*uuid, CRY_TICKS);
        }
    }
}

/// Every camp tick: downed raiders, morale and flight.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    if now % LOOK != 0 {
        return;
    }
    for (at, item, n) in std::mem::take(&mut camp.raid_ai.fates.spill) {
        camp.drop_or_queue(w, at, &item, n);
    }
    if camp.raids.active.is_none() {
        spill_all_loot(camp, w);
        let betrayed: BTreeSet<u128> = camp
            .kidnapped
            .iter()
            .filter_map(|r| match r.state {
                super::kidnap::CaptiveState::Betrayed { entity } => Some(entity),
                _ => None,
            })
            .collect();
        let fates = &mut camp.raid_ai.fates;
        fates.raid = None;
        fates.carrying.clear();
        fates.hits.retain(|u, _| betrayed.contains(u));
        let down: BTreeSet<u128> = fates.downed.iter().map(|d| d.uuid).collect();
        fates.rolled.retain(|u| down.contains(u) || betrayed.contains(u));
        camp.raid_ai.groups.clear();
    }
    for (uuid, kind) in roster(camp) {
        let bleeds = !is_construct(&kind);
        let pos = w.raider_pos(uuid).map(super::filth_sources::feet_cell);
        for hit in w.raider_hits(uuid) {
            let positive = hit.amount > 0.0;
            let heavy = hit.amount >= 8.0;
            if hurt(camp, uuid, hit) && positive && bleeds {
                let p = (HIT_BLOOD_P * camp.rt.filth.settings.blood_scale()).min(1.0);
                if p > 0.0 {
                    if let Some(at) = pos.filter(|_| camp.filth_roll(p)) {
                        camp.add_filth(w, at, super::filth::Kind::Blood, if heavy { 2 } else { 1 });
                    }
                }
            }
        }
    }
    go_down(camp, w, now);
    lie_there(camp, w, now);
    let Some(diff_mod) = camp.raids.active.as_ref().map(|r| r.diff_mod) else { return };
    if now % CRY_EVERY == 0 {
        war_cry(camp, w);
    }
    if now % STEP != 0 {
        return;
    }
    let walking = camp.raids.active.as_ref().is_some_and(|r| r.phase == Phase::Raiding);
    for (uuid, _) in roster(camp) {
        w.raider_rules(uuid, walking, env_floor(diff_mod));
    }
    morale(camp, now);
    flee(camp, w);
}
