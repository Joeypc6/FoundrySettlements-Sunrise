//! VILLAGES V1: the world's mode, the join queue, the spawn block and the two game rules (specs/VILLAGES.md 2); hooks never take the state.

use super::state::{self, State};
use crate::core::village_rules::{self as rules, Drain, Mode, Reason, Spawn};
use crate::tr;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};

/// A joined villager or trader that waits for the drain.
#[derive(Clone, Debug)]
struct Join {
    dimension: String,
    kind: &'static str,
    pos: [f64; 3],
    from_disk: bool,
    from_cure: bool,
}

/// Where a cure made a villager, kept until its join is matched or two drains passed.
#[derive(Clone, Debug)]
struct Cure {
    dimension: String,
    pos: [f64; 3],
    passes: u8,
}

struct Book {
    joins: BTreeMap<u128, Join>,
    cures: Vec<Cure>,
}

static BOOK: Mutex<Book> = Mutex::new(Book { joins: BTreeMap::new(), cures: Vec::new() });
static MODE: AtomicU8 = AtomicU8::new(0);
static CONVERT: AtomicBool = AtomicBool::new(true);

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        1 => Mode::Removed,
        2 => Mode::Vanilla,
        _ => Mode::Unknown,
    }
}

fn set_mode(mode: Mode) {
    MODE.store(mode as u8, Ordering::Relaxed);
}

/// The world closed: the next one never inherits its rules.
pub fn reset() {
    set_mode(Mode::Unknown);
    CONVERT.store(true, Ordering::Relaxed);
    let mut book = book();
    book.joins.clear();
    book.cures.clear();
}

fn reason_of(reason: SpawnReason) -> Reason {
    match reason {
        SpawnReason::Natural => Reason::Natural,
        SpawnReason::ChunkGeneration => Reason::ChunkGeneration,
        SpawnReason::Spawner => Reason::Spawner,
        SpawnReason::TrialSpawner => Reason::TrialSpawner,
        SpawnReason::Event => Reason::Event,
        SpawnReason::MobSummoned => Reason::MobSummoned,
        SpawnReason::Triggered => Reason::Triggered,
        SpawnReason::Structure => Reason::Structure,
        SpawnReason::Reinforcement => Reason::Reinforcement,
        SpawnReason::Jockey => Reason::Jockey,
        SpawnReason::Patrol => Reason::Patrol,
        SpawnReason::Breeding => Reason::Breeding,
        SpawnReason::SpawnItemUse => Reason::SpawnItemUse,
        SpawnReason::Dispenser => Reason::Dispenser,
        SpawnReason::Command => Reason::Command,
        SpawnReason::Conversion => Reason::Conversion,
        SpawnReason::Load => Reason::Load,
        SpawnReason::DimensionTravel => Reason::DimensionTravel,
        SpawnReason::Bucket => Reason::Bucket,
        _ => Reason::Other,
    }
}

/// The required data pack that empties `minecraft:villages`: a mod's own `data/minecraft` files are refused.
pub fn add_pack(event: &mut AddPackFindersEvent<'_>) {
    let Ok(location) = Identifier::parse("foundry_settlements:data/foundry_settlements/datapacks/no_villages") else { return };
    let mut pack = PackRegistration::new(location, PackType::ServerData, tr!("pack.foundry_settlements.no_villages", "Foundry Settlements: no vanilla villages"));
    pack.always_active = true;
    pack.hidden = true;
    pack.position = PackPosition::Bottom;
    if let Err(e) = event.packs.add_pack_finders(pack) {
        log::error!("Foundry Settlements: vanilla villages stay, the data pack was refused: {e}");
    }
}

/// `finalize_spawn`: whether the spawn is cancelled. A cure's villager is noted so it is not taken for a newborn.
pub fn spawn_blocked(dimension: &str, kind: &str, reason: SpawnReason, pos: [f64; 3]) -> bool {
    let (reason, mode) = (reason_of(reason), mode());
    if kind == rules::VILLAGER && reason == Reason::Conversion && mode != Mode::Vanilla {
        book().cures.push(Cure { dimension: dimension.to_owned(), pos, passes: 0 });
    }
    rules::spawn(kind, reason, mode) == Spawn::Block
}

/// `entity_join_level`: villagers and traders wait in the queue; villager-summoned iron golems are cancelled by the stopgap.
pub fn joined(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>) -> bool {
    if event.kind == rules::IRON_GOLEM {
        return cancel_golem_join(host, event);
    }
    let kind = match event.kind {
        rules::VILLAGER => rules::VILLAGER,
        rules::TRADER => rules::TRADER,
        _ => return false,
    };
    if mode() == Mode::Vanilla {
        return false;
    }
    let Some(uuid) = event.subject.uuid(host) else {
        log::warn!("Foundry Settlements: a joining {kind} has no UUID and stays as it is");
        return false;
    };
    queue(uuid, event.dimension, kind, event.pos, event.loaded_from_disk);
    false
}

fn block_pos(pos: [f64; 3]) -> [i32; 3] {
    [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32]
}

fn player_created_of(nbt: &Compound) -> Option<bool> {
    match nbt.get(&JavaString::from("PlayerCreated")) {
        Some(Tag::Byte(b)) => Some(*b != 0),
        _ => None,
    }
}

pub(super) fn golem_claim_colonists(mode: Mode, dimension: &str, pos: [f64; 3]) -> Option<Vec<u128>> {
    if mode != Mode::Removed || dimension != "minecraft:overworld" {
        return None;
    }
    let at = block_pos(pos);
    state::try_with_state(|s| {
        if !s.loaded || !s.camps.iter().any(|c| crate::core::claims::Claim::of(c).holds(at)) {
            return None;
        }
        Some(s.camps.iter().flat_map(|c| c.colonists.iter().map(|col| col.uuid)).collect::<Vec<_>>())
    })
    .flatten()
}

fn cancel_golem_join(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>) -> bool {
    let mode = mode();
    let Some(colonist_uuids) = golem_claim_colonists(mode, event.dimension, event.pos) else {
        return false;
    };
    if colonist_uuids.is_empty() {
        return false;
    }
    let Some(level) = host.level(event.dimension) else { return false };
    let colonist_near = colonist_uuids.into_iter().any(|uuid| level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| e.position(&*host)).is_some_and(|p| rules::colonist_within_range(event.pos, p)));
    if !colonist_near {
        return false;
    }
    let player_created = event.subject.nbt(host).as_ref().and_then(player_created_of);
    rules::cancel_golem_join(event.kind, mode, player_created, true, colonist_near)
}

pub(super) fn queue(uuid: u128, dimension: &str, kind: &'static str, pos: [f64; 3], from_disk: bool) {
    book().joins.insert(uuid, Join { dimension: dimension.to_owned(), kind, pos, from_disk, from_cure: false });
}

// VILLAGES-V2: lets V5 remove a vanilla-cured villager from V1's queue before drain converts it.
pub fn forget(uuid: u128) {
    book().joins.remove(&uuid);
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() <= 4.0
}

/// Gives each cure note of `dimension` to the join beside it, and ages the unmatched ones out.
fn match_cures(book: &mut Book, dimension: &str) {
    let Book { joins, cures } = book;
    cures.retain_mut(|cure| {
        if cure.dimension != dimension {
            return true;
        }
        let join = joins.values_mut().find(|j| j.kind == rules::VILLAGER && !j.from_cure && j.dimension == cure.dimension && near(j.pos, cure.pos));
        if let Some(join) = join {
            join.from_cure = true;
            return false;
        }
        cure.passes += 1;
        cure.passes < 2
    });
}

/// Every level's tick, without the state: decides about the villagers and traders that joined this level.
pub fn drain(host: &mut dyn ServerHost, level: LevelRef) {
    let mode = mode();
    if mode == Mode::Unknown {
        return;
    }
    let dimensions: std::collections::BTreeSet<String> = {
        let book = book();
        book.joins.values().map(|j| &j.dimension).chain(book.cures.iter().map(|c| &c.dimension)).cloned().collect()
    };
    let Some(dimension) = dimensions.into_iter().find(|d| host.level(d) == Some(level)) else { return };
    let waiting: Vec<(u128, Join)> = {
        let mut book = book();
        match_cures(&mut book, &dimension);
        book.joins.iter().filter(|(_, j)| j.dimension == dimension).map(|(u, j)| (*u, j.clone())).collect()
    };
    // Cap conversions per tick so large trading halls stay bounded; the rest remain queued.
    const MAX_CONVERTS_PER_TICK: usize = 4;
    let convert_on = CONVERT.load(Ordering::Relaxed);
    let mut converted = 0usize;
    for (uuid, join) in waiting {
        let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
        let Some(baby) = host.living(entity).and_then(|l| l.baby(&*host)) else { continue };
        let answer = rules::drain(mode, convert_on, join.kind, join.from_disk, join.from_cure, baby);
        if answer == Drain::Hold {
            continue;
        }
        if answer == Drain::Convert && converted >= MAX_CONVERTS_PER_TICK {
            continue;
        }
        book().joins.remove(&uuid);
        match answer {
            Drain::Discard => {
                if entity.discard(host) {
                    state::trace("villages: newborn removed".into());
                } else {
                    log::warn!("Foundry Settlements: a newborn villager could not be removed");
                }
            }
            Drain::Convert => {
                converted += 1;
                super::village_convert::convert(host, level, &dimension, entity, uuid, join.kind);
            }
            Drain::Hold | Drain::Keep => {}
        }
    }
}

/// Each overworld tick, state held: takes the world's rules and returns the game-rule writes to apply once it is free.
pub fn sync(host: &dyn ServerHost, state: &mut State) -> Vec<(&'static str, bool)> {
    if !state.loaded {
        return Vec::new();
    }
    let mode = if state.rules.villages_vanilla { Mode::Vanilla } else { Mode::Removed };
    set_mode(mode);
    CONVERT.store(state.rules.villages_convert, Ordering::Relaxed);
    let before = state.villages.clone();
    let writes = state.villages.sync(mode, |id| match host.game_rule(id) {
        Ok(GameRuleValue::Bool(value)) => Some(value),
        _ => None,
    });
    state.dirty |= state.villages != before;
    writes
}

pub fn run(host: &mut dyn ServerHost, level: LevelRef, writes: Vec<(&'static str, bool)>) {
    apply_rule_writes(writes, |id, value| level.set_game_rule(host, id, value));
}

fn apply_rule_writes(writes: Vec<(&'static str, bool)>, mut apply: impl FnMut(&'static str, GameRuleValue) -> bool) -> usize {
    let mut failed = 0;
    for (id, value) in writes {
        if !apply(id, GameRuleValue::Bool(value)) {
            log::warn!("Foundry Settlements: setting game rule `{id}` to `{value}` failed");
            failed += 1;
        }
    }
    failed
}

pub fn siege_blocked() -> bool {
    rules::siege_cancelled(mode())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn villager_at(pos: [f64; 3]) -> Join {
        Join { dimension: "minecraft:overworld".into(), kind: rules::VILLAGER, pos, from_disk: false, from_cure: false }
    }

    fn cure_at(pos: [f64; 3]) -> Cure {
        Cure { dimension: "minecraft:overworld".into(), pos, passes: 0 }
    }

    #[test]
    fn reset_forgets_the_mode_the_queue_and_the_cure_notes() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        assert!(!spawn_blocked("minecraft:overworld", rules::VILLAGER, SpawnReason::Natural, [0.0; 3]), "unknown allows");
        spawn_blocked("minecraft:overworld", rules::VILLAGER, SpawnReason::Conversion, [0.0; 3]);
        queue(1, "minecraft:overworld", rules::VILLAGER, [0.0; 3], false);
        set_mode(Mode::Removed);
        CONVERT.store(false, Ordering::Relaxed);
        assert!(spawn_blocked("minecraft:overworld", rules::VILLAGER, SpawnReason::Natural, [0.0; 3]));
        assert!(siege_blocked());
        reset();
        assert_eq!(mode(), Mode::Unknown);
        assert!(CONVERT.load(Ordering::Relaxed));
        assert!(!siege_blocked());
        let book = book();
        assert!(book.joins.is_empty() && book.cures.is_empty());
    }

    #[test]
    fn a_paused_world_holds_joined_villagers_unchanged() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let mut host = mod_api::testing::FakeHost::new();
        let level = host.level.level();
        let mut paused = State::default();
        paused.camps_unreadable = true;
        queue(30, "minecraft:overworld", rules::VILLAGER, [0.0; 3], false);
        for _ in 0..3 {
            assert!(sync(&host, &mut paused).is_empty());
            drain(&mut host, level);
        }
        assert_eq!(mode(), Mode::Unknown);
        assert!(!paused.dirty);
        assert!(book().joins.contains_key(&30));
        reset();
    }

    #[test]
    fn a_cure_note_goes_to_the_villager_beside_it_once() {
        let mut book = Book { joins: BTreeMap::from([(1, villager_at([10.0, 64.0, 10.0])), (2, villager_at([40.0, 64.0, 10.0]))]), cures: vec![cure_at([11.0, 64.0, 10.0])] };
        match_cures(&mut book, "minecraft:overworld");
        assert!(book.joins[&1].from_cure && !book.joins[&2].from_cure);
        assert!(book.cures.is_empty());
    }

    #[test]
    fn an_unmatched_cure_note_lasts_two_drains() {
        let mut book = Book { joins: BTreeMap::new(), cures: vec![cure_at([0.0; 3])] };
        match_cures(&mut book, "minecraft:the_nether");
        match_cures(&mut book, "minecraft:overworld");
        assert_eq!(book.cures.len(), 1);
        match_cures(&mut book, "minecraft:overworld");
        assert!(book.cures.is_empty());
    }

    #[test]
    fn the_engine_reasons_map_to_their_namesakes() {
        use SpawnReason as S;
        for reason in [S::Natural, S::ChunkGeneration, S::Spawner, S::TrialSpawner, S::Event, S::MobSummoned, S::Triggered, S::Structure, S::Reinforcement, S::Jockey, S::Patrol, S::Breeding, S::SpawnItemUse, S::Dispenser, S::Command, S::Conversion, S::Load, S::DimensionTravel, S::Bucket] {
            assert_eq!(format!("{:?}", reason_of(reason)), format!("{reason:?}"));
        }
    }

    #[test]
    fn player_created_is_read_from_golem_nbt_byte_tag() {
        let mut nbt = Compound::new();
        assert_eq!(player_created_of(&nbt), None);
        nbt.insert(JavaString::from("PlayerCreated"), Tag::Byte(0));
        assert_eq!(player_created_of(&nbt), Some(false));
        nbt.insert(JavaString::from("PlayerCreated"), Tag::Byte(1));
        assert_eq!(player_created_of(&nbt), Some(true));
        nbt.insert(JavaString::from("PlayerCreated"), Tag::Int(0));
        assert_eq!(player_created_of(&nbt), None);
    }

    #[test]
    fn forget_removes_only_the_named_queued_join() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        queue(10, "minecraft:overworld", rules::VILLAGER, [0.0; 3], false);
        queue(20, "minecraft:overworld", rules::VILLAGER, [1.0; 3], false);
        forget(10);
        let b = book();
        assert!(!b.joins.contains_key(&10));
        assert!(b.joins.contains_key(&20));
        drop(b);
        reset();
    }

    #[test]
    fn apply_rule_writes_forwards_typed_bools_and_counts_failures() {
        let mut seen = Vec::new();
        let failed = apply_rule_writes(vec![(rules::TRADERS_RULE, false), (rules::RAIDS_RULE, true)], |id, value| {
            seen.push((id, value));
            id != rules::TRADERS_RULE
        });
        assert_eq!(
            seen,
            vec![
                (rules::TRADERS_RULE, GameRuleValue::Bool(false)),
                (rules::RAIDS_RULE, GameRuleValue::Bool(true)),
            ]
        );
        assert_eq!(failed, 1);
    }
}
