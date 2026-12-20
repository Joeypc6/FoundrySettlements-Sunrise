//! MOBS 11.1: piglin hooks. Target changes read only the published snapshot and the provoked list.

use crate::core::mobs::Note;
use crate::core::mobs::piglins::{self as core, PiglinStance, Prey, is_piglin};
use crate::engine::mobs::seller::{self, Till};
use crate::engine::state::{self, Deferred, State};
use crate::engine::{kind_of, killer_of};
use mod_api::*;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// Ticks a player a piglin was hurt by stays a fair target.
const PROVOKED_TICKS: u64 = 600;
const PUBLISH_EVERY: u64 = 10;
const DRIVE_EVERY: u64 = 20;
const DRIVE_REACH: f64 = 16.0;

/// Stance toward, and alliance with, each player of a colony; `None` while the rule is off.
static STANCES: RwLock<Option<Arc<HashMap<u128, (PiglinStance, bool)>>>> = RwLock::new(None);
/// Attacker entity id to the game time its provocation ends.
static PROVOKED: Mutex<Option<HashMap<u32, u64>>> = Mutex::new(None);
static NOW: AtomicU64 = AtomicU64::new(0);

pub fn register(_r: &mut dyn Registrar) {}

fn publish(state: &State) {
    let next = state.rules.piglin_faction.then(|| {
        let players = state.camps.iter().flat_map(|c| std::iter::once(c.owner).chain(c.permissions.players.iter().map(|p| p.0)));
        Arc::new(players.filter_map(|p| core::player_stance(&state.camps, p).map(|s| (p, (s, core::player_ally(&state.camps, p))))).collect())
    });
    *STANCES.write().unwrap_or_else(|e| e.into_inner()) = next;
}

fn standing(player: u128) -> Option<(PiglinStance, bool)> {
    STANCES.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&player).copied())
}

fn stance_of(player: u128) -> Option<PiglinStance> {
    standing(player).map(|s| s.0)
}

/// Whether a seller of this mob's kind deals with `player`; other kinds always pass. Lock-free.
pub(crate) fn may_trade(host: &dyn Host, player: u128, mob: EntityRef, kind: &str) -> bool {
    kind != core::PIGLIN
        || core::deals(stance_of(player), host.living(mob).is_none_or(|l| l.baby(host) == Some(true)), prey_of(host, mob) == Some(Prey::Player(player)))
}

pub(crate) fn hidden_goods(player: u128, kind: &str) -> &'static [&'static str] {
    if kind == core::PIGLIN && !standing(player).is_some_and(|s| s.1) { &[core::ALLY_ONLY] } else { &[] }
}

/// Whom this piglin is going for, if a colonist or a player.
pub(crate) fn prey_of(host: &dyn Host, piglin: EntityRef) -> Option<Prey> {
    let target = host.mob(piglin)?.target(host)?.entity();
    if kind_of(host, target) == crate::engine::COLONIST {
        return Some(Prey::Colonist);
    }
    host.living(target)?.player(host).map(|p| Prey::Player(p.uuid()))
}

fn provoke(attacker: u32, now: u64) {
    let mut guard = PROVOKED.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.retain(|_, until| *until > now);
    map.insert(attacker, now + PROVOKED_TICKS);
}

fn provoked(attacker: u32) -> bool {
    let now = NOW.load(Ordering::Relaxed);
    PROVOKED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&attacker)).is_some_and(|&until| until > now)
}

pub fn level_tick(host: &mut dyn ServerHost, _level: LevelRef, state: &mut State, now: u64) {
    NOW.store(now, Ordering::Relaxed);
    if now % PUBLISH_EVERY == 0 {
        publish(state);
    }
    if now % DRIVE_EVERY == 0 {
        drive(host);
    }
}

/// Hostile players are attacked even in gold, which vanilla piglins would let pass.
fn drive(host: &mut dyn ServerHost) {
    let Some(map) = STANCES.read().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    for (&uuid, _) in map.iter().filter(|&(_, &s)| s.0 == PiglinStance::Hostile) {
        let Some(player) = host.player(uuid) else { continue };
        let Some(body) = player.body(&*host) else { continue };
        if !matches!(player.game_mode(&*host), Some(GameMode::Survival | GameMode::Adventure)) || body.entity().is_alive(&*host) != Some(true) {
            continue;
        }
        let Some(level) = player.level(&*host) else { continue };
        if level.difficulty(&*host) == Some("peaceful") {
            continue;
        }
        let Some(at) = body.entity().position(&*host) else { continue };
        let min = [at[0] - DRIVE_REACH, at[1] - 8.0, at[2] - DRIVE_REACH];
        let max = [at[0] + DRIVE_REACH, at[1] + 8.0, at[2] + DRIVE_REACH];
        let mut idle = Vec::new();
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.is_alive(&*host) == Some(true)
                && is_piglin(&kind_of(&*host, e))
                && host.living(e).is_some_and(|l| l.baby(&*host) != Some(true) && l.has_line_of_sight(&*host, body.entity()) == Some(true))
                && host.mob(e).is_some_and(|m| m.target(&*host).is_none())
            {
                idle.push(e);
            }
            ControlFlow::Continue(())
        });
        for piglin in idle {
            let Some(target) = host.living(body.entity()) else { break };
            super::target::drive_target(host, piglin, target);
        }
    }
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let Some(target) = event.new_target.map(|t| t.entity()) else { return Flow::Continue };
    if !is_piglin(&kind_of(host, event.mob.entity())) {
        return Flow::Continue;
    }
    let Some(player) = host.living(target).and_then(|l| l.player(host)) else { return Flow::Continue };
    let Some(stance) = stance_of(player.uuid()) else { return Flow::Continue };
    if !core::keeps_player(stance, provoked(target.id().get())) {
        *event.new_target = None;
    }
    Flow::Continue
}

pub fn damage_post(event: &LivingDamagePostEvent<'_>) {
    if is_piglin(event.kind) && event.source.causing > 0 {
        provoke(event.source.causing as u32, NOW.load(Ordering::Relaxed));
    }
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    if !is_piglin(event.kind) || event.source.causing <= 0 {
        return;
    }
    let Some(attacker) = host.entity(event.source.causing as u32) else { return };
    if let Some(crate::core::goodwill::Killer::Player(killer)) = killer_of(host, attacker) {
        state::defer(Deferred::Mob(Note::PiglinKilled { killer, brute: event.kind == core::BRUTE }));
    }
}

/// `None` while the state is held; otherwise how many ingots a gift would use.
fn try_gift_cost(player: u128, held: u32) -> Option<Option<u32>> {
    state::try_with_state(|state| state.rules.piglin_faction.then(|| core::gift_cost(&state.camps, player, held)).flatten())
}

/// Rolls a new period's stock and purse before the window opens.
fn refresh(host: &mut dyn ServerHost, piglin: EntityRef, uuid: u128, day: u64) {
    if !seller::ensure(&seller::Game, host, piglin, core::PIGLIN, uuid) {
        return;
    }
    let period = core::restock_day(day);
    let seller::Stored::Data(data) = seller::Game.read(host, piglin) else { return };
    if data.rolled_day == period {
        return;
    }
    let Some(def) = seller::Game.def(host, core::PIGLIN) else { return };
    let stock = core::offers(uuid, period, &def.stock);
    let purse = def.seed(core::PIGLIN, core::roll(uuid, period, u64::MAX)).purse;
    state::try_with_state(|state| seller::restock(&seller::Game, host, state, piglin, uuid, stock, purse, period));
}

/// Empty-hand right-click on a piglin that likes the player: the trade window.
fn trade(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if state::held() {
        return Some(InteractionResult::Pass);
    }
    let player = host.players().acting_player()?;
    if player.game_mode(&*host) == Some(GameMode::Spectator) {
        return None;
    }
    let piglin = host.entity(u32::try_from(event.entity).ok()?)?;
    if !may_trade(&*host, player.uuid(), piglin, core::PIGLIN) {
        return None;
    }
    let uuid = piglin.uuid(host)?;
    let day = piglin.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64 / 24_000;
    refresh(host, piglin, uuid, day);
    seller::open(host, player, piglin).then_some(InteractionResult::Success)
}

/// Sneak-right-click on an adult piglin with gold: a gift. Vanilla bartering is left alone otherwise.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    if event.kind != core::PIGLIN || event.hand != Hand::Main {
        return None;
    }
    if event.stack.is_none_or(|s| s.count() == 0) {
        return trade(host, event);
    }
    let stack = event.stack?;
    if stack.item().id(&*host) != Some(core::GIFT_ITEM) || stack.count() < core::INGOTS_PER_POINT {
        return None;
    }
    let player = host.players().acting_player()?;
    let body = player.body(&*host)?;
    let sneaking = body.entity().is_shift_key_down(&*host) == Some(true) || body.entity().is_crouching(&*host) == Some(true);
    if !sneaking || player.game_mode(&*host) == Some(GameMode::Spectator) {
        return None;
    }
    let piglin = host.entity(u32::try_from(event.entity).ok()?)?;
    if host.living(piglin).is_none_or(|l| l.baby(&*host) == Some(true)) {
        return None;
    }
    let Some(cost) = try_gift_cost(player.uuid(), stack.count()) else { return Some(InteractionResult::Pass) };
    let used = cost?;
    // The gold leaves the hand before any goodwill is credited.
    if player.game_mode(&*host) != Some(GameMode::Creative) {
        let left = stack.clone().shrink(used);
        if !host.living(body.entity()).is_some_and(|living| living.set_hand_item(host, Hand::Main, left) == Ok(true)) {
            return Some(InteractionResult::Fail);
        }
    }
    let now = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    state::try_with_state(|state| {
        core::gift(&mut state.camps, player.uuid(), used, now);
        state.dirty = true;
        publish(state);
    });
    Some(InteractionResult::Success)
}

pub fn note(host: &mut dyn ServerHost, state: &mut State, note: &Note) {
    let Note::PiglinKilled { killer, brute } = *note else { return };
    if !state.rules.piglin_faction {
        return;
    }
    let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    if core::killed(&mut state.camps, killer, brute, now) {
        state.dirty = true;
        publish(state);
    }
}

pub fn reset() {
    *STANCES.write().unwrap_or_else(|e| e.into_inner()) = None;
    *PROVOKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    NOW.store(0, Ordering::Relaxed);
}

/// Probe for `reentry_tests`: the hooks take the state lock only where they can be refused.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = (stance_of(u128::from(id)), provoked(id), hidden_goods(u128::from(id), core::PIGLIN));
    provoke(id, 0);
    state::defer(Deferred::Mob(Note::PiglinKilled { killer: u128::from(id), brute: false }));
    assert_eq!(try_gift_cost(u128::from(id), 4).is_none(), state::held());
}
