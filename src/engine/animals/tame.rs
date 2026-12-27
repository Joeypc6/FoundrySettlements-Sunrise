use crate::core::animals::data::{AnimalDef, OwnTaming};
use crate::core::animals::tame::{self as core_tame, FollowStep, Refusal};
use crate::core::animals::{AnimalData, Flags, HerdAnimal, Marks, MasterRef, Note, Order, Owner, Settings, TAG_CORPSE, TAG_DOWNED, TAG_TAMED};
use crate::core::claims::Claim;
use crate::core::easy_events::MadState;
use crate::core::event_registry::AnimalChange;
use crate::core::mobs::traits::MobTag;
use crate::core::recreation::roll;
use crate::core::{ColonistId, Pos, Reason, Work};
use crate::engine::state::{self, Deferred, State, try_with_state};
use crate::engine::world::SunriseWorld;
use crate::{tr, trx};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

#[derive(Clone)]
struct Snapshot {
    settings: Settings,
    claims: Vec<(u32, Claim)>,
    colonists: HashMap<u128, (u32, u32)>,
}

impl Default for Snapshot {
    fn default() -> Snapshot {
        Snapshot {
            settings: Settings::default(),
            claims: Vec::new(),
            colonists: HashMap::new(),
        }
    }
}

struct PendingBorn {
    kind: String,
    pos: [f64; 3],
    owner: Owner,
    parents: [u128; 2],
    expires: u64,
}

/// Sunrise adds a bred young at its parent's exact spot, within the breeding tick.
const BORN_WAIT: u64 = 2;
const BORN_SPOT_SQ: f64 = 0.25;

fn queue_born(q: &mut Vec<PendingBorn>, born: PendingBorn) {
    if q.len() >= 64 {
        q.remove(0);
    }
    q.push(born);
}

fn take_born(q: &mut Vec<PendingBorn>, kind: &str, pos: [f64; 3], now: u64) -> Option<PendingBorn> {
    q.retain(|p| now <= p.expires);
    let at = q.iter().position(|p| p.kind == kind && (0..3).map(|i| (p.pos[i] - pos[i]).powi(2)).sum::<f64>() <= BORN_SPOT_SQ)?;
    Some(q.remove(at))
}

static HEART: OnceLock<ParticleKey> = OnceLock::new();
static SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static SNAPSHOT: RwLock<Option<Snapshot>> = RwLock::new(None);
static TRACKED: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static PENDING_BORN: Mutex<Vec<PendingBorn>> = Mutex::new(Vec::new());
/// Kinds whose own mod tames them, read from the data map once per load.
static OWN_KINDS: Mutex<Option<Arc<HashSet<String>>>> = Mutex::new(None);
static ADOPTION: Mutex<Option<core_tame::Adoption>> = Mutex::new(None);
static RNG_SEQ: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

fn snapshot() -> Snapshot {
    SNAPSHOT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

pub(crate) fn snapshot_settings() -> Settings {
    SNAPSHOT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|s| s.settings)
        .unwrap_or_default()
}

pub(super) fn colonist_skill(uuid: u128) -> u32 {
    SNAPSHOT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|s| s.colonists.get(&uuid).map(|(_, skill)| *skill))
        .unwrap_or(2)
}

pub(super) fn next_roll(seed: u64) -> u32 {
    let n = RNG_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = seed ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x % 1_000_000) as u32
}

fn game_time(host: &dyn Host) -> u64 {
    host.level(crate::engine::DIMENSION)
        .and_then(|l| l.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

fn entity_pos_i32(host: &dyn Host, entity: EntityRef) -> Pos {
    entity
        .block_position(host)
        .or_else(|| entity.position(host).map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]))
        .unwrap_or([0, 0, 0])
}

fn animal_label(host: &dyn Host, entity: EntityRef, kind: &str) -> Text {
    let label = entity
        .name(host)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::core::short(kind).replace('_', " "));
    Text::literal(label)
}

// Combines the live flag table with scoreboard tags so hooks stay accurate before and after table sync.
pub(super) fn live_flags(host: &dyn Host, entity: EntityRef) -> Flags {
    let mut f = super::table::get(entity.id().get());
    if let Some(tags) = entity.tags(host) {
        f.tamed |= tags.contains(TAG_TAMED);
        f.downed |= tags.contains(TAG_DOWNED);
        f.corpse |= tags.contains(TAG_CORPSE);
    }
    if !f.baby {
        f.baby = host.living(entity).and_then(|l| l.baby(host)) == Some(true);
    }
    f
}

pub(crate) fn has_forbidden_tags(host: &dyn Host, entity: EntityRef) -> bool {
    entity.tags(host).is_some_and(|tags| {
        tags.contains("foundry_raid")
            || tags.contains("foundry.risen")
            || tags.contains("foundry.visitor")
            || tags.contains("foundry.hive_locked")
    })
}

fn is_food_key(host: &dyn Host, def: &AnimalDef, item: ItemKey) -> bool {
    let id_str = item.id(host);
    for entry in def.foods() {
        if let Some(tag_name) = entry.strip_prefix('#') {
            let matched = Identifier::parse(tag_name)
                .ok()
                .and_then(|id| host.tags().key(&id))
                .and_then(|k| host.tags().is_in_tag(item, k.typed::<ItemKey>()))
                == Some(true);
            if matched {
                return true;
            }
        } else if id_str == Some(entry.as_str()) {
            return true;
        }
    }
    false
}

pub(super) fn is_food_id(host: &dyn Host, def: &AnimalDef, item_id: &str) -> bool {
    for entry in def.foods() {
        if let Some(tag_name) = entry.strip_prefix('#') {
            let item_key = Identifier::parse(item_id).ok().and_then(|id| host.item_key(&id));
            let tag_key = Identifier::parse(tag_name).ok().and_then(|id| host.tags().key(&id));
            if let (Some(ik), Some(tk)) = (item_key, tag_key) {
                if host.tags().is_in_tag(ik, tk.typed::<ItemKey>()) == Some(true) {
                    return true;
                }
            }
        } else if entry == item_id {
            return true;
        }
    }
    false
}

fn track(id: u32) {
    let mut guard = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(HashSet::new).insert(id);
}

fn untrack(id: u32) {
    if let Some(set) = TRACKED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        set.remove(&id);
    }
}

/// Just above the body and as wide as it; a body lying on its side is as high as its type is wide.
fn over_body(p: [f64; 3], size: Option<[f64; 2]>, lying: bool) -> ([f64; 3], [f64; 3]) {
    let [width, height] = size.unwrap_or([0.9, 1.4]);
    let height = if lying { width } else { height };
    let wide = (width * 0.35).max(0.25);
    ([p[0], p[1] + height + 0.25, p[2]], [wide, 0.2, wide])
}

pub(super) fn spawn_particles(host: &mut dyn ServerHost, entity: EntityRef, key: Option<&ParticleKey>, count: i32) {
    let Some(&key) = key else { return };
    let Some(level) = host.level(crate::engine::DIMENSION) else { return };
    let Some(pos) = entity.position(&*host) else { return };
    let options = ParticleOptions::simple(key);
    let flags = live_flags(&*host, entity);
    let lying = flags.downed || flags.corpse;
    // A sleeping pose has a tiny box of its own, so a lying body is sized from its type.
    let size = if lying {
        let scale = if flags.baby { 0.5 } else { 1.0 };
        host.entity_type_dimensions(&crate::engine::kind_of(&*host, entity)).map(|d| [f64::from(d.width) * scale, f64::from(d.height) * scale])
    } else {
        entity.dimensions(&*host)
    };
    let (at, spread) = over_body(pos, size, lying);
    let _ = level.send_particles(host, &options, None, at, spread, 0.02, count);
}

pub(super) fn spawn_hearts(host: &mut dyn ServerHost, entity: EntityRef) {
    spawn_particles(host, entity, HEART.get(), 7);
}

pub(super) fn spawn_smoke(host: &mut dyn ServerHost, entity: EntityRef) {
    spawn_particles(host, entity, SMOKE.get(), 7);
}

fn consume_hand_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    if player.game_mode(&*host) == Some(GameMode::Creative) {
        return true;
    }
    let slot = match hand {
        Hand::Main => match player.selected_slot(&*host) {
            Some(s) => s as u32,
            None => return false,
        },
        Hand::Off => 40,
    };
    let Some(mut stack) = player.with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project())).flatten() else {
        return false;
    };
    let count = stack.count();
    if count <= 1 {
        player.set_inventory_slot(host, slot, None).is_ok()
    } else if stack.set_count(count - 1).is_ok() {
        player.set_inventory_slot(host, slot, Some(stack)).is_ok()
    } else {
        false
    }
}

/// Sets persistence, remembering in `data` whether the mob had none of its own.
pub(super) fn keep_persistent(host: &mut dyn ServerHost, animal: EntityRef, data: &mut AnimalData) {
    let Some(mob) = host.mob(animal) else { return };
    data.made_persistent |= mob.persistence_required(&*host) == Some(false);
    let _ = mob.set_persistence_required(host);
}

pub fn griefing(host: &dyn Host, event: &mut EntityMobGriefingEvent) {
    if !event.can_grief || !super::table::get(event.entity.id().get()).tamed {
        return;
    }
    let def = super::def(host, &crate::engine::kind_of(host, event.entity));
    // A hauling Allay must not also pocket items that match the stack in its hand.
    if core_tame::blocks_griefing(true, def.as_ref()) || super::trained::hauling(event.entity.id().get()) {
        event.can_grief = false;
    }
}

fn tame_entity(
    host: &mut dyn ServerHost,
    animal: EntityRef,
    kind: &str,
    def: &AnimalDef,
    owner: Owner,
    master: Option<MasterRef>,
    actor_player: Option<u128>,
    now: u64,
    set_vanilla_tame: bool,
) {
    let mut data = super::read(host, animal).unwrap_or_default();
    let baby = host.living(animal).and_then(|l| l.baby(&*host)) == Some(true);
    let max_food = def.body_size() * if baby { 0.6 } else { 1.0 };
    core_tame::apply_tame(&mut data, owner, master, now, max_food);
    if data.breed == 0 {
        data.breed = crate::core::mobs::pets::pick_breed(def, now ^ animal.uuid(host).map_or(0, |u| u as u64));
    }
    if snapshot_settings().bonding && data.bonded.is_none() {
        let who = actor_player.map(MasterRef::Player).or(master);
        if let Some(who) = who {
            let seed = now ^ u64::from(animal.id().get()) ^ 0x5441_4D45;
            super::bond::roll_bond(host, animal, &mut data, who, crate::core::animals::bond::Cause::Tamed, seed);
        }
    }
    data.made_persistent |= crate::engine::infest::insects::tamed(host, animal);
    data.never_butcher |= def.never_butcher();
    keep_persistent(host, animal, &mut data);
    let _ = super::write(host, animal, &data);
    let _ = animal.add_tag(host, TAG_TAMED);
    super::table::set_tamed(host, animal, Some(owner));
    super::goals::tamed(host, animal, owner);
    if set_vanilla_tame && core_tame::needs_vanilla_tame_flag(kind) {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("Tame"), Tag::Byte(1));
        let _ = animal.merge_nbt(host, nbt);
    }
    super::revenge::clear(animal.id().get());
    track(animal.id().get());
    spawn_particles(host, animal, HEART.get(), 7);
    if let Some(uuid) = animal.uuid(host) {
        state::defer(Deferred::Animal(Note::Tamed { uuid, player: actor_player.unwrap_or(0) }));
    }
}

/// Spawns `count` animals of `kind` already tamed into colony `colony`'s herd.
#[allow(clippy::too_many_arguments)]
pub(crate) fn event_herd(host: &mut dyn ServerHost, level: LevelRef, colony: u32, kind: &str, at: Pos, count: u32, now: u64) -> u32 {
    let Some(def) = super::def(&*host, kind) else { return 0 };
    let mut made = 0;
    for k in 0..count {
        let spot = [f64::from(at[0]) + 0.5 + f64::from(k % 3), f64::from(at[1]), f64::from(at[2]) + 0.5 + f64::from(k / 3)];
        let Some(animal) = level.spawn_mob(host, kind, spot, SpawnReason::Event) else { continue };
        tame_entity(host, animal, kind, &def, Owner::Colony(colony), None, None, now, true);
        made += 1;
    }
    made
}

/// Tames or maddens one wild animal within `radius` of `near`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn event_wild(
    host: &mut dyn ServerHost,
    level: LevelRef,
    colony: u32,
    near: Pos,
    radius: u32,
    change: AnimalChange,
    seed: u64,
    now: u64,
) -> Option<u128> {
    let r = f64::from(radius.min(128));
    let centre = [f64::from(near[0]) + 0.5, f64::from(near[1]), f64::from(near[2]) + 0.5];
    let min = [centre[0] - r, centre[1] - 32.0, centre[2] - r];
    let max = [centre[0] + r, centre[1] + 32.0, centre[2] + r];
    let mut wild = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        let flags = super::table::get(e.id().get());
        if e.is_alive(&*host) == Some(true)
            && !flags.tamed
            && !flags.corpse
            && !flags.downed
            && !flags.mad
            && host.living(e).is_some_and(|l| l.is_tamed(&*host) != Some(true))
        {
            let kind = crate::engine::kind_of(&*host, e);
            let monster = matches!(e.classification(&*host), Some(MobCategory::Monster));
            // An unlisted mob may be another mod's trader or companion: no event takes it.
            if super::listed(&*host, &kind) && super::def(&*host, &kind).is_some_and(|d| crate::core::animals::data::event_may_turn(monster, &d)) {
                wild.push((e, kind));
            }
        }
        ControlFlow::Continue(())
    });
    if wild.is_empty() {
        return None;
    }
    let (animal, kind) = wild.swap_remove((roll(seed) % wild.len() as u64) as usize);
    let uuid = animal.uuid(host)?;
    match change {
        AnimalChange::Tame => {
            let def = super::def(&*host, &kind)?;
            tame_entity(host, animal, &kind, &def, Owner::Colony(colony), None, None, now, true);
        }
        AnimalChange::Mad => {
            super::table::set_mob_tag(host, animal, MobTag::Mad, true);
        }
    }
    Some(uuid)
}

pub(crate) fn mad_state(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> MadState {
    let Some(animal) = level.entity_by_uuid(host, EntityUuid(uuid)) else { return MadState::Unloaded };
    if animal.is_alive(host) != Some(true) || !super::table::get(animal.id().get()).mad {
        return MadState::Gone;
    }
    if animal.pose(host) == Some("sleeping") { MadState::Asleep } else { MadState::Awake }
}

pub(crate) fn calm(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    let Some(animal) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    super::table::set_mob_tag(host, animal, MobTag::Mad, false);
    crate::engine::mobs::target::clear_target(host, animal);
}

fn owner_of_entity(host: &mut dyn ServerHost, id: u32) -> Option<Owner> {
    if let Some(owner) = super::table::get(id).owner {
        return Some(owner);
    }
    let entity = host.entity(id)?;
    if let Some(owner) = super::read(host, entity).and_then(|d| d.owner) {
        return Some(owner);
    }
    let living = host.living(entity)?;
    if living.is_tamed(&*host) == Some(true) {
        return living.owner(&*host).map(Owner::Player);
    }
    None
}

fn refusal_text(host: &dyn Host, entity: EntityRef, kind: &str, refusal: Refusal) -> Option<Text> {
    match refusal {
        Refusal::Untameable => Some(tr!("message.foundry_settlements.animal_tame_untameable", "This creature cannot be tamed.")),
        Refusal::Cooldown => Some(trx!("message.foundry_settlements.animal_tame_cooldown", "%s is not ready to be tamed again yet.", animal_label(host, entity, kind))),
        Refusal::NeedsDowned => Some(trx!("message.foundry_settlements.animal_tame_needs_downed", "%s can only be tamed while downed.", animal_label(host, entity, kind))),
        Refusal::HostileLocked => Some(tr!("message.foundry_settlements.animal_tame_hostile_locked", "Hostile creatures cannot be tamed yet.")),
        Refusal::Disabled | Refusal::AlreadyTamed | Refusal::Corpse => None,
    }
}

pub(super) fn apply_order(host: &mut dyn ServerHost, animal: EntityRef, data: &AnimalData) {
    let Some(mob) = host.mob(animal) else { return };
    match data.order {
        Order::Stay => {
            if let Some(bp) = entity_pos_i32_opt(&*host, animal) {
                let _ = mob.restrict_to(host, bp, core_tame::STAY_RADIUS);
            }
        }
        Order::Follow | Order::Free => {
            let _ = mob.clear_restriction(host);
        }
    }
}

fn entity_pos_i32_opt(host: &dyn Host, entity: EntityRef) -> Option<Pos> {
    entity
        .block_position(host)
        .or_else(|| entity.position(host).map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]))
}

pub fn register(r: &mut dyn Registrar) {
    let _ = HEART.set(r.particle_key("minecraft:heart"));
    let _ = SMOKE.set(r.particle_key("minecraft:smoke"));
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    super::given_wolf::joined(host, entity);
    let mut born_tag: Option<(String, Owner)> = None;
    if let Some(tags) = entity.tags(&*host) {
        for raw in tags.iter_utf16() {
            let s = String::from_utf16_lossy(raw);
            if let Some(owner) = core_tame::decode_born_tag(&s) {
                born_tag = Some((s, owner));
                break;
            }
        }
    }
    if let Some((tag, owner)) = born_tag {
        let _ = entity.remove_tag(host, &tag);
        let now = game_time(&*host);
        // The tags arrived: the queued fallback is this young's, and it names the parents.
        let parents = entity.position(&*host).and_then(|pos| take_born(&mut PENDING_BORN.lock().unwrap_or_else(|e| e.into_inner()), kind, pos, now)).map_or([0, 0], |p| p.parents);
        let def = super::def(&*host, kind).unwrap_or_default();
        if handled_by_own_mod(host, entity, &def) {
            let _ = entity.remove_tag(host, TAG_TAMED);
            return;
        }
        let master = match owner {
            Owner::Player(p) => Some(MasterRef::Player(p)),
            Owner::Colony(_) => None,
        };
        tame_entity(host, entity, kind, &def, owner, master, None, now, true);
        if let Some(uuid) = entity.uuid(host) {
            state::defer(Deferred::Animal(Note::Born { child: uuid, parents }));
        }
        return;
    }

    if host.living(entity).and_then(|l| l.baby(&*host)) == Some(true) {
        if let Some(pos) = entity.position(&*host) {
            let now = game_time(&*host);
            let matched = take_born(&mut PENDING_BORN.lock().unwrap_or_else(|e| e.into_inner()), kind, pos, now);
            if let Some(pending) = matched {
                let def = super::def(&*host, kind).unwrap_or_default();
                if handled_by_own_mod(host, entity, &def) {
                    return;
                }
                let master = match pending.owner {
                    Owner::Player(p) => Some(MasterRef::Player(p)),
                    Owner::Colony(_) => None,
                };
                tame_entity(host, entity, kind, &def, pending.owner, master, None, now, true);
                if let Some(uuid) = entity.uuid(host) {
                    state::defer(Deferred::Animal(Note::Born { child: uuid, parents: pending.parents }));
                }
                return;
            }
        }
    }

    let flags = live_flags(&*host, entity);
    let data = super::read(host, entity);
    let owner = data.as_ref().and_then(|d| d.owner).or(flags.owner);
    if flags.tamed || owner.is_some() {
        track(entity.id().get());
        if let Some(o) = owner {
            super::table::set_tamed(host, entity, Some(o));
        }
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_persistence_required(host);
        }
        if let Some(d) = data {
            if d.order == Order::Stay {
                apply_order(host, entity, &d);
            }
        }
    }
}

pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    let entity_id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(entity_id)?;
    let flags = live_flags(&*host, entity);

    if let Some(stack) = event.stack {
        if let Some(item_id) = stack.item().id(&*host) {
            if core_tame::veto_mooshroom_shear(event.kind, item_id, flags) {
                return Some(InteractionResult::Fail);
            }
            let vanilla_tamed = host.living(entity).and_then(|l| l.is_tamed(&*host)) == Some(true);
            if super::given_wolf::vetoes_retame(flags, vanilla_tamed, event.kind, item_id) {
                return Some(InteractionResult::Fail);
            }
        }
    }

    let snap = snapshot();
    if !snap.settings.animals || !snap.settings.taming {
        return None;
    }
    if flags.corpse || flags.tamed {
        return None;
    }
    let player = host.players().acting_player()?;
    let player_entity = player.body(&*host)?.entity();
    let sneaking = player_entity.is_shift_key_down(&*host) == Some(true) || player_entity.is_crouching(&*host) == Some(true);
    if !sneaking {
        return None;
    }
    let stack = event.stack?;
    let locked = crate::engine::infest::insects::hive_locked(&*host, entity);
    if core_tame::forbidden_kind(event.kind) || (!locked && has_forbidden_tags(&*host, entity)) {
        return None;
    }
    let def = super::def(&*host, event.kind)?;
    if handled_by_own_mod(host, entity, &def) || !is_food_key(&*host, &def, stack.item()) {
        return None;
    }
    if locked {
        crate::engine::infest::insects::tell_hive_locked(host, player);
        return Some(InteractionResult::Consume);
    }

    let mut data = super::read(host, entity).unwrap_or_default();
    let now = game_time(&*host);
    if let Some(refusal) = core_tame::attempt_refusal(&def, &data, flags.downed, &snap.settings, now) {
        if let Some(msg) = refusal_text(&*host, entity, event.kind, refusal) {
            let _ = player.tell(host, msg);
        }
        return Some(InteractionResult::Consume);
    }

    if !consume_hand_one(host, player, event.hand) {
        return Some(InteractionResult::Fail);
    }

    let skill = snap.settings.player_tame_skill.max(0) as u32;
    let p = core_tame::chance(skill, def.wildness());
    let seed = now ^ u64::from(entity_id) ^ (player.uuid() as u64);
    let roll = next_roll(seed);
    if core_tame::roll_succeeds(p, roll) {
        let pos = entity_pos_i32(&*host, entity);
        let owner = core_tame::choose_owner(player.uuid(), pos, &snap.claims);
        let master = match owner {
            Owner::Player(p) => Some(MasterRef::Player(p)),
            Owner::Colony(_) => None,
        };
        tame_entity(host, entity, event.kind, &def, owner, master, Some(player.uuid()), now, true);
        let label = animal_label(&*host, entity, event.kind);
        let _ = player.tell(host, trx!("message.foundry_settlements.animal_tamed", "You tamed %s.", label));
    } else {
        data.next_tame = now.saturating_add(core_tame::TAME_COOLDOWN);
        let _ = super::write(host, entity, &data);
        spawn_particles(host, entity, SMOKE.get(), 7);
        let rev_p = core_tame::revenge_tame_chance(&def, &snap.settings);
        let rev_roll = next_roll(seed.wrapping_add(1));
        let label = animal_label(&*host, entity, event.kind);
        if !flags.downed && core_tame::roll_succeeds(rev_p, rev_roll) {
            super::revenge::trigger(host, entity, player_entity, now);
            let _ = player.tell(host, trx!("message.foundry_settlements.animal_revenge", "%s turns on you!", label));
        } else {
            let _ = player.tell(host, trx!("message.foundry_settlements.animal_tame_failed", "%s was not won over.", label));
        }
    }
    Some(InteractionResult::SuccessServer)
}

pub fn attempt(w: &mut SunriseWorld<'_, '_>, c: ColonistId, animal: EntityRef, item: &str, sure: bool) -> Result<bool, Reason> {
    let colonist_entity = *w.entities.get(&c).ok_or(Reason::Unloaded)?;
    let colonist_uuid = *w.uuids.get(&c).ok_or(Reason::Unloaded)?;
    let snap = snapshot();
    let now = w.time;
    let host = &mut **w.host.get_mut();

    let kind = animal
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|n| n.as_str().to_owned())
        .ok_or_else(|| Reason::Refused("unknown animal".into()))?;
    if crate::engine::infest::insects::hive_locked(&*host, animal) {
        return Err(Reason::Refused("its hive still stands".into()));
    }
    if core_tame::forbidden_kind(&kind) || has_forbidden_tags(&*host, animal) {
        return Err(Reason::Refused("not tameable".into()));
    }
    let def = super::def(&*host, &kind).ok_or_else(|| Reason::Refused("not tameable".into()))?;
    if handled_by_own_mod(host, animal, &def) {
        return Err(Reason::Refused("its own mod tames it".into()));
    }
    if !is_food_id(&*host, &def, item) {
        return Err(Reason::Refused("wrong food".into()));
    }

    let (colony_id, skill) = snap.colonists.get(&colonist_uuid).copied().unwrap_or_else(|| {
        let pos = entity_pos_i32(&*host, colonist_entity);
        let cid = snap.claims.iter().find(|(id, cl)| *id != 0 && cl.holds(pos)).map(|(id, _)| *id).unwrap_or(0);
        (cid, 2)
    });
    if !core_tame::colonist_may(&def, skill) {
        return Err(Reason::Refused("handling skill too low".into()));
    }

    let flags = live_flags(&*host, animal);
    let mut data = super::read(host, animal).unwrap_or_default();
    if !core_tame::may_attempt(&def, &data, flags.downed, &snap.settings, now) {
        return Err(Reason::Refused("cannot tame now".into()));
    }

    let consumed = w
        .cargo
        .get_mut(&colonist_uuid)
        .and_then(|cargo| cargo.take_one(&*host, item))
        .is_some();
    if !consumed {
        return Err(Reason::WaitingFor(item.to_owned()));
    }

    let p = core_tame::chance(skill, def.wildness());
    let seed = now ^ u64::from(animal.id().get()) ^ (colonist_uuid as u64);
    let roll = next_roll(seed);
    if sure || core_tame::roll_succeeds(p, roll) {
        let owner = Owner::Colony(colony_id);
        tame_entity(host, animal, &kind, &def, owner, None, None, now, true);
        if snap.settings.bonding {
            if let Some(mut updated) = super::read(host, animal) {
                if updated.bonded.is_none()
                    && super::bond::roll_bond(
                        host,
                        animal,
                        &mut updated,
                        MasterRef::Colonist(c.0),
                        crate::core::animals::bond::Cause::Tamed,
                        seed ^ 0x5441_4D45,
                    )
                {
                    let _ = super::write(host, animal, &updated);
                }
            }
        }
        Ok(true)
    } else {
        data.next_tame = now.saturating_add(core_tame::TAME_COOLDOWN);
        let _ = super::write(host, animal, &data);
        spawn_particles(host, animal, SMOKE.get(), 7);
        let rev_p = core_tame::revenge_tame_chance(&def, &snap.settings);
        let rev_roll = next_roll(seed.wrapping_add(1));
        if !flags.downed && core_tame::roll_succeeds(rev_p, rev_roll) {
            super::revenge::trigger(host, animal, colonist_entity, now);
        }
        Ok(false)
    }
}

pub fn conversion(host: &mut dyn ServerHost, event: &mut LivingConversionPreEvent<'_>) -> Flow {
    let mut flags = super::table::get(event.entity);
    if !core_tame::veto_conversion(flags) {
        if let Some(e) = host.entity(event.entity) {
            flags = live_flags(&*host, e);
        }
    }
    if core_tame::veto_conversion(flags) {
        event.cancelled = true;
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn baby(host: &mut dyn ServerHost, event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
    if !snapshot_settings().animals {
        return Flow::Continue;
    }
    let p1 = owner_of_entity(host, event.parent);
    let p2 = owner_of_entity(host, event.partner);
    let Some(owner) = core_tame::offspring_owner(p1, p2) else {
        return Flow::Continue;
    };
    let p1_uuid = host.entity(event.parent).and_then(|e| e.uuid(host)).unwrap_or(0);
    let p2_uuid = host.entity(event.partner).and_then(|e| e.uuid(host)).unwrap_or(0);
    let born_tag = core_tame::encode_born_tag(owner);
    let spot = host.entity(event.parent).and_then(|e| e.position(&*host));
    let mut young = None;
    if let Some(mut child) = event.child.get_mut() {
        // #157: a kind only its own mod tames keeps that mod's owner; the adoption pass takes it over.
        let kind = child.kind().map(|k| k.to_string()).unwrap_or_default();
        if super::def(&*host, &kind).is_some_and(|def| core_tame::own_mod_handles(&def, None)) {
            return Flow::Continue;
        }
        // Sunrise says these took, but does not carry a bred young's tags over: the queue below covers that.
        let _ = child.add_tag(TAG_TAMED);
        let _ = child.add_tag(&born_tag);
        young = Some(kind);
    }
    if let (Some(kind), Some(pos)) = (young, spot) {
        let expires = game_time(&*host) + BORN_WAIT;
        queue_born(&mut PENDING_BORN.lock().unwrap_or_else(|e| e.into_inner()), PendingBorn { kind, pos, owner, parents: [p1_uuid, p2_uuid], expires });
    }
    Flow::Continue
}

const OWN_TAME_EVERY: u64 = 100;
const OWN_TAME_PER_TICK: usize = 4;
/// Where the game keeps every mod's attachments in an entity's saved data.
const ATTACHMENTS: &str = "sunrise:attachments";

fn compound<'a>(tag: &'a Compound, key: &str) -> Option<&'a Compound> {
    match tag.get(&JavaString::from(key)) {
        Some(Tag::Compound(inner)) => Some(inner),
        _ => None,
    }
}

/// The owner another mod's taming saved on an entity; `data` is its data as `/data get` shows it.
fn saved_owner(data: &Compound, own: &OwnTaming) -> Option<u128> {
    let (namespace, name) = own.attachment.split_once(':')?;
    // Sunrise saves each attachment as `{value: ..}` (sunrise-mod-runtime/src/attachments.rs:1559 `envelope`).
    let saved = compound(compound(compound(compound(data, ATTACHMENTS)?, namespace)?, name)?, "value")?;
    match saved.get(&JavaString::from(own.key.as_str())) {
        Some(Tag::IntArray(ints)) => crate::core::animals::volatile_oil::thrower_uuid(ints),
        _ => None,
    }
}

fn mod_owner(host: &mut dyn ServerHost, animal: EntityRef, def: &AnimalDef) -> Option<u128> {
    let own = def.own_taming.as_ref()?;
    animal.nbt(host).and_then(|saved| saved_owner(&saved, own))
}

/// Whether someone already has this animal: tamed the game's way, Foundry's, or its own mod's.
pub(crate) fn has_keeper(host: &mut dyn ServerHost, animal: EntityRef, def: Option<&AnimalDef>) -> bool {
    host.living(animal).and_then(|l| l.is_tamed(&*host)) == Some(true)
        || super::table::get(animal.id().get()).tamed
        || def.is_some_and(|d| mod_owner(host, animal, d).is_some())
}

fn handled_by_own_mod(host: &mut dyn ServerHost, animal: EntityRef, def: &AnimalDef) -> bool {
    let owner = mod_owner(host, animal, def);
    core_tame::own_mod_handles(def, owner)
}

/// Drops the cached kinds: the data map is read again after a reload.
pub(crate) fn forget_own_kinds() {
    *OWN_KINDS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn own_kinds(host: &dyn Host) -> Arc<HashSet<String>> {
    let mut cached = OWN_KINDS.lock().unwrap_or_else(|e| e.into_inner());
    cached
        .get_or_insert_with(|| {
            let ids = host.entity_type_keys().into_iter().filter_map(|k| k.id(host)).map(|n| n.as_str().to_owned());
            Arc::new(ids.filter(|id| super::def(host, id).is_some_and(|d| d.own_taming.is_some())).collect())
        })
        .clone()
}

/// Queues the loaded animals of a kind with its own taming in every claim.
fn scan_own_tamed(host: &dyn Host, level: LevelRef) {
    let kinds = own_kinds(host);
    let claims = snapshot().claims;
    let mut adoption = ADOPTION.lock().unwrap_or_else(|e| e.into_inner());
    adoption.get_or_insert_with(Default::default).scan(&kinds, &claims, |claim, found| {
        let [x, y, z] = claim.heart();
        let r = f64::from((claim.radius.max(0) + 1) * 16);
        let min = [f64::from(x) - r, f64::from(y) - 64.0, f64::from(z) - r];
        let max = [f64::from(x) + r, f64::from(y) + 64.0, f64::from(z) + r];
        let _ = level.visit_entities_in(host, min, max, &mut |e| {
            if e.is_alive(host) == Some(true)
                && !super::table::get(e.id().get()).tamed
                && let Some(kind) = e.kind(host).and_then(|k| k.id(host))
            {
                found(e.id().get(), kind.as_str());
            }
            ControlFlow::Continue(())
        });
    });
}

/// #157: an animal its own mod has tamed joins with that owner, so Foundry never tames it a second time.
fn adopt_own_tamed(host: &mut dyn ServerHost, now: u64) {
    let ids = ADOPTION.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|a| a.take(OWN_TAME_PER_TICK)).unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    let claims = snapshot().claims;
    for id in ids {
        let Some(animal) = host.entity(id).filter(|e| e.is_alive(&*host) == Some(true)) else { continue };
        let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else { continue };
        let Some(def) = super::def(&*host, &kind) else { continue };
        let data = super::read(host, animal);
        if !core_tame::own_tame_due(&def, data.as_ref()) || live_flags(&*host, animal).corpse {
            continue;
        }
        let Some(player) = mod_owner(host, animal, &def) else { continue };
        let owner = core_tame::choose_owner(player, entity_pos_i32(&*host, animal), &claims);
        let master = match owner {
            Owner::Player(p) => Some(MasterRef::Player(p)),
            Owner::Colony(_) => None,
        };
        tame_entity(host, animal, &kind, &def, owner, master, Some(player), now, false);
        if let Some(mut data) = super::read(host, animal) {
            data.own_tamed = true;
            let _ = super::write(host, animal, &data);
        }
    }
}

pub fn vanilla_tamed(host: &mut dyn ServerHost, event: &mut EntityTameEvent<'_>) {
    if !snapshot_settings().animals {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    if core_tame::forbidden_kind(event.kind) || has_forbidden_tags(&*host, entity) {
        return;
    }
    let owner_uuid = event.owner.or_else(|| host.living(entity).and_then(|l| l.owner(&*host)));
    let Some(owner_uuid) = owner_uuid else { return };
    if super::read(host, entity).is_some_and(|d| d.owner.is_some()) {
        return;
    }
    let now = game_time(&*host);
    let def = super::def(&*host, event.kind).unwrap_or_default();
    let owner = Owner::Player(owner_uuid);
    tame_entity(host, entity, event.kind, &def, owner, Some(MasterRef::Player(owner_uuid)), Some(owner_uuid), now, false);
}

pub fn despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    let entity = event.mob.entity();
    let flags = live_flags(host, entity);
    if core_tame::keep_from_despawn(flags) {
        *event.result = Despawn::Deny;
    }
}

pub fn force_tame(host: &mut dyn ServerHost, animal: EntityRef, player: PlayerRef) -> bool {
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else {
        return false;
    };
    if crate::engine::infest::insects::hive_locked(&*host, animal) {
        crate::engine::infest::insects::tell_hive_locked(host, player);
        return false;
    }
    if core_tame::forbidden_kind(&kind) || has_forbidden_tags(&*host, animal) {
        return false;
    }
    let flags = live_flags(&*host, animal);
    let def = super::def(&*host, &kind).unwrap_or_default();
    if flags.corpse || handled_by_own_mod(host, animal, &def) {
        return false;
    }
    let claims = try_with_state(|s| s.camps.iter().map(|c| (c.colony_id, Claim::of(c))).collect::<Vec<_>>())
        .unwrap_or_else(|| snapshot().claims);
    let pos = entity_pos_i32(&*host, animal);
    let owner = core_tame::choose_owner(player.uuid(), pos, &claims);
    let master = match owner {
        Owner::Player(p) => Some(MasterRef::Player(p)),
        Owner::Colony(_) => None,
    };
    let now = game_time(&*host);
    tame_entity(host, animal, &kind, &def, owner, master, Some(player.uuid()), now, true);
    true
}

pub fn release(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    let flags = live_flags(&*host, animal);
    let mut data = super::read(host, animal).unwrap_or_default();
    let vanilla_tamed = host.living(animal).and_then(|l| l.is_tamed(&*host)) == Some(true);
    if !flags.tamed && data.owner.is_none() && !vanilla_tamed {
        return false;
    }
    let old_data = data.clone();
    let old_owner = data.owner;
    if old_data.pack_key != 0 {
        let at = animal.position(&*host).unwrap_or_default();
        crate::engine::mobs::pack::queue_drop(old_data.pack_key, at, animal.level(&*host));
    }
    core_tame::apply_release(&mut data);
    data.pack_key = 0;
    let _ = super::write(host, animal, &data);
    let _ = animal.remove_tag(host, TAG_TAMED);
    super::table::set_tamed(host, animal, None);
    super::goals::released(host, animal);
    super::given_wolf::released(host, animal);
    let kind = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
    let named = matches!(animal.custom_name(&*host), Ok(Some(_)));
    let equipped = host.living(animal).is_some_and(|l| {
        EquipmentSlot::ALL.iter().any(|&slot| l.with_equipment(&*host, slot, |v| v.project()).flatten().is_some())
    });
    if core_tame::may_despawn_again(super::def(&*host, &kind).as_ref(), &old_data, named, equipped) {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("PersistenceRequired"), Tag::Byte(0));
        let _ = animal.merge_nbt(host, nbt);
    }
    if old_data.bonded.is_some() {
        let label = animal_label(&*host, animal, &kind);
        let now = game_time(&*host);
        super::bond::on_released(host, &old_data, label, now);
    }
    if let Some(mob) = host.mob(animal) {
        let _ = mob.clear_restriction(host);
        let sitting = mob.is_in_sitting_pose(&*host) == Some(true);
        if sitting {
            let _ = mob.set_in_sitting_pose(host, false);
        }
        if core_tame::needs_vanilla_tame_flag(&kind) || sitting {
            let mut nbt = Compound::new();
            if core_tame::needs_vanilla_tame_flag(&kind) {
                nbt.insert(JavaString::from("Tame"), Tag::Byte(0));
            }
            if sitting {
                nbt.insert(JavaString::from("Sitting"), Tag::Byte(0));
            }
            let _ = animal.merge_nbt(host, nbt);
        }
    }
    // The NBT reloads above stand a downed mob up.
    if flags.downed {
        let now = game_time(&*host);
        super::downed::apply_lying_pose(host, animal, &kind, now);
    }
    untrack(animal.id().get());
    if let Some(Owner::Colony(cid)) = old_owner {
        if let Some(uuid) = animal.uuid(host) {
            let _ = try_with_state(|s| {
                if let Some(camp) = s.camps.iter_mut().find(|c| c.colony_id == cid) {
                    let before = camp.herd.len();
                    camp.herd.retain(|h| h.uuid != uuid);
                    if camp.herd.len() != before {
                        s.dirty = true;
                    }
                }
            });
        }
    }
    true
}

pub fn note(host: &mut dyn ServerHost, state: &mut State, note: &Note) {
    let uuid = match *note {
        Note::Tamed { uuid, .. } => uuid,
        Note::Born { child, .. } => child,
        _ => return,
    };
    let Some(level) = host.level(crate::engine::DIMENSION) else { return };
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    let Some(data) = super::read(host, entity) else { return };
    let Some(Owner::Colony(cid)) = data.owner else { return };
    let Some(camp) = state.camps.iter_mut().find(|c| c.colony_id == cid) else { return };
    if camp.herd.iter().any(|h| h.uuid == uuid) {
        return;
    }
    let kind = entity.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
    let name = entity
        .name(&*host)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| crate::core::short(&kind).replace('_', " "));
    let pos = entity_pos_i32(&*host, entity);
    camp.herd.push(HerdAnimal { uuid, kind, name, pos, data, ..Default::default() });
    state.dirty = true;
}

pub(super) fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let settings = Settings::of(&state.rules);
    let claims: Vec<(u32, Claim)> = state.camps.iter().map(|c| (c.colony_id, Claim::of(c))).collect();
    let mut colonists = HashMap::new();
    for camp in &state.camps {
        for c in &camp.colonists {
            colonists.insert(c.uuid, (camp.colony_id, c.skill(Work::Ranch) * 2));
        }
    }
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = Some(Snapshot { settings, claims, colonists });

    if now % 40 == 0 {
        PENDING_BORN.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| now <= p.expires);
    }

    if !settings.animals {
        return;
    }

    if now % OWN_TAME_EVERY == 0 {
        scan_own_tamed(&*host, level);
    }
    adopt_own_tamed(host, now);

    if now % core_tame::REVENGE_STEP_TICKS != 0 {
        return;
    }

    let ids: Vec<u32> = TRACKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|s| s.iter().copied().collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return;
    }

    let mut prune = Vec::new();
    for id in ids {
        let Some(entity) = host.entity(id) else {
            prune.push(id);
            continue;
        };
        if entity.is_alive(&*host) != Some(true) {
            prune.push(id);
            continue;
        }
        let flags = live_flags(&*host, entity);
        if !flags.tamed {
            prune.push(id);
            continue;
        }

        if !flags.downed && !flags.corpse {
            let Some(mob) = host.mob(entity) else { continue };
            if mob.ai_paused(&*host) == Some(true) {
                continue;
            }
            let Some(data) = super::read(host, entity) else { continue };
            if data.owner.is_none() {
                prune.push(id);
                continue;
            }
            if !crate::core::animals::trained::should_apply_order(data.order, super::trained::is_busy(id)) {
                continue;
            }
            match data.order {
                Order::Follow => {
                    let target_pos = match data.master {
                        Some(MasterRef::Player(uuid)) => host
                            .player(uuid)
                            .filter(|p| p.level(&*host) == Some(level))
                            .and_then(|p| p.body(&*host))
                            .and_then(|body| body.entity().position(&*host)),
                        Some(MasterRef::Colonist(cid)) => state
                            .camps
                            .iter()
                            .flat_map(|c| c.colonists.iter())
                            .find(|c| c.id.0 == cid)
                            .and_then(|c| level.entity_by_uuid(&*host, EntityUuid(c.uuid)))
                            .and_then(|e| e.position(&*host)),
                        None => match data.owner {
                            Some(Owner::Player(uuid)) => host
                                .player(uuid)
                                .filter(|p| p.level(&*host) == Some(level))
                                .and_then(|p| p.body(&*host))
                                .and_then(|body| body.entity().position(&*host)),
                            _ => None,
                        },
                    };
                    if let (Some(ap), Some(mp)) = (entity.position(&*host), target_pos) {
                        let d2 = (ap[0] - mp[0]).powi(2) + (ap[1] - mp[1]).powi(2) + (ap[2] - mp[2]).powi(2);
                        match core_tame::follow_step(d2) {
                            FollowStep::Teleport => {
                                let _ = mob.clear_restriction(host);
                                let _ = entity.teleport_to(host, mp, None);
                            }
                            FollowStep::Walk => {
                                let _ = mob.clear_restriction(host);
                                let _ = mob.move_to(host, mp, 1.15);
                            }
                            FollowStep::Idle => {}
                        }
                    }
                }
                Order::Stay => {
                    if mob.has_restriction(&*host) != Some(true) || mob.restrict_radius(&*host) != Some(core_tame::STAY_RADIUS) {
                        if let Some(bp) = entity_pos_i32_opt(&*host, entity) {
                            let _ = mob.restrict_to(host, bp, core_tame::STAY_RADIUS);
                        }
                    }
                }
                Order::Free => {}
            }
        }
    }

    if !prune.is_empty() {
        if let Some(set) = TRACKED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            for id in prune {
                set.remove(&id);
            }
        }
    }
}

pub(super) fn tracked_ids() -> Vec<u32> {
    TRACKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|s| s.iter().copied().collect())
        .unwrap_or_default()
}

pub(super) fn reset() {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = None;
    *TRACKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    PENDING_BORN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *ADOPTION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    forget_own_kinds();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bred_young_is_matched_only_at_its_parents_spot() {
        let born = || {
            let mut q = Vec::new();
            queue_born(&mut q, PendingBorn { kind: "minecraft:cow".into(), pos: [3.5, 64.0, 7.5], owner: Owner::Colony(2), parents: [11, 12], expires: 100 + BORN_WAIT });
            q
        };
        let mut q = born();
        assert!(take_born(&mut q, "minecraft:cow", [4.5, 64.0, 7.5], 100).is_none(), "a wild calf a block away");
        assert!(take_born(&mut q, "minecraft:sheep", [3.5, 64.0, 7.5], 100).is_none());
        assert_eq!(take_born(&mut q, "minecraft:cow", [3.5, 64.0, 7.5], 100).map(|p| p.parents), Some([11, 12]));
        assert!(q.is_empty(), "one young per breeding");
        let mut q = born();
        assert!(take_born(&mut q, "minecraft:cow", [3.5, 64.0, 7.5], 101 + BORN_WAIT).is_none() && q.is_empty());
    }

    #[test]
    fn a_large_mod_mobs_particles_show_above_its_body() {
        for size in [[0.9, 1.4], [0.4, 0.3], [3.0, 4.0], [4.8, 4.6]] {
            for (lying, high) in [(false, size[1]), (true, size[0])] {
                let (at, spread) = over_body([10.0, 64.0, -3.0], Some(size), lying);
                assert!(at[1] - spread[1] > 64.0 + high, "{size:?} lying={lying}: inside the body");
                assert!(at[1] < 64.0 + high + 0.5, "{size:?} lying={lying}: far above it");
                assert!(spread[0] <= size[0] / 2.0 + 0.1, "{size:?}: far off to the side");
            }
        }
    }

    #[test]
    fn the_owner_is_read_from_the_mods_saved_attachment() {
        let own = OwnTaming { attachment: "creature:friend".into(), key: "Friend".into() };
        let wrap = |key: &str, value: Tag| Tag::Compound(Compound::from([(JavaString::from(key), value)]));
        let friend = wrap("friend", wrap("value", wrap("Friend", Tag::IntArray(vec![0, 0, 1, 7]))));
        let Tag::Compound(saved) = wrap(ATTACHMENTS, wrap("creature", friend)) else { panic!("not a compound") };
        assert_eq!(saved_owner(&saved, &own), Some((1 << 32) | 7));
        assert_eq!(saved_owner(&Compound::new(), &own), None);
        let other = OwnTaming { key: "Owner".into(), ..own };
        assert_eq!(saved_owner(&saved, &other), None);
    }
}
