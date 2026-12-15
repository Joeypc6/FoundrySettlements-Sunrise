use super::actor_reservations::{self, Outcome};
use super::state::{try_with_state, with_state, Cargo, State};
use super::{townhall, DIMENSION};
use crate::core::draft::ORDER_REACH;
use mod_api::*;
use std::sync::Mutex;

const MAX_AGE: u64 = 10;
const MAX_QUEUED: usize = 64;
const MAX_CLAIMS: usize = 16;
const DIAGNOSTIC_INTERVAL: u64 = 1200;

#[derive(Clone)]
struct Request {
    requester: u128,
    actor: u128,
    target: u128,
    slot: usize,
    snapshot: ItemStack,
    at: u64,
    generation: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase { Pending, Checking, Staged }
struct Entry { request: Request, phase: Phase }
#[derive(Default)]
struct Diagnostics { tick: u64, last: [Option<u64>; 3] }
impl Diagnostics {
    fn allow(&mut self, kind: usize) -> bool {
        if self.last[kind].is_some_and(|last| self.tick.saturating_sub(last) < DIAGNOSTIC_INTERVAL) { return false; }
        self.last[kind] = Some(self.tick);
        true
    }
}
struct Queue { entries: Vec<Entry>, next: u64, fences: usize, epoch: u64, claim_cursor: Option<(u128, u64)>, diagnostics: Diagnostics }
static QUEUE: Mutex<Queue> = Mutex::new(Queue { entries: Vec::new(), next: 0, fences: 0, epoch: 0, claim_cursor: None, diagnostics: Diagnostics { tick: 0, last: [None; 3] } });

fn report_claim(kind: usize, actor: u128, id: u64) {
    let allowed = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).diagnostics.allow(kind);
    if !allowed { return; }
    match kind {
        0 => log::info!("Foundry Settlements: actor reservation {actor:032x}:{id:016x} is waiting for its loaded, alive actor; retained for retry"),
        1 => log::warn!("Foundry Settlements: actor reservation {actor:032x}:{id:016x} could not be decoded or validated; raw record retained for investigation"),
        _ => log::info!("Foundry Settlements: actor reservation {actor:032x}:{id:016x} could not return to cargo (actor or space unavailable, or record changed); retained if still present for retry"),
    }
}

impl Queue {
    fn submission_epoch(&self) -> Option<u64> {
        (self.fences == 0 && self.epoch != u64::MAX).then_some(self.epoch)
    }
    fn enqueue_if_current(&mut self, request: Request, epoch: u64) -> bool {
        self.submission_epoch() == Some(epoch) && self.enqueue(request)
    }
    fn enqueue(&mut self, mut request: Request) -> bool {
        if self.fences != 0 { return false; }
        if self.entries.iter().any(|e| e.request.actor == request.actor && e.phase == Phase::Staged) { return false; }
        if !self.entries.iter().any(|e| e.request.actor == request.actor) && self.entries.len() >= MAX_QUEUED { return false; }
        let Some(next) = self.next.checked_add(1) else { return false };
        self.next = next;
        request.generation = next;
        self.entries.retain(|e| e.request.actor != request.actor);
        self.entries.push(Entry { request, phase: Phase::Pending });
        true
    }
    fn take(&mut self, now: u64) -> Option<Request> {
        if self.fences != 0 { return None; }
        self.entries.retain(|e| e.phase != Phase::Pending || now >= e.request.at && now - e.request.at <= MAX_AGE);
        let entry = self.entries.iter_mut().find(|e| e.phase == Phase::Pending)?;
        entry.phase = Phase::Checking;
        Some(entry.request.clone())
    }
    fn current(&self, request: &Request) -> bool {
        self.entries.iter().any(|e| e.request.generation == request.generation && e.phase == Phase::Checking)
    }
    fn remove(&mut self, request: &Request) {
        self.entries.retain(|e| e.request.generation != request.generation);
    }
}

pub(crate) struct OrderFence;
pub(crate) fn fence_orders() -> OrderFence {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.epoch = queue.epoch.saturating_add(1);
    queue.fences += 1;
    OrderFence
}
impl Drop for OrderFence {
    fn drop(&mut self) {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).fences -= 1;
    }
}

pub(crate) fn cancel(actor: u128) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.epoch = queue.epoch.saturating_add(1);
    queue.entries.retain(|e| e.request.actor != actor || e.phase == Phase::Staged);
}

pub(crate) fn reset() {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.epoch = queue.epoch.saturating_add(1);
    queue.entries.retain(|e| e.phase == Phase::Staged);
    queue.claim_cursor = None;
    queue.diagnostics = Diagnostics::default();
}

#[derive(Clone, PartialEq)]
struct Identity { owner: u128, name: String, id: crate::core::ColonistId }

fn identity(state: &State, requester: u128, actor: u128, bypass: bool) -> Option<Identity> {
    if !state.loaded { return None; }
    let mut camps = state.camps.iter().filter(|c| c.by_uuid(actor).is_some());
    let camp = camps.next()?;
    if camps.next().is_some() || !camp.may_draft(requester, bypass)
        || (!bypass && !camp.can(requester, crate::core::permissions::Action::ThrowPotion))
    {
        return None;
    }
    let id = camp.by_uuid(actor)?;
    let i = camp.index(id)?;
    let c = &camp.colonists[i];
    if !c.drafted || !camp.can_draft(i) || c.asleep || c.task.is_some() { return None; }
    Some(Identity { owner: camp.owner, name: camp.name.clone(), id })
}

struct Facts { level: LevelRef, actor: EntityRef, target: EntityRef, player: EntityRef, from: [f64; 3], velocity: [f64; 3], now: u64, bypass: bool }
fn facts(host: &dyn ServerHost, requester: u128, actor: u128, target: u128) -> Option<Facts> {
    if actor == target { return None; }
    let player = host.player(requester)?;
    let level = host.level(DIMENSION)?;
    if player.level(host) != Some(level) { return None; }
    let a = level.entity_by_uuid(host, EntityUuid(actor))?;
    let t = level.entity_by_uuid(host, EntityUuid(target))?;
    if a.level(host) != Some(level) || t.level(host) != Some(level) || a.is_alive(host) != Some(true) || t.is_alive(host) != Some(true) || host.living(a).is_none() || host.living(t).is_none() { return None; }
    let p = player.entity().position(host)?;
    let ap = a.position(host)?;
    let tp = t.position(host)?;
    let from = a.eye_position(host)?;
    let aim = t.eye_position(host)?;
    if !p.iter().chain(ap.iter()).chain(tp.iter()).chain(from.iter()).chain(aim.iter()).all(|x| x.is_finite()) { return None; }
    let near = |x: [f64; 3], y: [f64; 3]| (0..3).map(|i| (x[i] - y[i]).powi(2)).sum::<f64>() <= ORDER_REACH.powi(2);
    if !near(p, ap) || !near(p, tp) || !near(ap, tp) { return None; }
    let delta = [aim[0]-from[0], aim[1]-from[1], aim[2]-from[2]];
    let length = delta.iter().map(|v| v*v).sum::<f64>().sqrt();
    if !length.is_finite() || length <= f64::EPSILON { return None; }
    let velocity = delta.map(|v| v / length * 0.5);
    if !velocity.iter().all(|v| v.is_finite()) { return None; }
    Some(Facts { level, actor: a, target: t, player: player.entity(), from, velocity, now: level.game_time(host)?.max(0) as u64, bypass: townhall::op_bypass(host, requester) })
}

fn projectile_kind(host: &dyn Host, stack: &ItemStack) -> Option<&'static str> {
    match stack.item().id(host)? {
        "minecraft:splash_potion" => Some("minecraft:splash_potion"),
        "minecraft:lingering_potion" => Some("minecraft:lingering_potion"),
        _ => None,
    }
}

pub(crate) fn request(host: &mut dyn ServerHost, player: PlayerRef, actor: u128, target: u128, slot: usize) -> bool {
    let Some(epoch) = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).submission_epoch() else { return false };
    if slot >= Cargo::SLOTS || host.player(player.uuid()) != Some(player) { return false; }
    let Some(f) = facts(host, player.uuid(), actor, target) else { return false };
    let Some(Some(snapshot)) = try_with_state(|state| {
        identity(state, player.uuid(), actor, f.bypass)?;
        state.cargo.get(&actor)?.stacks.get(slot).cloned()
    }) else { return false };
    if snapshot.count() == 0 || projectile_kind(host, &snapshot).is_none() { return false; }
    let request = Request { requester: player.uuid(), actor, target, slot, snapshot, at: f.now, generation: 0 };
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).enqueue_if_current(request, epoch)
}

pub(crate) fn tick(host: &mut dyn ServerHost) {
    if !host.transaction_matches(None) { return; }
    let (cursor, epoch) = {
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        queue.diagnostics.tick = queue.diagnostics.tick.saturating_add(1);
        (queue.claim_cursor, queue.epoch)
    };
    let candidates = try_with_state(|s| actor_reservations::claim_candidates(s, cursor, MAX_CLAIMS)).unwrap_or_default();
    if let Some((actor, id, _)) = candidates.last() {
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if queue.epoch == epoch { queue.claim_cursor = Some((*actor, *id)); }
    }
    for (actor, id, raw) in candidates {
        let Some(claim) = actor_reservations::prepare_claim(host, &raw) else { report_claim(1, actor, id); continue };
        let Some(level) = host.level(DIMENSION) else { report_claim(0, actor, id); continue };
        let Some(entity) = level.entity_by_uuid(host, EntityUuid(actor)) else { report_claim(0, actor, id); continue };
        if entity.uuid(host) != Some(actor) || entity.level(host) != Some(level) || entity.is_alive(host) != Some(true) { report_claim(0, actor, id); continue; }
        if level.entity_by_uuid(host, EntityUuid(actor)) != Some(entity) || entity.uuid(host) != Some(actor) || entity.level(host) != Some(level) || entity.is_alive(host) != Some(true) { report_claim(0, actor, id); continue; }
        let queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if queue.epoch != epoch { break; }
        let claimed = try_with_state(|s| {
            if s.camps.iter().flat_map(|c| &c.colonists).filter(|c| c.uuid == actor).take(2).count() != 1 { return false; }
            actor_reservations::claim_in(s, actor, id, &claim)
        });
        drop(queue);
        if claimed == Some(false) { report_claim(2, actor, id); }
    }
    let Some(level) = host.level(DIMENSION) else { return };
    let Some(now) = level.game_time(host).map(|t| t.max(0) as u64) else { return };
    loop {
        let request = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take(now);
        let Some(request) = request else { break };
        execute(host, &request);
    }
}

fn execute(host: &mut dyn ServerHost, request: &Request) {
    let result = prepare_and_spawn(host, request);
    if result.is_none() {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).entries.retain(|e| e.request.generation != request.generation || e.phase != Phase::Checking);
    }
}

fn prepare_and_spawn(host: &mut dyn ServerHost, request: &Request) -> Option<()> {
    let first = facts(host, request.requester, request.actor, request.target)?;
    if first.now < request.at || first.now - request.at > MAX_AGE { return None; }
    let (ident, stacks) = try_with_state(|s| {
        let ident = identity(s, request.requester, request.actor, first.bypass)?;
        Some((ident, s.cargo.get(&request.actor)?.stacks.clone()))
    }).flatten()?;
    let current = stacks.get(request.slot)?;
    if current.count() != request.snapshot.count() || !ItemResource::of(&request.snapshot).matches(current) { return None; }
    let kind = projectile_kind(host, current)?;
    let prepared = actor_reservations::prepare(host, &stacks, request.slot)?;
    let f = facts(host, request.requester, request.actor, request.target)?;
    if f.now < request.at || f.now - request.at > MAX_AGE || f.actor != first.actor || f.target != first.target || f.player != first.player || f.level != first.level || !host.transaction_matches(None) { return None; }
    let reserved = {
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if !queue.current(request) { return None; }
        if queue.fences != 0 {
            queue.entries.iter_mut().find(|e| e.request.generation == request.generation)?.phase = Phase::Pending;
            return None;
        }
        let reservation = try_with_state(|s| {
            if identity(s, request.requester, request.actor, f.bypass).as_ref() != Some(&ident) { return None; }
            actor_reservations::reserve_in(s, request.actor, request.slot, &prepared)
        }).flatten()?;
        queue.entries.iter_mut().find(|e| e.request.generation == request.generation)?.phase = Phase::Staged;
        reservation
    };
    let (request_id, one) = reserved;
    let mut spawn = EntitySpawn::new(SpawnBody::Thrown { item: one });
    spawn.owner = Some(f.actor);
    spawn.velocity = f.velocity;
    let accepted = f.level.spawn_entity(host, kind, f.from, &spawn).is_some();
    let outcome = if accepted { Outcome::Accepted } else { Outcome::Refused };
    with_state(|s| {
        actor_reservations::finish_in(s, request.actor, request_id, outcome)
    });
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).remove(request);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn request(actor: u128, at: u64) -> Request {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:splash_potion").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        Request { requester: 7, actor, target: 8, slot: 0, snapshot: ItemStack::of(host.item_key(&id).unwrap()), at, generation: 0 }
    }

    #[test]
    fn chooses_projectile_from_the_cargo_item() {
        let mut host = FakeHost::new();
        let names = ["minecraft:splash_potion", "minecraft:lingering_potion", "minecraft:potion"];
        let ids: Vec<_> = names.iter().map(|name| Identifier::parse(name).unwrap()).collect();
        host.registries.resolve_items(ids.clone()).unwrap();

        for (id, expected) in ids.iter().zip([Some(names[0]), Some(names[1]), None]) {
            let stack = ItemStack::of(host.item_key(id).unwrap());
            assert_eq!(projectile_kind(&host, &stack), expected);
        }
    }

    #[test]
    fn replacement_cancellation_expiry_and_busy_are_generation_safe() {
        let mut queue = Queue { entries: Vec::new(), next: 0, fences: 0, epoch: 0, claim_cursor: None, diagnostics: Diagnostics::default() };
        assert!(queue.enqueue(request(1, 10)));
        let old = queue.take(10).unwrap();
        assert!(queue.enqueue(request(1, 11)));
        assert!(!queue.current(&old));
        queue.remove(&old);
        let current = queue.take(11).unwrap();
        assert!(queue.current(&current));
        queue.entries.clear();
        assert!(!queue.current(&current));
        assert!(queue.enqueue(request(1, 1)));
        assert!(queue.take(12).is_none());
        assert!(queue.enqueue(request(1, 12)));
        let staged = queue.take(12).unwrap();
        queue.entries[0].phase = Phase::Staged;
        assert!(!queue.enqueue(request(1, 12)));
        queue.remove(&staged);
        assert!(queue.enqueue(request(1, 12)));
    }

    #[test]
    fn queue_is_bounded_but_replacement_is_allowed() {
        let mut queue = Queue { entries: Vec::new(), next: 0, fences: 0, epoch: 0, claim_cursor: None, diagnostics: Diagnostics::default() };
        for actor in 0..MAX_QUEUED as u128 { assert!(queue.enqueue(request(actor, 0))); }
        assert!(!queue.enqueue(request(999, 0)));
        assert!(queue.enqueue(request(1, 1)));
        assert_eq!(queue.entries.len(), MAX_QUEUED);
    }

    #[test]
    fn recovery_diagnostics_are_rate_limited_by_category() {
        let mut diagnostics = Diagnostics::default();
        assert!(diagnostics.allow(0));
        assert!(!diagnostics.allow(0));
        assert!(diagnostics.allow(1));
        diagnostics.tick = DIAGNOSTIC_INTERVAL - 1;
        assert!(!diagnostics.allow(0));
        diagnostics.tick += 1;
        assert!(diagnostics.allow(0));
    }

    #[test]
    fn submission_validated_before_an_order_cannot_enqueue_after_it() {
        let _lock = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let before = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).submission_epoch().unwrap();
        {
            let _fence = fence_orders();
            cancel(1);
        }
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!queue.enqueue_if_current(request(1, 0), before));
        let after = queue.submission_epoch().unwrap();
        assert!(queue.enqueue_if_current(request(1, 0), after));
        drop(queue);
        reset();
    }

    #[test]
    fn order_fence_cancels_checking_actor_without_touching_other_requests() {
        let _lock = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            assert!(queue.enqueue(request(1, 0)));
            assert!(queue.enqueue(request(2, 0)));
        }
        let checking = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take(0).unwrap();
        {
            let _fence = fence_orders();
            assert!(QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take(0).is_none());
            assert!(!QUEUE.lock().unwrap_or_else(|e| e.into_inner()).enqueue(request(3, 0)));
            cancel(1);
            assert!(!QUEUE.lock().unwrap_or_else(|e| e.into_inner()).current(&checking));
        }
        assert_eq!(QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take(0).unwrap().actor, 2);
        reset();
    }
}
