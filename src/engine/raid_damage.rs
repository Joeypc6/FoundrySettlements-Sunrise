//! RAIDS R4: raider damage rules, death, drops and the downed state, on the engine's side. The damage and
//! drop hooks decide at once and never ask for the colony state: [`FIGHT`], [`WORN`], [`WEAR`] and [`KINDS`]
//! are their own, never held across a host call.

use crate::core::body_armour::{Armour, ArmourOutcome, PartWear, raider_roll};
use crate::core::downed_fate::{HIT_WINDOW, HitCtx};
use crate::core::hitboxes::HitRay;
use crate::core::raid_fate;
use crate::core::raiders::innate_reduction;
use crate::core::raids::{self, Note};
use crate::core::body::{Damage, HitKind, Rng};
use crate::core::{Hit, Vec3};
use mod_api::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

/// What the surroundings may do to a raider of a running raid.
#[derive(Clone, Copy)]
struct Env {
    walking: bool,
    floor: f32,
    last: Option<u64>,
}

#[derive(Clone)]
enum CapturedHit {
    Resolved(HitCtx),
    Raw { source: String, weapon: Option<ItemKey>, enchanted: bool, amount: f32, by_kind: Option<EntityTypeKey>, tamed: bool, struck_as: Option<String> },
}

/// By entity id.
static FIGHT: Mutex<BTreeMap<u32, Env>> = Mutex::new(BTreeMap::new());
static RECENT_HITS: Mutex<BTreeMap<u32, Vec<CapturedHit>>> = Mutex::new(BTreeMap::new());
/// A hit waiting to wound a raid unit's body.
struct Queued {
    victim: u32,
    by: u32,
    /// The colonist who struck through the crew's stand-in player, taken as the blow landed.
    hand: Option<u128>,
    ray: Option<HitRay>,
    armour: ArmourOutcome,
    /// The armour turned a sharp blow blunt.
    blunted: bool,
    hit: CapturedHit,
}
static BODY_HITS: Mutex<Vec<Queued>> = Mutex::new(Vec::new());
/// What each unit's last armour roll came to and whether it turned the blow blunt, by entity id, until its damage
/// is applied.
static ROLLED: Mutex<BTreeMap<u32, (ArmourOutcome, bool)>> = Mutex::new(BTreeMap::new());
const FIGHT_CAP: usize = 512;

/// What a raider really wears and its own armour stat, kept because the damage hooks cannot read either.
#[derive(Clone)]
struct Worn {
    pieces: Armour,
    innate: f32,
}

/// By entity id.
static WORN: Mutex<BTreeMap<u32, Worn>> = Mutex::new(BTreeMap::new());
/// Wear the hits owe, by entity id: the tick writes equipment, a hit cannot.
static WEAR: Mutex<Vec<(u32, PartWear)>> = Mutex::new(Vec::new());
/// Entity type names by key: a hit only lends its attacker's key.
static KINDS: LazyLock<Mutex<HashMap<EntityTypeKey, String>>> = LazyLock::new(Default::default);

/// Damage that no rule may stop (`/kill` and the void).
const ABSOLUTE: [&str; 2] = ["generic_kill", "out_of_world"];

pub(super) fn raid_unit(id: u32) -> bool {
    super::raiders::loaded().contains(&id) || FIGHT.lock().is_ok_and(|f| f.contains_key(&id))
}

/// What the surroundings' hit of `damage` comes to now; None: nothing at all.
fn weather(env: &mut Env, now: u64, damage: f32, health: f32, max: f32) -> Option<f32> {
    if !env.walking || env.last.is_some_and(|last| now >= last && now < last + raid_fate::ENV_EVERY) {
        return None;
    }
    let dealt = raid_fate::env_hit(damage, health, max, env.floor);
    (dealt > 0.0).then(|| {
        env.last = Some(now);
        dealt
    })
}

/// `living_incoming_damage` of a raider: no friendly fire, harder player hits, a floor under the surroundings.
pub fn incoming(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let causing = u32::try_from(event.source.causing).ok().filter(|&c| c > 0);
    let wild = |id| super::gear::frenzied(id);
    if causing.is_some_and(|c| raid_unit(c) && !wild(c)) && !u32::try_from(event.entity).is_ok_and(wild) {
        return Flow::Cancel;
    }
    let damage = event.container.new_damage();
    // The crew's fake player is a colonist's hand, which hits as it is.
    let player = matches!(level.causing().and_then(|c| c.holder()), Some(Holder::Player(uuid)) if uuid != super::FAKE_UUID);
    if let (true, Some(attacker)) = (player, causing) {
        static HITS: AtomicU64 = AtomicU64::new(1);
        let roll = HITS.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
        if let Some(amount) = raid_fate::thorns(damage, roll) {
            super::raid_world::note(Note::Thorns { attacker, amount });
        }
        if let Some(max) = level.victim().and_then(|v| v.max_health()) {
            let _ = event.container.set_new_damage(raid_fate::player_hit(damage, max));
        }
        return Flow::Continue;
    }
    if causing.is_some() || event.source.direct > 0 || ABSOLUTE.contains(&crate::core::short(event.source.damage_type)) {
        return Flow::Continue;
    }
    let Some((health, max)) = level.victim().and_then(|v| Some((v.health()?, v.max_health()?))) else { return Flow::Continue };
    let Some(dealt) = surroundings(event.entity, damage, health, max) else { return Flow::Continue };
    match dealt {
        Some(dealt) => {
            let _ = event.container.set_new_damage(dealt);
            Flow::Continue
        }
        None => Flow::Cancel,
    }
}

/// [`weather`] by the world's clock; None: not a unit of a running raid.
fn surroundings(entity: i32, damage: f32, health: f32, max: f32) -> Option<Option<f32>> {
    let now = super::damage::now();
    let mut fight = FIGHT.lock().ok()?;
    let env = u32::try_from(entity).ok().and_then(|id| fight.get_mut(&id))?;
    Some(weather(env, now, damage, health, max))
}

fn push_hit(entity: u32, hit: CapturedHit) {
    if let Ok(mut recent) = RECENT_HITS.lock() {
        if recent.len() >= FIGHT_CAP && !recent.contains_key(&entity) {
            recent.clear();
        }
        let list = recent.entry(entity).or_default();
        list.push(hit);
        if list.len() > HIT_WINDOW {
            list.remove(0);
        }
    }
}

/// The units whose armour is rolled; a tier's vanilla extras keep vanilla's.
pub fn is_raider(kind: &str) -> bool {
    raids::raider(kind).is_some() || kind == crate::core::turned::ENTITY
}

/// Raiders of flesh, whose wounds are kept part by part; a construct has none.
pub fn is_flesh(kind: &str) -> bool {
    is_raider(kind) && !crate::core::mobs::constructs::is_construct(kind)
}

/// The name behind an entity type key a hook only lends.
pub(super) fn kind_name(key: EntityTypeKey) -> Option<String> {
    KINDS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned()
}

/// `entity_join_level`: remembers the name behind the entity's type key.
pub fn note_kind(host: &dyn Host, entity: EntityRef, kind: &str) {
    if let Some(key) = entity.kind(host) {
        KINDS.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_insert_with(|| kind.to_owned());
    }
}

/// `living_equipment_change`: keeps what each raider wears for its damage hooks.
pub fn equipment_changed(host: &dyn ServerHost, living: LivingRef) {
    if !is_raider(&super::kind_of(host, living.entity())) {
        return;
    }
    let innate = living.attribute_base(host, "minecraft:armor").unwrap_or(0.0) as f32;
    remember(living.id().get(), Worn { pieces: super::armour_data::worn_pieces(host, living), innate });
}

fn remember(entity: u32, worn: Worn) {
    let mut all = WORN.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() >= FIGHT_CAP && !all.contains_key(&entity) {
        all.pop_first();
    }
    all.insert(entity, worn);
}

fn worn(entity: i32) -> Option<Worn> {
    let id = u32::try_from(entity).ok()?;
    WORN.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
}

/// The armour hooks' own bookkeeping, as the re-entrancy test runs it with the state held.
#[cfg(test)]
pub(crate) fn armour_probe(entity: u32) {
    remember(entity, Worn { pieces: crate::core::armour_data::ArmourRegistry::shipped().get("minecraft:iron_chestplate").into_iter().collect(), innate: 2.0 });
    let worn = worn(entity as i32).expect("remembered");
    let hit = Hit { raw: 4.0, fin: 4.0, source: "minecraft:mob_attack".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
    land(entity, &worn, &mut next_rng(), &hit);
    let _ = take_wear(entity);
    forget(entity);
    assert!(self::worn(entity as i32).is_none());
}

/// The armour pieces a unit was last seen in.
pub(super) fn worn_pieces(entity: u32) -> Option<Armour> {
    worn(entity as i32).map(|w| w.pieces)
}

/// The raider left the level.
pub fn forget(entity: u32) {
    super::raider_body::forget(entity);
    super::gear::forget(entity);
    BODY_HITS.lock().unwrap_or_else(|e| e.into_inner()).retain(|q| q.victim != entity);
    ROLLED.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
    WORN.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
    WEAR.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != entity);
}

/// Vanilla's armour keeps only the raider's own stat ([`armour_roll`] does the pieces); one not seen dressed keeps it all.
pub fn replace_worn_armour(level: &dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) {
    let Some(worn) = worn(event.entity).filter(|_| is_raider(event.kind)) else { return };
    let value = |id: &str| level.victim().and_then(|v| v.attribute_value(id)).unwrap_or(0.0) as f32;
    let (total, toughness) = (value("minecraft:armor"), value("minecraft:armor_toughness"));
    event.container.add_reduction_modifier(Reduction::Armor, move |live, vanilla| innate_reduction(vanilla, live.new_damage(), worn.innate, total, toughness));
}

/// `living_damage_pre` of a raider: the colonists' armour roll on what vanilla left.
pub fn armour_roll(level: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
    let blow = event.container.new_damage();
    let Some(worn) = worn(event.entity).filter(|w| is_raider(event.kind) && !w.pieces.is_empty() && blow > 0.0) else { return };
    let causing = level.causing();
    let player = matches!(causing.and_then(|c| c.holder()), Some(Holder::Player(uuid)) if uuid != super::FAKE_UUID);
    let attacker = if player {
        Some("minecraft:player".to_owned())
    } else {
        causing.and_then(|c| c.kind()).and_then(kind_name)
    };
    let weapon = causing
        .and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten())
        .and_then(|s| level.item_id_of(s.item()).map(str::to_owned));
    let struck_as = super::weapon_profiles::struck_as(event.entity, event.source);
    let hit = Hit { raw: event.container.original(), fin: blow, source: event.source.damage_type.to_owned(), weapon, attacker, part: None, ray: None, height: None, aim: None, from: None, struck_as };
    let (through, blunted) = land(event.entity as u32, &worn, &mut next_rng(), &hit);
    let outcome = if through <= 0.0 { ArmourOutcome::Deflect } else if through < blow { ArmourOutcome::Reduce } else { ArmourOutcome::Penetrate };
    let mut rolled = ROLLED.lock().unwrap_or_else(|e| e.into_inner());
    if rolled.len() >= FIGHT_CAP {
        rolled.clear();
    }
    rolled.insert(event.entity as u32, (outcome, blunted));
    drop(rolled);
    if through < blow {
        let _ = event.container.set_new_damage(through);
    }
}

fn next_rng() -> Rng {
    static ROLLS: AtomicU64 = AtomicU64::new(1);
    Rng::new(ROLLS.fetch_add(1, Ordering::Relaxed).wrapping_mul(0xD1B5_4A32_D192_ED03))
}

/// Rolls `hit` against what the raider wears and queues the struck piece's wear; what gets through, and whether blunted.
fn land(entity: u32, worn: &Worn, rng: &mut Rng, hit: &Hit) -> (f32, bool) {
    let (kind, penetration) = (super::damage_types::classify(hit), super::weapon_profiles::hit_penetration(hit));
    let (through, wear, blunted) = raider_roll(rng, &worn.pieces, &hit.source, kind, hit.fin, penetration);
    if let Some(wear) = wear.filter(|w| worn.pieces.iter().any(|p| p.coverage.covers_body_part(w.kind))) {
        let mut queue = WEAR.lock().unwrap_or_else(|e| e.into_inner());
        if queue.len() < FIGHT_CAP {
            queue.push((entity, wear));
        }
    }
    (through, blunted)
}

fn take_wear(entity: u32) -> Vec<PartWear> {
    let mut queue = WEAR.lock().unwrap_or_else(|e| e.into_inner());
    let (owed, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *queue).into_iter().partition(|(id, _)| *id == entity);
    *queue = rest;
    owed.into_iter().map(|(_, wear)| wear).collect()
}

/// Wears a hurt raider's gear as a colonist's wears.
fn wear_gear(host: &mut dyn ServerHost, entity: u32) {
    let owed = take_wear(entity);
    if owed.is_empty() {
        return;
    }
    let Some(entity) = host.entity(entity) else { return };
    let Some(level) = entity.level(&*host) else { return };
    let Some(living) = host.living(entity) else { return };
    for wear in owed {
        super::armour_data::wear_struck(host, level, living, wear.kind, wear.damage);
    }
    equipment_changed(&*host, living);
}

/// `living_damage_post` of a raider: captures weapon info immediately without locking colony state.
pub fn damage_post(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>) {
    let by = u32::try_from(event.source.causing).ok().filter(|&c| c > 0);
    let amount = event.container.new_damage();
    let ray = u32::try_from(event.entity).ok().and_then(|id| super::hitscan::take_ray(id, event.source));
    let victim = event.entity as u32;
    if let Some(attacker) = by {
        if !raid_unit(attacker) {
            if crate::core::mobs::constructs::is_construct(event.kind) {
                super::mobs::constructs::provoke(victim, attacker);
            }
            let hit = capture(level, event, amount);
            if is_flesh(event.kind) {
                queue(victim, attacker, super::hand_of(level), ray, hit.clone());
            }
            push_hit(victim, hit);
        }
    } else if is_flesh(event.kind) {
        queue(victim, 0, None, ray, capture(level, event, amount));
    }
    super::raid_world::note(Note::Hurt { entity: event.entity as u32, amount, by });
}

/// `living_damage_post` of a faction's colony NPC, which is no raid unit: only its body takes the blow.
pub fn npc_damage_post(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>, ray: Option<HitRay>) {
    let by = u32::try_from(event.source.causing).ok().filter(|&c| c > 0);
    let victim = event.entity as u32;
    let amount = event.container.new_damage();
    queue(victim, by.unwrap_or(0), super::hand_of(level), ray, capture(level, event, amount));
    super::raid_world::note(Note::Hurt { entity: victim, amount, by });
}

/// Queues a blow on a unit's body with what its armour roll came to; `by` 0 is harm from the world.
fn queue(victim: u32, by: u32, hand: Option<u128>, ray: Option<HitRay>, hit: CapturedHit) {
    let (armour, blunted) = ROLLED.lock().unwrap_or_else(|e| e.into_inner()).remove(&victim).unwrap_or((ArmourOutcome::Penetrate, false));
    let mut queue = BODY_HITS.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() < FIGHT_CAP {
        queue.push(Queued { victim, by, hand, ray, armour, blunted, hit });
    }
}

/// Harm from the world wounds a part only when its type makes a wound: not drowning, starving or a kill.
fn wounds_a_part(cap: &CapturedHit) -> bool {
    let CapturedHit::Raw { source, .. } = cap else { return true };
    let hit = Hit { raw: 1.0, fin: 1.0, source: source.clone(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None };
    matches!(super::damage_types::classify(&hit), HitKind::Wound(_) | HitKind::Profiled(_))
}

/// A blow as the hook sees it, to name its wound on the tick.
fn capture(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>, amount: f32) -> CapturedHit {
    let causing = level.causing();
    let by_kind = causing.as_ref().and_then(|c| c.kind());
    let stack = causing.and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten());
    let weapon = stack.as_ref().map(|s| s.item());
    let enchanted = stack.as_ref().is_some_and(|s| ComponentId::new("minecraft:enchantments").and_then(|c| ItemResource::of(s).component(&c)).is_some());
    let tamed = u32::try_from(event.source.causing).is_ok_and(tamed);
    CapturedHit::Raw { source: event.source.damage_type.to_owned(), weapon, enchanted, amount, by_kind, tamed, struck_as: super::weapon_profiles::struck_as(event.entity, event.source) }
}

/// Records a captured hit for `entity` and queues the raid hurt note.
pub fn damaged(entity: u32, amount: f32, by: Option<u32>, hit: Option<HitCtx>) {
    if let Some(hit) = hit {
        push_hit(entity, CapturedHit::Resolved(hit));
    }
    super::raid_world::note(Note::Hurt { entity, amount, by });
}

fn take_raw_hits(id: u32) -> Vec<CapturedHit> {
    RECENT_HITS.lock().ok().and_then(|mut recent| recent.remove(&id)).unwrap_or_default()
}

pub fn take_hits(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Vec<HitCtx> {
    let Some(entity) = find(host, level, uuid) else { return Vec::new() };
    take_raw_hits(entity.id().get()).into_iter().filter_map(|cap| resolve(host, cap)).collect()
}

/// A hit on a raid unit's body, ready to wound it.
pub(super) struct BodyBlow {
    pub by: u32,
    pub hand: Option<u128>,
    pub ray: Option<HitRay>,
    pub armour: ArmourOutcome,
    pub hit: HitCtx,
}

/// The hits waiting for the body of entity `id`.
pub(super) fn take_body_hits(host: &dyn ServerHost, id: u32) -> Vec<BodyBlow> {
    let owed: Vec<Queued> = {
        let mut queue = BODY_HITS.lock().unwrap_or_else(|e| e.into_inner());
        let (owed, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *queue).into_iter().partition(|q| q.victim == id);
        *queue = rest;
        owed
    };
    owed.into_iter().filter(|q| q.by > 0 || wounds_a_part(&q.hit)).filter_map(|q| Some(BodyBlow { by: q.by, hand: q.hand, ray: q.ray, armour: q.armour, hit: turned(resolve(host, q.hit)?, q.blunted) })).collect()
}

/// A sharp blow that armour halved bruises, as on a colonist.
fn turned(hit: HitCtx, blunted: bool) -> HitCtx {
    if blunted { HitCtx { kind: Damage::Blunt, ..hit } } else { hit }
}

/// The wound a hit makes.
fn wound_of(hit: &Hit) -> Damage {
    match super::damage_types::classify(hit) {
        HitKind::Wound(damage) => damage,
        HitKind::Profiled(profile) => profile.injury,
        HitKind::Diffuse | HitKind::Instant => Damage::Blunt,
    }
}

/// Whether the animal table has this entity as tamed. Takes no state lock.
fn tamed(id: u32) -> bool {
    super::animals::table::get(id).tamed
}

/// [`crate::core::raiders::unit_of`] for an entity as it is now.
pub fn unit_of(kind: &str, id: u32) -> Option<&'static str> {
    crate::core::raiders::unit_of(kind, tamed(id))
}

/// A raider's blow on its own side wounds nobody; a tamed ravager's is an animal's blow.
fn raiders_own_blow(attacker: Option<&str>, tamed: bool) -> bool {
    attacker.is_some_and(|k| crate::core::raiders::unit_of(k, tamed).is_some())
}

/// A captured hit with its wound named; None for a raider's own blow.
fn resolve(host: &dyn ServerHost, cap: CapturedHit) -> Option<HitCtx> {
    match cap {
        CapturedHit::Resolved(hit) => Some(hit),
        CapturedHit::Raw { source, weapon, enchanted, amount, by_kind, tamed, struck_as } => {
            let attacker = by_kind.and_then(|k| k.id(host).map(|n| n.as_str().to_owned()));
            if raiders_own_blow(attacker.as_deref(), tamed) {
                return None;
            }
            super::weapon_profiles::note_weapon(host, weapon);
            let weapon = weapon.and_then(|k| k.id(host).map(str::to_owned));
            let hit = Hit { raw: amount, fin: amount, source, weapon, attacker, part: None, ray: None, height: None, aim: None, from: None, struck_as };
            Some(HitCtx { kind: wound_of(&hit), weapon: hit.weapon, amount, enchanted })
        }
    }
}

/// `living_death` of a raider or tier extra: noted for the tick (a kill may come from inside our own tick).
pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    let Some(kind) = unit_of(event.kind, event.entity) else { return };
    if let Ok(mut recent) = RECENT_HITS.lock() {
        recent.remove(&event.entity);
    }
    let Some(entity) = host.entity(event.entity) else { return };
    let Some(uuid) = entity.uuid(host) else { return };
    let at = entity.position(&*host);
    let by = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32).and_then(|e| e.uuid(host))).flatten();
    died(uuid, kind, at, by);
}

pub fn died(uuid: u128, kind: &'static str, at: Option<Vec3>, by: Option<u128>) {
    super::raid_world::note(Note::Died { uuid, kind, at, by });
}

fn loot_table(kind: &str) -> String {
    format!("foundry_settlements:entities/{}", crate::core::short(kind))
}

/// `living_drops` of a raider: the unit's loot table in place of everything the template would drop.
pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    event.drops.clear();
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    let Some(at) = entity.position(&*host) else { return Flow::Continue };
    let (Ok(table), Ok(damage_type)) = (Identifier::parse(&loot_table(event.kind)), Identifier::parse(event.source.damage_type)) else { return Flow::Continue };
    let party = |host: &dyn ServerHost, id: i32| u32::try_from(id).ok().filter(|&i| i > 0).and_then(|i| host.entity(i));
    let causing = party(&*host, event.source.causing);
    let direct = party(&*host, event.source.direct);
    let player = causing.filter(|_| event.recently_hit).and_then(|c| c.uuid(host)).and_then(|u| host.player(u));
    match entity.roll_death_loot(host, Some(&table), LootDamageSource::new(&damage_type, causing, direct), player) {
        Ok(stacks) => event.drops.extend(stacks.into_iter().map(|stack| ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10))),
        Err(e) => log::warn!("foundry: {} was not rolled: {e:?}", loot_table(event.kind)),
    }
    Flow::Continue
}

/// R4's half of a note, with the state free.
pub fn apply(host: &mut dyn ServerHost, note: Note) {
    match note {
        Note::Died { uuid, kind, at, .. } => {
            let now = host.level(super::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            super::raid_world::each_camp(|camp| raid_fate::died(camp, uuid, kind, at, now));
        }
        Note::Captured { uuid } => super::raid_world::each_camp(|camp| raid_fate::captured(camp, uuid)),
        Note::Hurt { entity, .. } => {
            wear_gear(host, entity);
            super::raider_body::hurt(host, entity);
        }
        Note::Joined { .. } => {}
        Note::ShockBurst { .. } | Note::Shocked { .. } | Note::Shell { .. } => super::mobs::constructs::apply(host, &note),
        Note::Thorns { attacker, amount } => {
            if let Some(attacker) = host.entity(attacker) {
                let _ = attacker.hurt(host, "minecraft:thorns", amount, None, None);
            }
        }
    }
}

fn find(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<EntityRef> {
    level.entity_by_uuid(host, EntityUuid(uuid))
}

pub fn health(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<(f32, f32)> {
    let living = host.living(find(host, level, uuid)?)?;
    Some((living.health(host)?, living.max_health(host)?))
}

/// Downed: no AI, no target, lying; or up again.
pub fn down(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, down: bool) {
    if let Some(entity) = find(&*host, level, uuid) {
        pose(host, entity, down);
    }
}

pub(super) fn pose(host: &mut dyn ServerHost, entity: EntityRef, down: bool) {
    if let Some(mob) = host.mob(entity) {
        if down {
            let _ = mob.set_target(host, None);
            let _ = mob.stop(host);
        }
        let _ = mob.set_no_ai(host, down);
    }
    if down {
        super::raider_goals::forget(entity.id().get());
    }
    super::prone::lie(&mut super::prone::Mob { host, entity }, down, false);
}

/// Whether the raid unit's body keeps it from standing.
pub fn body_down(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) -> bool {
    find(&*host, level, uuid).is_some_and(|entity| super::raider_body::is_down(host, entity))
}

/// Whether a running raid rules this unit.
pub(super) fn in_fight(id: u32) -> bool {
    FIGHT.lock().is_ok_and(|f| f.contains_key(&id))
}

pub fn kill(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    if let Some(entity) = find(&*host, level, uuid) {
        let _ = entity.kill(host);
    }
}

pub fn rules(host: &dyn ServerHost, level: LevelRef, uuid: u128, walking: bool, floor: f32) {
    let Some(entity) = level.entity_by_uuid(host, EntityUuid(uuid)) else { return };
    let Ok(mut fight) = FIGHT.lock() else { return };
    if fight.len() >= FIGHT_CAP {
        fight.clear();
    }
    let env = fight.entry(entity.id().get()).or_insert(Env { walking, floor, last: None });
    (env.walking, env.floor) = (walking, floor);
}

pub fn speed(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, ticks: i32) {
    let Some(living) = find(&*host, level, uuid).and_then(|e| host.living(e)) else { return };
    if let Some(key) = host.effect_key("minecraft:speed") {
        let _ = living.add_effect(host, &ActiveEffect::new(key, ticks, 1, false, true, true));
    }
}

pub fn carry(host: &mut dyn ServerHost, level: LevelRef, carrier: u128, ally: u128) -> bool {
    let (Some(carrier), Some(ally)) = (find(&*host, level, carrier), find(&*host, level, ally)) else { return false };
    ally.start_riding(host, carrier, true).is_ok()
}

pub fn dismount(host: &mut dyn ServerHost, level: LevelRef, ally: u128) {
    if let Some(ally) = find(&*host, level, ally) {
        let _ = ally.stop_riding(host);
    }
}

/// The server stopped: entity ids start again.
pub fn reset() {
    if let Ok(mut fight) = FIGHT.lock() {
        fight.clear();
    }
    if let Ok(mut recent) = RECENT_HITS.lock() {
        recent.clear();
    }
    WORN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    WEAR.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BODY_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    ROLLED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    super::weapon_profiles::reset_strikes();
    super::raider_body::reset();
    super::gear::reset();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dressed(items: &[&str], innate: f32) -> Worn {
        let registry = crate::core::armour_data::ArmourRegistry::shipped();
        Worn { pieces: items.iter().map(|id| registry.get(id).unwrap()).collect(), innate }
    }

    fn sword(blow: f32) -> Hit {
        Hit { raw: blow, fin: blow, source: "minecraft:mob_attack".into(), weapon: Some("minecraft:iron_sword".into()), attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None }
    }

    #[test]
    fn a_geared_raider_without_the_stat_is_guarded_by_the_roll_alone() {
        let geared = dressed(&["minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots"], 0.0);
        // Vanilla would take this off for the worn pieces: none of it stays.
        assert_eq!(innate_reduction(6.0, 10.0, geared.innate, 15.0, 0.0), 0.0);
        let mut rng = Rng::new(5);
        let through: Vec<f32> = (0..300).map(|_| land(61_001, &geared, &mut rng, &sword(10.0)).0).collect();
        assert!(through.iter().all(|t| [0.0, 5.0, 10.0].contains(t)), "one layer: deflect, halve or pass");
        assert!([0.0, 5.0, 10.0].iter().all(|t| through.contains(t)));
        let owed = take_wear(61_001);
        assert!(!owed.is_empty() && owed.iter().all(|w| geared.pieces.iter().any(|p| p.coverage.covers_body_part(w.kind))));
        assert!(take_wear(61_001).is_empty(), "owed once");
    }

    #[test]
    fn a_captured_strike_is_armoured_and_wounds_as_one_type() {
        let geared = dressed(&["minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots"], 0.0);
        let damage = super::super::damage_types::snapshot();
        let mut dealt = Vec::new();
        for (id, wound) in [("foundry_settlements:cut", Damage::Cut), ("foundry_settlements:blunt", Damage::Blunt)] {
            let hit = Hit { struck_as: Some(id.into()), ..sword(10.0) };
            let kind = damage.get(id).unwrap().hit_kind();
            let through: Vec<f32> = (0..300).map(|seed| land(61_004, &geared, &mut Rng::new(seed), &hit).0).collect();
            let expected: Vec<f32> = (0..300).map(|seed| raider_roll(&mut Rng::new(seed), &geared.pieces, &hit.source, kind, 10.0, 0.0).0).collect();
            assert_eq!(through, expected, "{id}: the armour phase");
            assert_eq!(wound_of(&hit), wound, "{id}: the wound");
            dealt.push(through);
        }
        assert_ne!(dealt[0], dealt[1], "iron stops a cut and a blunt blow differently");
        let _ = take_wear(61_004);
        let captured = CapturedHit::Raw { source: "minecraft:mob_attack".into(), weapon: None, enchanted: false, amount: 10.0, by_kind: None, tamed: false, struck_as: Some("foundry_settlements:stab".into()) };
        let stab = resolve(&mod_api::testing::FakeHost::new(), captured).unwrap();
        assert_eq!(turned(stab.clone(), false).kind, Damage::Stab);
        assert_eq!(turned(stab, true).kind, Damage::Blunt, "halved by armour");
    }

    #[test]
    fn a_tamed_ravagers_blow_wounds_and_a_raid_ravagers_does_not() {
        let ravager = Some("minecraft:ravager");
        assert!(!raiders_own_blow(ravager, true), "an animal's blow");
        assert!(raiders_own_blow(ravager, false));
        assert!(raiders_own_blow(Some("minecraft:pillager"), true), "only the ravager is a beast");
        assert!(!raiders_own_blow(Some("minecraft:wolf"), false));
    }

    #[test]
    fn a_shieldmaiden_with_the_stat_and_no_gear_keeps_vanillas_reduction() {
        let bare = dressed(&[], 15.0);
        assert_eq!(innate_reduction(4.2, 10.0, bare.innate, 15.0, 0.0), 4.2);
        let mut rng = Rng::new(5);
        assert!((0..100).all(|_| land(61_002, &bare, &mut rng, &sword(5.8)) == (5.8, false)), "nothing is rolled");
        assert!(take_wear(61_002).is_empty());
    }

    #[test]
    fn a_raider_that_left_forgets_its_gear_and_owed_wear() {
        let geared = dressed(&["minecraft:netherite_chestplate"], 0.0);
        remember(61_003, geared.clone());
        let mut rng = Rng::new(9);
        (0..100).for_each(|_| {
            land(61_003, &geared, &mut rng, &sword(10.0));
        });
        forget(61_003);
        assert!(worn(61_003).is_none() && take_wear(61_003).is_empty());
    }

    #[test]
    fn the_surroundings_wait_for_the_march_and_come_at_intervals() {
        let mut env = Env { walking: false, floor: 0.3, last: None };
        assert_eq!(weather(&mut env, 100, 5.0, 20.0, 20.0), None, "camping");
        env.walking = true;
        assert_eq!(weather(&mut env, 100, 5.0, 20.0, 20.0), Some(5.0));
        assert_eq!(weather(&mut env, 129, 5.0, 15.0, 20.0), None, "once in 30 ticks");
        assert_eq!(weather(&mut env, 130, 50.0, 15.0, 20.0), Some(9.0), "never below 30% of 20");
        assert_eq!(weather(&mut env, 200, 5.0, 6.0, 20.0), None);
        assert_eq!(env.last, Some(130), "a hit that deals nothing starts no wait");
    }

    #[test]
    fn a_raider_takes_the_surroundings_again_as_the_clock_goes_on() {
        let _guard = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        FIGHT.lock().unwrap().insert(61_005, Env { walking: true, floor: 0.0, last: None });
        super::super::damage::set_now(9_000);
        assert_eq!(surroundings(61_005, 2.0, 20.0, 20.0), Some(Some(2.0)));
        assert_eq!(surroundings(61_005, 2.0, 18.0, 20.0), Some(None));
        super::super::damage::set_now(9_000 + raid_fate::ENV_EVERY);
        assert_eq!(surroundings(61_005, 2.0, 18.0, 20.0), Some(Some(2.0)));
        assert_eq!(surroundings(61_006, 2.0, 18.0, 20.0), None, "not a raider");
        FIGHT.lock().unwrap().remove(&61_005);
        super::super::damage::set_now(0);
    }

    #[test]
    fn every_raider_has_its_own_loot_table() {
        for (kind, ..) in crate::core::raids::RAIDERS {
            let name = crate::core::short(kind);
            assert_eq!(loot_table(kind), format!("foundry_settlements:entities/{name}"));
            let path = format!("{}/data/foundry_settlements/loot_table/entities/{name}.json", env!("CARGO_MANIFEST_DIR"));
            assert!(std::path::Path::new(&path).is_file(), "{path}");
        }
    }

    #[test]
    fn captured_hits_keep_weapon_and_cap_to_window() {
        let id = 42_001;
        let _ = take_raw_hits(id);
        let mk = |w: &str, enchanted: bool, amount: f32| HitCtx {
            weapon: Some(w.to_owned()),
            kind: Damage::Cut,
            amount,
            enchanted,
        };
        damaged(id, 4.0, Some(7), Some(mk("minecraft:wooden_sword", false, 4.0)));
        damaged(id, 6.0, Some(7), Some(mk("minecraft:iron_sword", false, 6.0)));
        damaged(id, 7.0, Some(7), Some(mk("minecraft:diamond_sword", false, 7.0)));
        damaged(id, 9.0, Some(7), Some(mk("minecraft:diamond_sword", true, 9.0)));
        let got: Vec<HitCtx> = take_raw_hits(id)
            .into_iter()
            .filter_map(|c| match c {
                CapturedHit::Resolved(h) => Some(h),
                CapturedHit::Raw { .. } => None,
            })
            .collect();
        assert_eq!(got.len(), HIT_WINDOW);
        assert_eq!(got[0].weapon.as_deref(), Some("minecraft:iron_sword"));
        assert_eq!(got[2].weapon.as_deref(), Some("minecraft:diamond_sword"));
        assert!(got[2].enchanted);
        assert!(take_raw_hits(id).is_empty());
    }
}
