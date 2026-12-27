//! FACTIONS-EVO S3: world presence for inhabited faction colonies and raider camps, leader NPCs,
//! damage/kill/loot goodwill hooks, and site destruction.
//!
//! Re-entrancy: every hook (`joined`, `left`, `damage_post`, `living_death`, `container_opened`,
//! `hall_broken`) reads only entity tags or `LIVE` (this module's own short lock, never held across
//! a host call) and queues [`Note`] onto `state::defer`. None of them ever locks `STATE`.

use super::discovery::{self, RegionCoord};
use super::lang::lit;
use super::raiders;
use super::state::{self, Deferred, try_with_state, with_state};
use super::{COLONIST, DIMENSION, colonist_joined, killer_of};
use crate::core::Pos;
use crate::core::factions::FactionKind;
use crate::core::presence::{self, ACTIVE_REACH, Note, NpcRole, PlannedNpc};
use crate::core::raids::Spawn;
use crate::core::sites::{Site, SiteKey};
use crate::tr;
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

/// Marker tag on every spawned faction presence NPC.
pub const FACTION_NPC_TAG: &str = "foundry_faction_npc";
/// Marker tag on a faction's leader NPC.
pub const FACTION_LEADER_TAG: &str = "foundry_faction_leader";

const ACT_PREFIX: &str = "foundry_faction_act:";
const FACTION_PREFIX: &str = "foundry_faction_id:";
const SITE_PREFIX: &str = "foundry_faction_site:";

/// How often (ticks) the presence activation/deactivation pass runs.
const SYNC_EVERY: u64 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveNpc {
    uuid: u128,
    faction: u8,
    region: RegionCoord,
    site: SiteKey,
    is_leader: bool,
    is_colony_entity: bool,
    activation: u64,
}

#[derive(Clone, Debug, Default)]
struct ActiveSite {
    activation: u64,
    entities: Vec<u128>,
    entity_ids: Vec<u32>,
}

#[derive(Default)]
struct LiveRegistry {
    next_activation: u64,
    active: BTreeMap<(RegionCoord, SiteKey), ActiveSite>,
    by_entity: HashMap<u32, LiveNpc>,
}

static LIVE: Mutex<Option<LiveRegistry>> = Mutex::new(None);

fn with_live<T>(f: impl FnOnce(&mut LiveRegistry) -> T) -> T {
    let mut guard = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(LiveRegistry::default))
}

/// `(entity id, faction id)` of the faction people now in the world.
pub(crate) fn live_factions() -> Vec<(u32, u8)> {
    with_live(|r| r.by_entity.iter().map(|(&id, n)| (id, n.faction)).collect())
}

fn activation_tag(act: u64) -> String {
    format!("{ACT_PREFIX}{act}")
}

fn faction_tag(faction: u8) -> String {
    format!("{FACTION_PREFIX}{faction}")
}

fn site_tag(region: RegionCoord, key: SiteKey) -> String {
    match key {
        SiteKey::Seed { set, cx, cz } => format!("{SITE_PREFIX}{}:{}:s:{set}:{cx}:{cz}", region[0], region[1]),
        SiteKey::Founded { epoch, n } => format!("{SITE_PREFIX}{}:{}:f:{epoch}:{n}", region[0], region[1]),
        SiteKey::Outpost { cx, cz } => format!("{SITE_PREFIX}{}:{}:o:{cx}:{cz}", region[0], region[1]),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedTags {
    pub faction: u8,
    pub region: RegionCoord,
    pub site: SiteKey,
    pub activation: u64,
    pub is_leader: bool,
}

pub(crate) fn parse_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Option<ParsedTags> {
    let mut has_marker = false;
    let mut faction = None;
    let mut site_part = None;
    let mut activation = None;
    let mut is_leader = false;
    for t in tags {
        if t == FACTION_NPC_TAG {
            has_marker = true;
        } else if t == FACTION_LEADER_TAG {
            is_leader = true;
        } else if let Some(rest) = t.strip_prefix(ACT_PREFIX) {
            activation = rest.parse::<u64>().ok();
        } else if let Some(rest) = t.strip_prefix(FACTION_PREFIX) {
            faction = rest.parse::<u8>().ok();
        } else if let Some(rest) = t.strip_prefix(SITE_PREFIX) {
            let parts: Vec<&str> = rest.split(':').collect();
            if parts.len() >= 5 {
                let rx = parts[0].parse::<i32>().ok();
                let rz = parts[1].parse::<i32>().ok();
                let key = match parts[2] {
                    "s" if parts.len() == 6 => Some(SiteKey::Seed {
                        set: parts[3].parse().ok()?,
                        cx: parts[4].parse().ok()?,
                        cz: parts[5].parse().ok()?,
                    }),
                    "f" if parts.len() == 5 => Some(SiteKey::Founded {
                        epoch: parts[3].parse().ok()?,
                        n: parts[4].parse().ok()?,
                    }),
                    "o" if parts.len() == 5 => Some(SiteKey::Outpost {
                        cx: parts[3].parse().ok()?,
                        cz: parts[4].parse().ok()?,
                    }),
                    _ => None,
                };
                if let (Some(rx), Some(rz), Some(key)) = (rx, rz, key) {
                    site_part = Some(([rx, rz], key));
                }
            }
        }
    }
    if !has_marker {
        return None;
    }
    let (region, site) = site_part?;
    Some(ParsedTags {
        faction: faction?,
        region,
        site,
        activation: activation?,
        is_leader,
    })
}

fn read_entity_tags(host: &dyn Host, entity: EntityRef) -> Option<ParsedTags> {
    let tags = entity.tags(host)?;
    if !tags.contains(FACTION_NPC_TAG) {
        return None;
    }
    let strings: Vec<String> = tags.iter_utf16().map(String::from_utf16_lossy).collect();
    parse_tags(strings.iter().map(String::as_str))
}

/// The faction one of its people at a site or on a visit belongs to.
pub(crate) fn faction_of(host: &dyn Host, entity: EntityRef) -> Option<u8> {
    read_entity_tags(host, entity).map(|t| t.faction)
}

/// Queues a faction-presence hook note for the next tick (safe while `STATE` is held).
pub fn note(note: Note) {
    state::defer(Deferred::FactionNpc(note));
}

/// `entity_join_level`: defers stale-activation check for any tagged faction presence NPC.
/// Never locks `STATE`.
pub fn joined(host: &dyn Host, entity: EntityRef, kind: &str) {
    if kind != COLONIST && crate::core::raids::raider(kind).is_none() {
        return;
    }
    let Some(parsed) = read_entity_tags(host, entity) else { return };
    note(Note::Joined {
        entity: entity.id().get(),
        region: parsed.region,
        site: parsed.site,
        activation: parsed.activation,
    });
}

/// Whether the entity is a live colonist-kind NPC of a faction's colony. Never locks `STATE`.
pub fn colony_npc(entity_id: u32) -> bool {
    with_live(|reg| reg.by_entity.get(&entity_id).is_some_and(|n| n.is_colony_entity))
}

/// `entity_leave_level`: forgets the entity id from the live lookup table. Never locks `STATE`.
pub fn left(entity_id: u32) {
    with_live(|reg| {
        reg.by_entity.remove(&entity_id);
    });
}

/// `living_damage_post`: records a hit on a live faction NPC without locking `STATE`.
pub fn damage_post(event: &LivingDamagePostEvent<'_>) {
    if event.entity <= 0 || event.source.causing <= 0 {
        return;
    }
    let hp = event.container.new_damage();
    if hp <= 0.0 || !hp.is_finite() {
        return;
    }
    damage_post_by_id(
        event.entity as u32,
        event.source.causing as u32,
        presence::is_ranged_damage(event.source.damage_type),
        hp,
    );
}

pub(crate) fn damage_post_by_id(entity: u32, attacker: u32, ranged: bool, hp: f32) {
    let tracked = with_live(|reg| reg.by_entity.contains_key(&entity));
    if !tracked {
        return;
    }
    note(Note::Damaged { entity, attacker, ranged, hp });
}

/// `living_death`: defers faction NPC death handling without locking `STATE`.
pub fn living_death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.kind != COLONIST && crate::core::raids::raider(event.kind).is_none() {
        return;
    }
    let live = with_live(|reg| reg.by_entity.remove(&event.entity));
    let killer_entity = (event.source.causing > 0).then_some(event.source.causing as u32);
    if let Some(info) = live {
        note(Note::Killed {
            entity: event.entity,
            uuid: info.uuid,
            faction: info.faction,
            region: info.region,
            site: info.site,
            is_leader: info.is_leader,
            is_colony_entity: info.is_colony_entity,
            killer_entity,
        });
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    let Some(parsed) = read_entity_tags(&*host, entity) else { return };
    let Some(uuid) = entity.uuid(host) else { return };
    note(Note::Killed {
        entity: event.entity,
        uuid,
        faction: parsed.faction,
        region: parsed.region,
        site: parsed.site,
        is_leader: parsed.is_leader,
        is_colony_entity: event.kind == COLONIST,
        killer_entity,
    });
}

/// `container_opened`: defers chest-loot check for unclaimed containers. Never locks `STATE`.
pub fn container_opened(player: u128, pos: Pos) {
    note(Note::ContainerOpened { player, pos });
}

/// `break_block`: defers town-hall break check for unclaimed world-gen town halls. Never locks `STATE`.
pub fn hall_broken(player: u128, pos: Pos) {
    note(Note::HallBroken { player, pos });
}

/// Applies a deferred faction presence note on the level tick with `STATE` free.
pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    if try_with_state(|s| s.loaded) != Some(true) {
        return self::note(note.clone());
    }
    let level = host.level(DIMENSION);
    let now = level.and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;

    match *note {
        Note::Joined { entity, region, site, activation } => {
            let current = with_live(|reg| reg.active.get(&(region, site)).map(|a| a.activation));
            if current != Some(activation) {
                if let Some(e) = host.entity(entity) {
                    let _ = e.discard(host);
                }
            }
        }
        Note::Damaged { entity, attacker, ranged, hp } => {
            let faction = with_live(|reg| reg.by_entity.get(&entity).map(|n| n.faction));
            let Some(faction) = faction else { return };
            let Some(attacker_ref) = host.entity(attacker) else { return };
            let Some(killer) = killer_of(host, attacker_ref) else { return };
            with_state(|state| {
                if presence::apply_damage(&mut state.camps, faction, killer, ranged, hp, now) {
                    state.dirty = true;
                }
            });
        }
        Note::Killed {
            entity: _,
            uuid,
            faction: _,
            region,
            site: site_key,
            is_leader,
            is_colony_entity,
            killer_entity,
        } => {
            with_live(|reg| {
                if let Some(active) = reg.active.get_mut(&(region, site_key)) {
                    active.entities.retain(|&u| u != uuid);
                }
            });
            let killer = killer_entity
                .and_then(|id| host.entity(id))
                .and_then(|e| killer_of(host, e));

            let mut destroyed_info: Option<(String, String)> = None;
            let mut leader_info: Option<(String, String)> = None;

            with_state(|state| {
                let faction_clock = state.faction_clock;
                let Some(roster) = state.roster.as_mut() else { return };
                let result = discovery::with_site_mut(region, site_key, |site| {
                    let site_name = site.name.clone();
                    let faction_id = site.faction;
                    let faction_name = roster
                        .get(faction_id)
                        .map(|r| r.name.clone())
                        .or_else(|| FactionKind::from_id(faction_id).map(|k| k.names()[0].to_owned()))
                        .unwrap_or_default();
                    let leader_name = roster.get(faction_id).map(|r| r.leader.clone()).unwrap_or_default();
                    // Raider-type kills are already counted by `lib.rs::living_death`; avoid double-counting.
                    let outcome = presence::apply_member_kill(
                        site,
                        roster,
                        &mut state.camps,
                        &mut state.evolution,
                        &state.rules,
                        is_leader,
                        killer,
                        is_colony_entity,
                        faction_clock,
                        now,
                    );
                    (outcome, site_name, faction_name, leader_name)
                });
                if let Some((outcome, site_name, faction_name, leader_name)) = result {
                    state.dirty = true;
                    if outcome.leader_killed && !leader_name.is_empty() {
                        leader_info = Some((leader_name, faction_name.clone()));
                    }
                    if outcome.site_destroyed {
                        destroyed_info = Some((site_name, faction_name));
                    }
                }
            });

            if let Some((leader_name, faction_name)) = leader_info {
                let _ = host.messages().broadcast(tr!(
                    "message.foundry_settlements.faction_leader_killed",
                    "%s, leader of %s, has been killed.",
                    leader_name,
                    faction_name
                ));
            }
            if let Some((site_name, faction_name)) = destroyed_info {
                if let Some(level) = level {
                    deactivate_site(host, level, region, site_key);
                }
                let _ = host.messages().broadcast(tr!(
                    "message.foundry_settlements.faction_site_destroyed",
                    "%s (%s) has been destroyed.",
                    site_name,
                    faction_name
                ));
            }
        }
        Note::ContainerOpened { player, pos } => {
            with_state(|state| {
                if !state.rules.factions_enabled {
                    return;
                }
                let looted = discovery::with_inhabited_site_at_mut(pos, true, |_, site| {
                    presence::apply_chest_loot(site, &mut state.camps, player, pos, now)
                });
                if looted == Some(true) {
                    state.dirty = true;
                }
            });
        }
        Note::HallBroken { player, pos } => {
            let mut destroyed: Option<(RegionCoord, SiteKey, String, String)> = None;
            with_state(|state| {
                if !state.rules.factions_enabled {
                    return;
                }
                let faction_clock = state.faction_clock;
                let Some(roster) = state.roster.as_mut() else { return };
                let result = discovery::with_inhabited_site_at_mut(pos, true, |region, site| {
                    let key = site.key;
                    let site_name = site.name.clone();
                    let faction_name = roster
                        .get(site.faction)
                        .map(|r| r.name.clone())
                        .or_else(|| FactionKind::from_id(site.faction).map(|k| k.names()[0].to_owned()))
                        .unwrap_or_default();
                    let out = presence::destroy_site(
                        site,
                        roster,
                        &mut state.camps,
                        &mut state.evolution,
                        &state.rules,
                        Some(crate::core::goodwill::Killer::Player(player)),
                        faction_clock,
                        now,
                    );
                    (out.destroyed, region, key, site_name, faction_name)
                });
                if let Some((true, region, key, site_name, faction_name)) = result {
                    state.dirty = true;
                    destroyed = Some((region, key, site_name, faction_name));
                }
            });
            if let Some((region, key, site_name, faction_name)) = destroyed {
                if let Some(level) = level {
                    deactivate_site(host, level, region, key);
                }
                let _ = host.messages().broadcast(tr!(
                    "message.foundry_settlements.faction_site_destroyed",
                    "%s (%s) has been destroyed.",
                    site_name,
                    faction_name
                ));
            }
        }
    }
}

/// Per-tick presence driver (runs in the overworld tick after `discovery::tick`).
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if host.level(DIMENSION) != Some(level) || time % SYNC_EVERY != 0 {
        return;
    }

    // 1. Check leader succession (3 days after a leader's death).
    let mut succeeded_notices: Vec<(String, String)> = Vec::new();
    let Some((enabled, npc_cap, evo, faction_clock, mut roster)) = try_with_state(|s| {
        if !s.loaded {
            return None;
        }
        if let Some(roster) = s.roster.as_mut() {
            for (fid, new_leader) in roster.tick_succession(time) {
                let fname = roster.get(fid).map(|r| r.name.clone()).unwrap_or_default();
                succeeded_notices.push((new_leader, fname));
                s.dirty = true;
            }
        }
        Some((
            s.rules.factions_enabled,
            s.rules.faction_npcs_per_site,
            s.evolution.evolution.factor(),
            s.faction_clock,
            s.roster.clone(),
        ))
    })
    .flatten() else {
        return;
    };

    for (new_leader, faction_name) in succeeded_notices {
        let _ = host.messages().broadcast(tr!(
            "message.foundry_settlements.faction_leader_succeeded",
            "%s is now the new leader of %s.",
            new_leader,
            faction_name
        ));
    }

    if !enabled || npc_cap <= 0 {
        deactivate_all(host, level);
        return;
    }

    let mut players = Vec::new();
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) {
            continue;
        }
        if let Some(at) = p.body(&*host).and_then(|body| body.entity().position(&*host)) {
            players.push(at.map(|v| v.floor() as i32));
        }
    }
    if players.is_empty() {
        deactivate_all(host, level);
        return;
    }

    let near = discovery::inhabited_sites_near(&players, ACTIVE_REACH, faction_clock, evo, roster.as_ref());
    let mut desired: BTreeSet<(RegionCoord, SiteKey)> = BTreeSet::new();
    let mut seats_assigned: Vec<(u8, SiteKey)> = Vec::new();

    for (coord, site) in &near {
        let probe_y = site.y.unwrap_or(64);
        if !level.should_tick_blocks_at(&*host, [site.pos[0], probe_y, site.pos[1]]).unwrap_or(false) {
            continue;
        }
        desired.insert((*coord, site.key));
        if let Some(r) = roster.as_mut() {
            if r.assign_seat(site.faction, site.key) {
                seats_assigned.push((site.faction, site.key));
            }
        }
    }

    if !seats_assigned.is_empty() {
        let _ = try_with_state(|s| {
            if let Some(r) = s.roster.as_mut() {
                for (fid, key) in seats_assigned {
                    if r.assign_seat(fid, key) {
                        s.dirty = true;
                    }
                }
            }
        });
    }

    // Deactivate sites that are no longer near a player or no longer inhabited.
    let to_deactivate: Vec<(RegionCoord, SiteKey)> = with_live(|reg| {
        reg.active
            .keys()
            .copied()
            .filter(|k| !desired.contains(k))
            .collect()
    });
    for (coord, key) in to_deactivate {
        deactivate_site(host, level, coord, key);
    }

    // Activate newly in-range sites.
    let Some(roster) = roster else { return };
    for (coord, site) in near {
        if !desired.contains(&(coord, site.key)) {
            continue;
        }
        let already = with_live(|reg| reg.active.contains_key(&(coord, site.key)));
        if already {
            continue;
        }
        activate_site(host, level, coord, &site, &roster, npc_cap);
    }
}

fn find_surface_y(host: &dyn ServerHost, level: LevelRef, x: i32, z: i32, hint: Option<i32>) -> i32 {
    let is_air = |p: Pos| {
        level
            .block_state(host, p)
            .is_some_and(|s| host.block_states().is_air(s) == Some(true))
    };
    let sturdy = |p: Pos| level.block_face_sturdy(host, p, BlockFace::Up, SupportType::Full) == Some(true);
    let (hi, lo) = match hint {
        Some(y) => ((y + 16).min(240), (y - 16).max(32)),
        None => (160, 48),
    };
    for y in (lo..=hi).rev() {
        if sturdy([x, y - 1, z]) && is_air([x, y, z]) && is_air([x, y + 1, z]) {
            return y;
        }
    }
    hint.unwrap_or(64)
}

fn equip_colony_npc(host: &mut dyn ServerHost, entity: EntityRef, npc: &PlannedNpc) {
    dress(host, entity, npc.colour, matches!(npc.role, NpcRole::Guard | NpcRole::Leader).then_some(npc.tier));
}

/// A tunic in the faction's colour, and for a fighter the helmet and sword of its tier.
pub(super) fn dress(host: &mut dyn ServerHost, entity: EntityRef, colour: &str, armed: Option<u8>) {
    let Some(living) = host.living(entity) else { return };
    let rgb = presence::faction_colour_rgb(colour);
    if let Some(tunic) = raiders::stack(&*host, "minecraft:leather_chestplate") {
        let dyed = raiders::with(&*host, tunic, "minecraft:dyed_color", Tag::Int(rgb as i32));
        let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(dyed));
    }
    if let Some(tier) = armed {
        let (helm, weapon) = match tier {
            0 => ("minecraft:leather_helmet", "minecraft:stone_sword"),
            1 => ("minecraft:chainmail_helmet", "minecraft:iron_sword"),
            2 | 3 => ("minecraft:iron_helmet", "minecraft:iron_sword"),
            _ => ("minecraft:diamond_helmet", "minecraft:diamond_sword"),
        };
        if let Some(h) = raiders::stack(&*host, helm) {
            let h = if helm == "minecraft:leather_helmet" {
                raiders::with(&*host, h, "minecraft:dyed_color", Tag::Int(rgb as i32))
            } else {
                h
            };
            let _ = living.set_equipment(host, EquipmentSlot::Head, Some(h));
        }
        if let Some(w) = raiders::stack(&*host, weapon) {
            let _ = living.set_equipment(host, EquipmentSlot::MainHand, Some(w));
        }
    }
}

fn tag_npc(host: &mut dyn ServerHost, entity: EntityRef, region: RegionCoord, site: &Site, activation: u64, is_leader: bool) {
    let _ = entity.add_tag(host, FACTION_NPC_TAG);
    let _ = entity.add_tag(host, &activation_tag(activation));
    let _ = entity.add_tag(host, &faction_tag(site.faction));
    let _ = entity.add_tag(host, &site_tag(region, site.key));
    if is_leader {
        let _ = entity.add_tag(host, FACTION_LEADER_TAG);
    }
}

fn activate_site(
    host: &mut dyn ServerHost,
    level: LevelRef,
    region: RegionCoord,
    site: &Site,
    roster: &crate::core::diplomacy::Roster,
    cap: i32,
) {
    let planned = presence::plan_npcs(site, roster, cap);
    if planned.is_empty() {
        return;
    }
    let activation = with_live(|reg| {
        reg.next_activation = reg.next_activation.wrapping_add(1).max(1);
        let act = reg.next_activation;
        reg.active.insert((region, site.key), ActiveSite { activation: act, entities: Vec::new(), entity_ids: Vec::new() });
        act
    });

    let mut spawned_uuids = Vec::new();
    let mut spawned_ids = Vec::new();
    let mut live_entries = Vec::new();

    for npc in &planned {
        let x = site.pos[0] + npc.offset[0];
        let z = site.pos[1] + npc.offset[1];
        let y = find_surface_y(&*host, level, x, z, site.y);
        let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let is_leader = npc.role == NpcRole::Leader;

        let spawned_entity = if npc.is_colony {
            let Some(entity) = level.spawn_mob(host, COLONIST, at, SpawnReason::Event) else {
                continue;
            };
            colonist_joined(host, entity);
            equip_colony_npc(host, entity, npc);
            Some(entity)
        } else {
            let spec = Spawn {
                kind: npc.kind,
                at,
                level: u32::from(npc.tier) * 200,
                diff_mod: 1.0,
                tier: npc.tier,
                elite: is_leader && npc.tier >= 4,
                rider: None,
            };
            let uuids = raiders::spawn(host, level, &spec);
            uuids.first().and_then(|&u| level.entity_by_uuid(&*host, EntityUuid(u)))
        };

        let Some(entity) = spawned_entity else { continue };
        let Some(uuid) = entity.uuid(host) else { continue };
        let eid = entity.id().get();
        tag_npc(host, entity, region, site, activation, is_leader);
        if let Some(name) = &npc.name {
            let _ = entity.set_custom_name(host, Some(lit(name)));
            let _ = entity.set_custom_name_visible(host, true);
        }
        spawned_uuids.push(uuid);
        spawned_ids.push(eid);
        live_entries.push((
            eid,
            LiveNpc {
                uuid,
                faction: site.faction,
                region,
                site: site.key,
                is_leader,
                is_colony_entity: npc.is_colony,
                activation,
            },
        ));
    }

    with_live(|reg| {
        if let Some(active) = reg.active.get_mut(&(region, site.key)) {
            if active.activation == activation {
                active.entities = spawned_uuids;
                active.entity_ids = spawned_ids;
            }
        }
        for (eid, entry) in live_entries {
            reg.by_entity.insert(eid, entry);
        }
    });
}

fn deactivate_site(host: &mut dyn ServerHost, level: LevelRef, region: RegionCoord, key: SiteKey) {
    let removed = with_live(|reg| {
        let active = reg.active.remove(&(region, key))?;
        for &eid in &active.entity_ids {
            reg.by_entity.remove(&eid);
        }
        Some(active.entities)
    });
    let Some(uuids) = removed else { return };
    for uuid in uuids {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            // Discarding is not a death (FACTIONS-EVO 5.6).
            let _ = e.discard(host);
        }
    }
}

fn deactivate_all(host: &mut dyn ServerHost, level: LevelRef) {
    let keys: Vec<(RegionCoord, SiteKey)> = with_live(|reg| reg.active.keys().copied().collect());
    for (region, key) in keys {
        deactivate_site(host, level, region, key);
    }
}

/// Clears all in-memory presence tracking when the server stops.
pub fn reset() {
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faction_npc_tags_round_trip_for_seed_and_founded_sites() {
        let seed_key = SiteKey::Seed { set: 2, cx: -14, cz: 37 };
        let tags = [
            FACTION_NPC_TAG.to_owned(),
            FACTION_LEADER_TAG.to_owned(),
            activation_tag(42),
            faction_tag(6),
            site_tag([-1, 2], seed_key),
        ];
        let parsed = parse_tags(tags.iter().map(String::as_str)).unwrap();
        assert_eq!(
            parsed,
            ParsedTags {
                faction: 6,
                region: [-1, 2],
                site: seed_key,
                activation: 42,
                is_leader: true,
            }
        );

        let founded_key = SiteKey::Founded { epoch: 5, n: 3 };
        let tags2 = [
            FACTION_NPC_TAG.to_owned(),
            activation_tag(9),
            faction_tag(1),
            site_tag([0, -3], founded_key),
        ];
        let parsed2 = parse_tags(tags2.iter().map(String::as_str)).unwrap();
        assert_eq!(
            parsed2,
            ParsedTags {
                faction: 1,
                region: [0, -3],
                site: founded_key,
                activation: 9,
                is_leader: false,
            }
        );

        let outpost_key = SiteKey::outpost([-40, 25]);
        let tags3 = [
            FACTION_NPC_TAG.to_owned(),
            activation_tag(9),
            faction_tag(10),
            site_tag([-1, 0], outpost_key),
        ];
        assert_eq!(parse_tags(tags3.iter().map(String::as_str)).unwrap().site, outpost_key);

        // Missing marker tag is ignored.
        assert!(parse_tags([activation_tag(1), faction_tag(0)].iter().map(String::as_str)).is_none());
    }
}
