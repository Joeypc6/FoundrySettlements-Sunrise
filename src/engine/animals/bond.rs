//! Bonds between animals and their masters, and nuzzling (spec 6). B1.

use crate::core::animals::bond::{self as core_bond, Cause};
use crate::core::animals::tame as core_tame;
use crate::core::animals::{AnimalData, MasterRef, Note, Owner, herd as core_herd};
use crate::engine::state::{State, try_with_state};
use crate::trx;
use mod_api::*;
use std::sync::OnceLock;

const NUZZLE_CHECK_EVERY: u64 = 200;

static HEART: OnceLock<ParticleKey> = OnceLock::new();

fn game_time(host: &dyn Host) -> u64 {
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

fn spawn_hearts(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(&key) = HEART.get() else {
        super::tame::spawn_hearts(host, entity);
        return;
    };
    let Some(level) = host.level(crate::engine::DIMENSION) else { return };
    let Some(pos) = entity.position(&*host) else { return };
    let options = ParticleOptions::simple(key);
    let _ = level.send_particles(host, &options, None, [pos[0], pos[1] + 0.8, pos[2]], [0.35, 0.35, 0.35], 0.02, 7);
}

fn animal_label(host: &dyn Host, entity: EntityRef, kind: &str) -> Text {
    let label = entity
        .name(host)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::core::short(kind).replace('_', " "));
    Text::literal(label)
}

/// Gives a newly bonded animal a vanilla custom name if it does not already have one (spec 6).
fn ensure_bond_name(host: &mut dyn ServerHost, animal: EntityRef) -> Option<String> {
    if matches!(animal.custom_name(&*host), Ok(Some(_))) {
        return animal.name(&*host);
    }
    let uuid = animal.uuid(host)?;
    let name = core_bond::pet_name(uuid).to_owned();
    let _ = animal.set_custom_name(host, Some(Text::literal(name.clone())));
    Some(name)
}

/// Simple step-ray line-of-sight check between eye heights of two entities (spec 6).
fn has_line_of_sight(host: &dyn Host, level: LevelRef, from: [f64; 3], to: [f64; 3]) -> bool {
    let a = [from[0], from[1] + 0.8, from[2]];
    let b = [to[0], to[1] + 1.2, to[2]];
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist * 2.0).ceil() as i32;
    if steps <= 1 {
        return true;
    }
    let states = host.block_states();
    for s in 1..steps {
        let t = f64::from(s) / f64::from(steps);
        let p = [
            (a[0] + dx * t).floor() as i32,
            (a[1] + dy * t).floor() as i32,
            (a[2] + dz * t).floor() as i32,
        ];
        if let Some(bs) = level.block_state(host, p) {
            if states.is_air(bs) != Some(true) {
                let id = bs.block().id(host).unwrap_or_default();
                let pass = id.contains("glass")
                    || id.contains("fence")
                    || id.contains("bars")
                    || id.contains("grass")
                    || id.contains("fern")
                    || id.contains("flower")
                    || id.contains("leaves")
                    || id.contains("torch")
                    || id.contains("carpet")
                    || id.contains("bed");
                if !pass {
                    return false;
                }
            }
        }
    }
    true
}

/// Rolls a bond for `animal` with `who`, naming it and messaging a bonded player on success (spec 6).
pub(super) fn roll_bond(
    host: &mut dyn ServerHost,
    animal: EntityRef,
    data: &mut AnimalData,
    who: MasterRef,
    cause: Cause,
    seed: u64,
) -> bool {
    let roll = super::tame::next_roll(seed) % core_bond::ROLL_SCALE;
    if !core_bond::try_bond(data, who, cause, roll) {
        return false;
    }
    let name = ensure_bond_name(host, animal);
    spawn_hearts(host, animal);
    if let MasterRef::Player(puuid) = who {
        if let Some(player) = host.player(puuid) {
            let label = name
                .map(Text::literal)
                .unwrap_or_else(|| animal_label(&*host, animal, &crate::engine::kind_of(&*host, animal)));
            let _ = player.tell(host, trx!("message.foundry_settlements.animal_bonded", "%s has bonded with you.", label));
        }
    }
    true
}

/// Notifies a bonded colonist or player when a bonded animal is released (spec 6).
pub(super) fn on_released(host: &mut dyn ServerHost, old_data: &AnimalData, label: Text, now: u64) {
    let Some(bonded) = old_data.bonded else {
        return;
    };
    match bonded {
        MasterRef::Colonist(cid) => {
            let _ = try_with_state(|state| {
                if !state.rules.animals || !state.rules.animal_bonding {
                    return;
                }
                for camp in &mut state.camps {
                    if camp.colonists.iter().any(|c| c.id.0 == cid) {
                        core_bond::lost(camp, old_data, false, now);
                        state.dirty = true;
                        break;
                    }
                }
            });
        }
        MasterRef::Player(puuid) => {
            if !super::tame::snapshot_settings().bonding {
                return;
            }
            if let Some(player) = host.player(puuid) {
                let _ = player.tell(host, trx!("message.foundry_settlements.animal_bonded_lost", "Your bonded animal %s is gone.", label));
            }
        }
    }
}

/// B1.
pub fn register(r: &mut dyn Registrar) {
    let _ = HEART.set(r.particle_key("minecraft:heart"));
}

/// Periodic near-master bonding (every 1000 ticks within 12 blocks with LoS, 0.1%)
/// and nuzzling (within 4 blocks, mean `nuzzle_hours * 1000` ticks) (spec 6). B1.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if !state.rules.animals || !state.rules.animal_bonding {
        return;
    }
    let do_near = now > 0 && now % core_bond::NEAR_INTERVAL == 0;
    let do_nuzzle = now > 0 && now % NUZZLE_CHECK_EVERY == 0;
    if !do_near && !do_nuzzle {
        return;
    }

    let near_d2 = core_bond::NEAR_RANGE * core_bond::NEAR_RANGE;
    let nuzzle_d2 = core_bond::NUZZLE_RANGE * core_bond::NUZZLE_RANGE;

    for camp in &mut state.camps {
        if camp.herd.is_empty() {
            continue;
        }
        let colonist_positions: Vec<(u32, [f64; 3])> = camp
            .colonists
            .iter()
            .filter_map(|c| {
                let e = level.entity_by_uuid(&*host, EntityUuid(c.uuid))?;
                let pos = e.position(&*host)?;
                Some((c.id.0, pos))
            })
            .collect();

        let mut nuzzle_hits: Vec<u32> = Vec::new();

        for row in &mut camp.herd {
            if row.data.corpse.is_some() || row.data.owner.is_none() {
                continue;
            }
            let Some(animal) = level.entity_by_uuid(&*host, EntityUuid(row.uuid)) else {
                continue;
            };
            if animal.is_alive(&*host) != Some(true) {
                continue;
            }
            let flags = super::tame::live_flags(&*host, animal);
            if flags.downed || flags.corpse {
                continue;
            }
            let Some(ap) = animal.position(&*host) else {
                continue;
            };

            if do_near && row.data.bonded.is_none() {
                if let Some(master) = row.data.master {
                    let mp = match master {
                        MasterRef::Colonist(cid) => colonist_positions.iter().find(|(id, _)| *id == cid).map(|(_, p)| *p),
                        MasterRef::Player(puuid) => host
                            .player(puuid)
                            .filter(|p| p.level(&*host) == Some(level))
                            .and_then(|p| p.body(&*host))
                            .and_then(|body| body.entity().position(&*host)),
                    };
                    if let Some(mp) = mp {
                        let d2 = (ap[0] - mp[0]).powi(2) + (ap[1] - mp[1]).powi(2) + (ap[2] - mp[2]).powi(2);
                        if d2 <= near_d2 && has_line_of_sight(&*host, level, ap, mp) {
                            let mut data = super::read(host, animal).unwrap_or_else(|| row.data.clone());
                            let seed = now ^ (row.uuid as u64) ^ 0x4E45_4152;
                            if roll_bond(host, animal, &mut data, master, Cause::Near, seed) {
                                let _ = super::write(host, animal, &data);
                                if let Some(name) = animal.name(&*host).filter(|s| !s.is_empty()) {
                                    row.name = name;
                                }
                                row.data = data;
                                state.dirty = true;
                            }
                        }
                    }
                }
            }

            if do_nuzzle {
                let kind = crate::engine::kind_of(&*host, animal);
                let nuzzle_hours = super::def(&*host, &kind).map_or(0, |d| d.nuzzle_hours());
                if nuzzle_hours > 0 {
                    let p = core_bond::nuzzle_chance(nuzzle_hours, NUZZLE_CHECK_EVERY);
                    let seed = now ^ (row.uuid as u64) ^ 0x4E55_5A5A;
                    let roll = super::tame::next_roll(seed);
                    if core_tame::roll_succeeds(p, roll) {
                        let nearest_col = colonist_positions
                            .iter()
                            .filter_map(|&(cid, cp)| {
                                let d2 = (ap[0] - cp[0]).powi(2) + (ap[1] - cp[1]).powi(2) + (ap[2] - cp[2]).powi(2);
                                (d2 <= nuzzle_d2).then_some((d2, cid))
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, cid)| cid);
                        if let Some(cid) = nearest_col {
                            nuzzle_hits.push(cid);
                            spawn_hearts(host, animal);
                        } else if let Some(player) = host.player(camp.owner).filter(|p| p.level(&*host) == Some(level)) {
                            if let Some(pp) = player.body(&*host).and_then(|body| body.entity().position(&*host)) {
                                let d2 = (ap[0] - pp[0]).powi(2) + (ap[1] - pp[1]).powi(2) + (ap[2] - pp[2]).powi(2);
                                if d2 <= nuzzle_d2 {
                                    spawn_hearts(host, animal);
                                    let label = animal_label(&*host, animal, &kind);
                                    let _ = player.tell(host, trx!("message.foundry_settlements.animal_nuzzled", "%s nuzzled you.", label));
                                }
                            }
                        }
                    }
                }
            }
        }

        for cid in nuzzle_hits {
            if core_bond::nuzzle(camp, cid, now) {
                state.dirty = true;
            }
        }
    }
}

/// Handles `Note::Died` for bonded animals, giving `bonded_animal_died` to the bonded colonist
/// or a message to the bonded player (spec 6). B1.
pub fn note(host: &mut dyn ServerHost, state: &mut State, note: &Note) {
    let Note::Died { uuid, .. } = *note else {
        return;
    };
    if !state.rules.animals || !state.rules.animal_bonding {
        return;
    }
    let now = game_time(&*host);

    let mut entity_label: Option<Text> = None;
    let live_data = host
        .level(crate::engine::DIMENSION)
        .and_then(|l| l.entity_by_uuid(&*host, EntityUuid(uuid)))
        .and_then(|e| {
            let kind = crate::engine::kind_of(&*host, e);
            entity_label = Some(animal_label(&*host, e, &kind));
            super::read(host, e)
        });

    let herd_row = state
        .camps
        .iter()
        .find_map(|c| core_herd::row(c, uuid).map(|r| (r.data.clone(), r.name.clone())));

    let data = live_data.or_else(|| herd_row.as_ref().map(|(d, _)| d.clone()));
    let Some(data) = data else {
        return;
    };
    let Some(bonded) = data.bonded else {
        return;
    };

    match bonded {
        MasterRef::Colonist(cid) => {
            for camp in &mut state.camps {
                if camp.colonists.iter().any(|c| c.id.0 == cid) {
                    core_bond::lost(camp, &data, true, now);
                    state.dirty = true;
                    break;
                }
            }
        }
        MasterRef::Player(puuid) => {
            if let Some(player) = host.player(puuid) {
                let label = entity_label
                    .or_else(|| herd_row.map(|(_, name)| Text::literal(name)))
                    .unwrap_or_else(|| Text::literal("animal"));
                let _ = player.tell(host, trx!("message.foundry_settlements.animal_bonded_died", "Your bonded animal %s has died.", label));
            }
        }
    }
}

/// `/foundry animal bond`: binds the nearest tamed animal to the nearest colonist (or player if none) (spec 6, 10). B1.
pub fn force(host: &mut dyn ServerHost, animal: EntityRef, player: PlayerRef) -> bool {
    if animal.is_alive(&*host) != Some(true) {
        return false;
    }
    let flags = super::tame::live_flags(&*host, animal);
    if flags.corpse {
        return false;
    }
    let mut data = super::read(host, animal).unwrap_or_default();
    if !flags.tamed && data.owner.is_none() {
        return false;
    }
    let level = host.level(crate::engine::DIMENSION);
    let ap = animal.position(&*host);
    let now = game_time(&*host);

    // Spec 6 PC test: bind to the nearest colonist, falling back to the player if no colonist exists.
    let nearest_colonist: Option<(u32, u32)> = try_with_state(|state| {
        let mut best: Option<(f64, u32, u32)> = None;
        for camp in &state.camps {
            if let Some(Owner::Colony(cid)) = data.owner {
                if camp.colony_id != 0 && camp.colony_id != cid {
                    continue;
                }
            }
            for c in &camp.colonists {
                let d2 = match (level, ap) {
                    (Some(l), Some(ap)) => l
                        .entity_by_uuid(&*host, EntityUuid(c.uuid))
                        .and_then(|e| e.position(&*host))
                        .map(|cp| (ap[0] - cp[0]).powi(2) + (ap[1] - cp[1]).powi(2) + (ap[2] - cp[2]).powi(2))
                        .unwrap_or(f64::MAX),
                    _ => f64::MAX,
                };
                if best.is_none_or(|(bd, _, _)| d2 < bd) {
                    best = Some((d2, camp.colony_id, c.id.0));
                }
            }
        }
        best.map(|(_, camp_id, cid)| (camp_id, cid))
    })
    .flatten();

    let who = match nearest_colonist {
        Some((_, cid)) => MasterRef::Colonist(cid),
        None => MasterRef::Player(player.uuid()),
    };

    if !core_bond::apply_bond(&mut data, who) {
        return false;
    }
    let name = ensure_bond_name(host, animal);
    if !super::write(host, animal, &data) {
        return false;
    }
    spawn_hearts(host, animal);

    if let Some(uuid) = animal.uuid(host) {
        let updated = data.clone();
        let _ = try_with_state(|state| {
            for camp in &mut state.camps {
                if let Some(row) = core_herd::row_mut(camp, uuid) {
                    row.data = updated.clone();
                    if let Some(ref n) = name {
                        row.name = n.clone();
                    }
                    state.dirty = true;
                }
                if let MasterRef::Colonist(cid) = who {
                    if let Some(c) = camp.colonists.iter_mut().find(|c| c.id.0 == cid) {
                        let traits = c.traits.clone();
                        c.thoughts.add(&core_bond::BONDED_MASTER, now, &traits);
                        state.dirty = true;
                    }
                }
            }
        });
    }
    true
}

/// Probe for `reentry_tests`: confirms bond helpers touch no state lock.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = super::tame::snapshot_settings();
    let _ = super::table::get(id);
}
