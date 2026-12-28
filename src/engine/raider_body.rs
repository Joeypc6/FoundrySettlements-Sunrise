//! #218: the saved bodies of raid units and faction colony NPCs (`core::raider_body`): their wounds, bleeding, lying pose and limp.
//! [`KNOWN`] is never held across a host call.

use super::raid_damage::{self, BodyBlow};
use crate::core::Slot;
use crate::core::body::{Body, Kind, Rng, Side, standing_height};
use crate::core::body_armour::{ArmourOutcome, HitReport, colonist_aim, npc_aim};
use crate::core::downed_fate::BLEED_OUT;
use crate::core::hand_use::{self, Requirement, working_hands};
use crate::core::lights::TORCH_ITEM;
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
    handless: bool,
    lame_hand: bool,
    shown: Shown,
    lost: Vec<(Kind, Side)>,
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
    /// As `citizens::limbs_of` puts them: what is missing or fitted.
    pub limbs: Vec<u8>,
}

pub(super) fn shown_of(body: &Body) -> Shown {
    Shown {
        limp: super::citizens::encode_limp(body),
        wounds: super::wound_wire::encode_body(body),
        bleed: super::citizens::encode_bleed(body),
        limbs: super::citizens::limbs_of(body),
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

/// The configured working-hand threshold; the default one while the state is held.
fn hand_threshold() -> f32 {
    super::state::try_with_state(|s| hand_use::threshold(&s.rules)).unwrap_or(hand_use::MIN_HAND_EFFICIENCY)
}

fn remember(id: u32, wounds: Option<&Wounds>) -> Cached {
    let cached = wounds.map_or_else(Cached::default, |w| {
        let hands = working_hands(&w.body, hand_threshold());
        Cached {
            hurt: true,
            down: w.is_down(),
            shown: shown_of(&w.body),
            lost: crate::core::hitboxes::lost_parts(&w.body),
            handless: !hands.supports(Requirement::Single),
            lame_hand: !hands.supports(Requirement::TwoHanded),
        }
    });
    KNOWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, cached.clone());
    cached
}

/// The parts the unit has lost, as far as its body is known.
pub(crate) fn lost(id: u32) -> Vec<(Kind, Side)> {
    known(id).map(|k| k.lost).unwrap_or_default()
}

/// How the unit's wounds show.
pub(super) fn shown(id: u32) -> Shown {
    known(id).map(|k| k.shown).unwrap_or_default()
}

/// #582: whether both hands of the unit work, as far as its body is known.
pub(super) fn both_hands(id: u32) -> bool {
    !known(id).is_some_and(|k| k.lame_hand)
}

/// #582: a unit with no working hand lands no melee blow.
pub fn handless_blow(damage_type: &str, causing: i32, direct: i32) -> bool {
    crate::core::short(damage_type) == "mob_attack"
        && causing == direct
        && u32::try_from(causing).ok().and_then(known).is_some_and(|k| k.handless)
}

fn two_handed(host: &dyn Host, stack: &ItemStack, id: &str) -> bool {
    let tagged = |tag: &str| {
        Identifier::parse(tag)
            .ok()
            .and_then(|t| host.tags().key(&t))
            .and_then(|k| host.tags().is_in_tag(stack.item(), k.typed::<ItemKey>()))
            == Some(true)
    };
    super::weapon_profiles::resolved_equipment_stats(id).is_some_and(|(p, _)| p.warmup_ticks.is_some())
        || tagged(crate::core::ranged::WEAPONS)
        || tagged(crate::core::ranged::CROSSBOWS)
}

/// #582: what the unit's hands can no longer hold drops at its feet; it has no inventory.
fn disarm(host: &mut dyn ServerHost, entity: EntityRef, wounds: &Wounds) {
    let threshold = hand_threshold();
    if working_hands(&wounds.body, threshold).supports(Requirement::TwoHanded) {
        return;
    }
    for (slot, core_slot) in [(EquipmentSlot::MainHand, Slot::MainHand), (EquipmentSlot::OffHand, Slot::OffHand)] {
        let Some(living) = host.living(entity) else { return };
        let Some(held) = living.with_equipment(&*host, slot, |v| v.project()).flatten() else { continue };
        let Some(item) = held.item().id(&*host).map(str::to_owned) else { continue };
        // Torches and breachers' pickaxes are conjured (`raider_offhand`), so they are never loot.
        if (core_slot == Slot::OffHand && (item == TORCH_ITEM || item == crate::core::raid_sappers::TOOL))
            || wounds.may_hold(core_slot, two_handed(&*host, &held, &item), threshold)
        {
            continue;
        }
        let Some(at) = entity.position(&*host) else { return };
        let Some(level) = entity.level(&*host) else { return };
        let place = ItemPlace::Equipment { entity: entity.id().get(), slot };
        let resource = ItemResource::of(&held);
        let count = held.count();
        let taken = host.transaction(|host, tx| match place.extract(host, tx, &resource, count) {
            Ok(n) if n == count => Ok(()),
            _ => Err(()),
        });
        if taken.is_err() {
            continue;
        }
        if !matches!(level.spawn_item(host, at[0], at[1] + 0.5, at[2], held.clone(), 10), Ok(Some(_))) {
            let _ = living.set_equipment(host, slot, Some(held));
        }
        // Or it would only pick the weapon up again.
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_can_pick_up_loot(host, false);
        }
    }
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

/// The aim skill of the NPC attacker `by`, or of the colonist `hand` it struck for; None for a player.
fn aim_of(host: &mut dyn ServerHost, by: u32, hand: Option<u128>) -> Option<u32> {
    if let Some(uuid) = hand {
        return super::state::try_with_state(|s| colonist_aim(&s.camps, uuid)).flatten();
    }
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
    raid_damage::is_flesh(kind) || kind == super::COLONIST && super::faction_npcs::colony_npc(id)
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
        hand,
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
            aim_of(host, by, hand)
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
    disarm(host, entity, wounds);
    if bled_out {
        let _ = entity.kill(host);
    }
}

/// GEAR: a stun rod's arc burns the unit's brain a little.
pub(super) fn burn_brain(host: &mut dyn ServerHost, entity: EntityRef) {
    if !has_body(&super::kind_of(&*host, entity), entity.id().get()) {
        return;
    }
    let was_down = is_down(host, entity);
    let mut wounds = read(host, entity).unwrap_or_default();
    wounds.burn_brain();
    settle(host, entity, &mut wounds, was_down);
}

/// `entity_tick_post`: a hurt raid unit bleeds and heals.
pub fn ticked(host: &mut HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let host: &mut dyn ServerHost = *host;
    if !raid_damage::is_flesh(event.kind) && event.kind != super::COLONIST {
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
    use crate::core::body::{Damage, Kind, Side, State};
    use crate::engine::wound_wire::{VisiblePart, WireKind, WoundWire};

    #[test]
    fn only_a_unit_with_no_working_hand_loses_its_melee_blow() {
        let id = 0x5820;
        let mut wounds = Wounds::new();
        let left = wounds.body.find(Kind::Arm, Side::Left).unwrap();
        wounds.body.force_state(left, State::Missing);
        remember(id, Some(&wounds));
        assert!(!both_hands(id));
        assert!(!handless_blow("minecraft:mob_attack", id as i32, id as i32));
        let right = wounds.body.find(Kind::Arm, Side::Right).unwrap();
        wounds.body.force_state(right, State::Missing);
        remember(id, Some(&wounds));
        assert!(handless_blow("minecraft:mob_attack", id as i32, id as i32));
        assert!(!handless_blow("minecraft:arrow", id as i32, id as i32 + 1), "a loosed arrow still hits");
        forget(id);
        assert!(!handless_blow("minecraft:mob_attack", id as i32, id as i32) && both_hands(id));
    }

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
        // A leg that is gone is sent, so that a resident is not drawn with it.
        wounds.body.force_state(leg, State::Missing);
        let sig = crate::core::body_look::decode(&shown_of(&wounds.body).limbs);
        let dims = crate::core::body_look::dims(&sig);
        assert_eq!(dims.leg[0], crate::core::body_look::Len::Hidden, "the right leg");
        assert_ne!(dims.leg[1], crate::core::body_look::Len::Hidden, "the left leg stays");
    }
}
