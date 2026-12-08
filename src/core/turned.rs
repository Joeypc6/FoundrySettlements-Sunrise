//! KIDNAP K10: turned captives return as named raiders (`KIDNAP.md` 2.5).

use super::body_look;
use super::camp::{Camp, Colonist};
use super::captive_thoughts;
use super::captivity;
use super::factions::FactionKind;
use super::kidnap::{self, CaptiveState, DeathCause, News, NewsKind};
use super::prison::{self, Kind, Prisoner};
use super::raiders::{self, Stats};
use super::raids::{Culture, Role};
use super::{ColonistId, Pos, Vec3, Work, World};
use crate::line;

/// Entity type id for a turned captive returning as a raider.
pub const ENTITY: &str = "foundry_settlements:turned_raider";
/// Captive hours after turning before the captive can join a raid.
pub const RETURN_DELAY_HOURS: u32 = 48;
/// Distance (blocks) at which a colonist or player recognizes a turned raider.
pub const SIGHT_RANGE: f64 = 24.0;
pub const MAX_RAIDS: u8 = 3;
pub const MAX_DAYS: u32 = 40;

/// Data needed by the engine to spawn a turned captive as a raider.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnedSpawn {
    pub record_id: u32,
    pub name: String,
    pub faction: u8,
    pub culture: Culture,
    pub at: Vec3,
    pub level: u32,
    pub diff_mod: f64,
    pub tier: u8,
    pub ranged: bool,
    pub moving: f32,
    pub manipulation: f32,
    pub look: u128,
    pub limbs: Vec<u8>,
}

/// Whether the colonist fights ranged (best combat skill is hunting).
pub fn is_ranged(c: &Colonist) -> bool {
    c.skill(Work::Hunt) > c.skill(Work::Guard)
}

/// Raider stats for a turned captive: base raid stats from `RAIDS.md` 2.4 with move speed and
/// attack damage scaled by their body capacities.
pub fn stats(culture: Culture, level: u32, diff_mod: f64, ranged: bool, moving: f32, manipulation: f32) -> Stats {
    let role = if ranged { Role::Archer } else { Role::Melee };
    let base_kind = raiders::kind_of(culture, role);
    let mut s = raiders::stats(base_kind, level, diff_mod, false).unwrap_or(Stats {
        health: (10.0 * diff_mod).max(1.0),
        armour: diff_mod.max(0.0),
        damage: 2.0,
        speed: 0.25,
        follow_range: raiders::FOLLOW_RANGE,
    });
    s.speed = (s.speed * f64::from(moving).clamp(0.15, 2.0)).max(0.05);
    s.damage = (s.damage * f64::from(manipulation).clamp(0.2, 2.0)).clamp(0.5, 20.0);
    s
}

/// RGB colour for a faction's dyed gear (matches `FactionKind::colour`).
pub fn faction_rgb(faction: u8) -> u32 {
    match FactionKind::from_id(faction).map(FactionKind::colour) {
        Some("blue") => 0x3C44AA,
        Some("green") => 0x5E7C16,
        Some("brown") => 0x835432,
        Some("black") => 0x1D1D21,
        Some("lime") => 0x80C71F,
        Some("purple") => 0x8932B8,
        Some("red") => 0xB02E26,
        Some("yellow") => 0xFED83D,
        Some("light_gray") => 0x9D9D97,
        _ => 0xB02E26,
    }
}

/// Picks one eligible `Turned` captive of `faction` to join a raid on `camp` (at least 48 captive
/// hours after `state_hour`, under `MAX_RAIDS`, and not already on the active raid roster).
pub fn pick_for_raid(camp: &Camp, faction: u8) -> Option<u32> {
    camp.kidnapped
        .iter()
        .find(|r| {
            r.info.faction == faction
                && matches!(r.state, CaptiveState::Turned { raids } if raids < MAX_RAIDS)
                && r.hours.saturating_sub(r.state_hour) >= RETURN_DELAY_HOURS
                && !on_active_raid(camp, r.info.record_id)
        })
        .map(|r| r.info.record_id)
}

fn on_active_raid(camp: &Camp, record_id: u32) -> bool {
    camp.raids
        .active
        .as_ref()
        .is_some_and(|a| a.points.iter().any(|p| p.members.iter().any(|m| m.turned_record == Some(record_id))))
}

/// Builds the spawn payload for turned captive `record_id`.
pub fn build_spawn(camp: &Camp, record_id: u32, culture: Culture, at: Vec3, level: u32, diff_mod: f64, tier: u8) -> Option<TurnedSpawn> {
    let rec = camp.kidnapped.iter().find(|r| r.info.record_id == record_id)?;
    let caps = rec.colonist.body.capacities();
    Some(TurnedSpawn {
        record_id,
        name: rec.info.name.clone(),
        faction: rec.info.faction,
        culture,
        at,
        level,
        diff_mod,
        tier,
        ranged: is_ranged(&rec.colonist),
        moving: caps.moving,
        manipulation: caps.manipulation,
        look: rec.look,
        limbs: body_look::encode(&body_look::limb_states(&rec.colonist.body)),
    })
}

/// First sight within 24 blocks of a colonist or player: sets `news = Joined`, applies turned
/// thoughts (4.4), and announces "%s is fighting for %s!". Idempotent once `Joined`.
pub fn on_spotted(camp: &mut Camp, record_id: u32, now: u64) {
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else { return };
    if camp.kidnapped[idx].news.what == NewsKind::Joined {
        return;
    }
    let hour = camp.kidnapped[idx].hours;
    let name = camp.kidnapped[idx].info.name.clone();
    let faction = camp.kidnapped[idx].info.faction;
    camp.kidnapped[idx].news = News { what: NewsKind::Joined, hour };
    captive_thoughts::on_learned_turned(camp, record_id, now);
    let who = kidnap::faction_title(camp, faction);
    camp.rt
        .jail
        .notes
        .push(line!("message.foundry_settlements.turned_raider_spotted", "%s is fighting for %s!", name, who));
}

/// Killed in a raid: memorial, mourning (4.3), and record closed (`Dead`).
/// The caller (`raid_fate::died`) lays the named corpse at the death position beforehand.
pub fn on_killed(camp: &mut Camp, record_id: u32, now: u64) {
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else { return };
    let name = camp.kidnapped[idx].info.name.clone();
    let hour = camp.kidnapped[idx].hours;
    camp.kidnapped[idx].state = CaptiveState::Dead { cause: DeathCause::Raid };
    camp.kidnapped[idx].state_hour = hour;
    camp.kidnapped[idx].news = News { what: NewsKind::Dead, hour };
    captive_thoughts::on_learned_death(camp, record_id, &name, now);
    captivity::close_record(camp, idx, NewsKind::Dead, now);
}

/// Downed and captured: builds a prisoner from the stored `Colonist`, keeping the original
/// `ColonistId` (skills, bonds, kin, body, look), closes the captive record, and clears turned
/// thoughts. The warden's recruit order brings them home (4.2 without `RESCUED`).
pub fn on_captured(camp: &mut Camp, record_id: u32, cot: Pos, now: u64) -> Option<ColonistId> {
    let idx = camp.kidnapped.iter().position(|r| r.info.record_id == record_id)?;
    let rec = camp.kidnapped.remove(idx);
    captive_thoughts::clear_turned(camp, record_id);
    let mut restored = rec.colonist;
    let id = restored.id;
    restored.look_uuid = Some(rec.look);
    restored.sleeper = None;
    let seed = camp.seed() ^ u64::from(id.0) ^ now;
    let cap = prison::capture_of(seed, u64::from(id.0), Kind::Raider, Some(rec.info.faction), true, false, Some(cot))?;
    let prisoner = Prisoner { was_turned_captive: true, was_colonist: true, ..cap.prisoner };
    restored.prisoner = Some(prisoner);
    restored.medicine_policy = camp.default_prisoner_med;
    restored.status = line!("status.foundry_settlements.prisoner", "Prisoner");
    camp.next_id = camp.next_id.max(id.0 + 1);
    camp.colonists.push(restored);
    Some(id)
}

/// Turned raider fled or the raid ended: stays `Turned` and counts the raid; after `MAX_RAIDS`
/// raids the record closes and moves to `camp.past`.
pub fn on_raid_ended(camp: &mut Camp, record_id: u32) {
    let Some(idx) = camp.kidnapped.iter().position(|r| r.info.record_id == record_id) else { return };
    let CaptiveState::Turned { raids } = &mut camp.kidnapped[idx].state else { return };
    *raids = raids.saturating_add(1);
    if *raids >= MAX_RAIDS {
        let now = camp.kidnapped[idx].seen_at;
        let news = captivity::known_status(&camp.kidnapped[idx]);
        captivity::close_record(camp, idx, news, now);
    }
}

fn dist_sq(a: Vec3, b: Vec3) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn block_of(p: Vec3) -> Pos {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

/// Checks active turned raiders for first sight within `SIGHT_RANGE` (24 blocks) of a colonist or player.
pub fn check_sight(camp: &mut Camp, w: &dyn World, now: u64) {
    let active: Vec<(u128, u32)> = match camp.raids.active.as_ref() {
        Some(raid) => raid
            .points
            .iter()
            .flat_map(|p| p.members.iter())
            .filter_map(|m| Some((m.uuid, m.turned_record?)))
            .collect(),
        None => return,
    };
    if active.is_empty() {
        return;
    }
    let colonist_positions: Vec<Vec3> = camp
        .colonists
        .iter()
        .filter(|c| c.prisoner.is_none())
        .filter_map(|c| w.colonist_pos(c.id))
        .collect();
    let max_d2 = SIGHT_RANGE * SIGHT_RANGE;
    for (uuid, rec_id) in active {
        let already = camp.kidnapped.iter().find(|r| r.info.record_id == rec_id).is_none_or(|r| r.news.what == NewsKind::Joined);
        if already {
            continue;
        }
        let Some(pos) = w.raider_pos(uuid) else { continue };
        let seen = w.player_within(block_of(pos), SIGHT_RANGE) || colonist_positions.iter().any(|&cp| dist_sq(pos, cp) <= max_d2);
        if seen {
            on_spotted(camp, rec_id, now);
        }
    }
}
