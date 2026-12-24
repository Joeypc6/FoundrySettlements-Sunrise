//! #218: the saved bodies of raid units and faction colony NPCs (`core::raider_body`): their wounds, bleeding, lying pose and limp.
//! [`KNOWN`] is never held across a host call.

use super::raid_damage::{self, BodyBlow};
use crate::core::body::{Body, Rng, standing_height};
use crate::core::body_armour::{ArmourOutcome, HitReport, colonist_aim, npc_aim};
use crate::core::downed_fate::BLEED_OUT;
use crate::core::operations::part_line;
use crate::core::raider_body::{Strike, Wounds};
use crate::core::surgery::PartRef;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const ATTACHMENT: &str = "foundry_settlements:raider_body";
/// Ticks between two bleeding passes of a hurt unit.
const STEP: u64 = 100;

static SAVED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
const CODEC: AttachmentCodec<Compound> = AttachmentCodec {
    encode: |c, _| Ok(Some(c.clone())),
    decode: |c, _| Ok(c.clone()),
};

/// What a loaded unit's saved body last said.
#[derive(Clone, Default)]
struct Cached {
    hurt: bool,
    down: bool,
    shown: Shown,
}

/// What its body looks like, as the colonists' looks carry it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shown {
    /// As `citizens::encode_limp` puts it.
    pub limp: u8,
    /// As `wound_wire::encode_body` puts them.
    pub wounds: Vec<u16>,
    /// As `citizens::encode_bleed` puts it.
    pub bleed: u8,
}

pub(super) fn shown_of(body: &Body) -> Shown {
    Shown {
        limp: super::citizens::encode_limp(body),
        wounds: super::wound_wire::encode_body(body),
        bleed: super::citizens::encode_bleed(body),
    }
}

/// By entity id, once the saved body was read.
static KNOWN: Mutex<BTreeMap<u32, Cached>> = Mutex::new(BTreeMap::new());

pub fn register(r: &mut dyn Registrar) {
    if let Ok(key) = r.register_attachment_type(
        AttachmentDescriptor::new(ATTACHMENT, Compound::new).serialize(CODEC),
    ) {
        let _ = SAVED.set(key);
    }
}

fn known(id: u32) -> Option<Cached> {
    KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .cloned()
}

fn remember(id: u32, wounds: Option<&Wounds>) -> Cached {
    let cached = wounds.map_or_else(Cached::default, |w| Cached {
        hurt: true,
        down: w.is_down(),
        shown: shown_of(&w.body),
    });
    KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, cached.clone());
    cached
}

/// How the unit's wounds show.
pub(super) fn shown(id: u32) -> Shown {
    known(id).map(|k| k.shown).unwrap_or_default()
}

/// The entity left: its saved body stays with it.
pub fn forget(id: u32) {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

/// The server stopped: entity ids start again.
pub fn reset() {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn read(host: &mut dyn ServerHost, entity: EntityRef) -> Option<Wounds> {
    let data = SAVED
        .get()?
        .get_existing(host, Holder::Entity(entity.id().get()), |v| v.cloned())
        .ok()??;
    let Some(Tag::ByteArray(bytes)) = data.get(&JavaString::from("json")) else {
        return None;
    };
    ::serde_json::from_slice(bytes)
        .map_err(|e| log::error!("a raider's saved body can't be read: {e}"))
        .ok()
}

fn write(host: &mut dyn ServerHost, entity: EntityRef, wounds: &Wounds) {
    let Some(saved) = SAVED.get() else { return };
    let Ok(bytes) = ::serde_json::to_vec(wounds) else {
        return;
    };
    let mut out = Compound::new();
    out.insert(JavaString::from("json"), Tag::ByteArray(bytes));
    if let Err(e) = saved.set(host, Holder::Entity(entity.id().get()), out) {
        log::warn!("foundry: a raider's body not saved: {e:?}");
    }
}

fn next_rng() -> Rng {
    static ROLLS: AtomicU64 = AtomicU64::new(1);
    Rng::new(
        ROLLS
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x8CB9_2BA7_2F3D_8DD7),
    )
}

/// Whether the unit's body keeps it from standing.
pub fn is_down(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let id = entity.id().get();
    if let Some(cached) = known(id) {
        return cached.down;
    }
    let wounds = read(host, entity);
    remember(id, wounds.as_ref()).down
}

/// The aim skill of the NPC attacker `by`; None for a player.
fn aim_of(host: &mut dyn ServerHost, by: u32) -> Option<u32> {
    let attacker = host.entity(by)?;
    match super::kind_of(&*host, attacker).as_str() {
        "minecraft:player" => None,
        super::COLONIST => {
            let uuid = attacker.uuid(host)?;
            super::state::try_with_state(|s| colonist_aim(&s.camps, uuid)).flatten()
        }
        kind => Some(npc_aim(kind)),
    }
}

/// Whether entities of `kind` with this id carry such a body.
fn has_body(kind: &str, id: u32) -> bool {
    raid_damage::is_raider(kind) || kind == super::COLONIST && super::faction_npcs::colony_npc(id)
}

/// Faction colony NPCs with wounds that show.
pub(super) fn wounded_npcs() -> Vec<(u32, Shown)> {
    let wounded: Vec<(u32, Shown)> = KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(_, c)| c.shown != Shown::default())
        .map(|(&id, c)| (id, c.shown.clone()))
        .collect();
    wounded
        .into_iter()
        .filter(|&(id, _)| super::faction_npcs::colony_npc(id))
        .collect()
}

/// Puts the hits captured for `id` on its body.
pub fn hurt(host: &mut dyn ServerHost, id: u32) {
    let hits = raid_damage::take_body_hits(&*host, id);
    if hits.is_empty() {
        return;
    }
    let Some(entity) = host.entity(id) else {
        return;
    };
    let Some(max) = host.living(entity).and_then(|l| l.max_health(&*host)) else {
        return;
    };
    let was_down = is_down(host, entity);
    let worn = raid_damage::worn_pieces(id);
    let mut wounds = read(host, entity).unwrap_or_default();
    for BodyBlow {
        by,
        ray,
        armour,
        hit,
    } in hits
    {
        let height = (by > 0).then_some(by).and_then(|by| {
            let attacker = host.entity(by)?.bounding_box(&*host)?;
            standing_height(attacker, entity.bounding_box(&*host)?)
        });
        let aim = if by > 0 && ray.is_none() {
            aim_of(host, by)
        } else {
            None
        };
        let blow = Strike {
            amount: hit.amount,
            kind: hit.kind,
            height,
            ray,
            aim,
        };
        let report = match wounds.strike(&mut next_rng(), max, blow, worn.as_ref()) {
            Some(report) => Some(HitReport { armour, ..report }),
            // A deflected blow wounds nothing; where it touched is still told.
            None => ray.filter(|_| armour == ArmourOutcome::Deflect).map(|ray| {
                let part = part_line(PartRef {
                    kind: ray.part.kind,
                    side: ray.part.side,
                    index: 0,
                });
                HitReport {
                    part,
                    organ: None,
                    damage: hit.kind,
                    armour,
                    lost: 0.0,
                }
            }),
        };
        if let Some(report) = report {
            super::hitscan::debug::report(host, &report);
        }
    }
    settle(host, entity, &mut wounds, was_down);
}

/// Saves the body; outside a running raid it also lays the unit down and lets it die of a fatal wound.
/// In a raid `raid_fate` does both.
fn settle(host: &mut dyn ServerHost, entity: EntityRef, wounds: &mut Wounds, was_down: bool) {
    let id = entity.id().get();
    let down = wounds.is_down();
    let mut bled_out = false;
    if !raid_damage::in_fight(id) {
        let now = entity
            .level(&*host)
            .and_then(|l| l.game_time(&*host))
            .unwrap_or(0)
            .max(0) as u64;
        if wounds.body.death().is_some() {
            bled_out = now
                >= wounds
                    .mortal_since
                    .get_or_insert(now)
                    .saturating_add(BLEED_OUT);
        }
        if down || was_down {
            raid_damage::pose(host, entity, down);
        }
    }
    write(host, entity, wounds);
    remember(id, Some(wounds));
    if bled_out {
        let _ = entity.kill(host);
    }
}

/// `entity_tick_post`: a hurt raid unit bleeds and heals.
pub fn ticked(host: &mut HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let host: &mut dyn ServerHost = *host;
    if !raid_damage::is_raider(event.kind) && event.kind != super::COLONIST {
        return;
    }
    let id = event.entity;
    let Some(level) = host.level(event.dimension) else {
        return;
    };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    if now.wrapping_add(u64::from(id)) % STEP != 0 {
        return;
    }
    if !has_body(event.kind, id) {
        return;
    }
    let cached = known(id);
    if cached.as_ref().is_some_and(|k| !k.hurt) {
        return;
    }
    let Some(entity) = host.entity(id) else {
        return;
    };
    let Some(mut wounds) = read(host, entity) else {
        remember(id, None);
        return;
    };
    let was_down = cached.is_some_and(|k| k.down);
    if !wounds.body.is_unhurt() {
        wounds.pass(&mut next_rng(), STEP);
    }
    settle(host, entity, &mut wounds, was_down);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::body::{Damage, Kind, Side};
    use crate::engine::wound_wire::{VisiblePart, WireKind, WoundWire};

    #[test]
    fn a_units_wounds_bleeding_and_limp_are_shown() {
        let mut wounds = Wounds::default();
        assert_eq!(shown_of(&wounds.body), Shown::default());
        let arm = wounds.body.find(Kind::Arm, Side::Left).unwrap();
        wounds.body.hurt(arm, 5.0, Damage::Cut);
        let shown = shown_of(&wounds.body);
        let wire = WoundWire::decode(shown.wounds[0]).unwrap();
        assert_eq!((wire.part, wire.kind), (VisiblePart::LeftArm, WireKind::Bleeding));
        assert!(shown.bleed > 0 && shown.limp == 0);
        let leg = wounds.body.find(Kind::Leg, Side::Right).unwrap();
        wounds.body.hurt(leg, 15.0, Damage::Stab);
        assert!(shown_of(&wounds.body).limp != 0);
    }
}
