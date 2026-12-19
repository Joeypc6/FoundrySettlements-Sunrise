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
    if camp.colonists.iter().filter(|c| c.uuid == actor).take(2).count() != 1 || !camp.ready_to_throw(i) { return None; }
    Some(Identity { owner: camp.owner, name: camp.name.clone(), id })
}

struct Facts { level: LevelRef, actor: EntityRef, target: EntityRef, player: EntityRef, from: [f64; 3], velocity: [f64; 3], now: u64, bypass: bool }

const DRAG: f64 = 0.99_f32 as f64;
const GRAVITY: f64 = 0.05;
const THROW_SPEED: f64 = 0.5;

fn throw_velocity(delta: [f64; 3]) -> Option<[f64; 3]> {
    if delta.iter().map(|d| d * d).sum::<f64>() <= f64::EPSILON { return None; }
    let (mut scale, mut fall, mut step_scale, mut step_fall) = (0.0, 0.0, 1.0, 0.0);
    for _ in 0..16 {
        step_scale *= DRAG;
        step_fall = (step_fall + GRAVITY) * DRAG;
        scale += step_scale;
        fall += step_fall;
        let launch = [delta[0] / scale, (delta[1] + fall) / scale, delta[2] / scale];
        if launch.iter().map(|v| v * v).sum::<f64>() <= THROW_SPEED * THROW_SPEED {
            return Some(launch);
        }
    }
    None
}
fn facts(host: &dyn ServerHost, requester: u128, actor: u128, target: u128) -> Option<Facts> {
    if actor == target { return None; }
    let player = host.player(requester)?;
    let level = host.level(DIMENSION)?;
    if player.level(host) != Some(level) { return None; }
    let a = level.entity_by_uuid(host, EntityUuid(actor))?;
    let t = level.entity_by_uuid(host, EntityUuid(target))?;
    if super::kind_of(host, a) != super::COLONIST { return None; }
    if a.level(host) != Some(level) || t.level(host) != Some(level) || a.is_alive(host) != Some(true) || t.is_alive(host) != Some(true) || host.living(a).is_none() || host.living(t).is_none() { return None; }
    let body = player.body(host)?;
    let p = body.entity().position(host)?;
    let ap = a.position(host)?;
    let tp = t.position(host)?;
    let from = a.eye_position(host)?;
    let aim = t.eye_position(host)?;
    if !p.iter().chain(ap.iter()).chain(tp.iter()).chain(from.iter()).chain(aim.iter()).all(|x| x.is_finite()) { return None; }
    let near = |x: [f64; 3], y: [f64; 3]| (0..3).map(|i| (x[i] - y[i]).powi(2)).sum::<f64>() <= ORDER_REACH.powi(2);
    if !near(p, ap) || !near(p, tp) || !near(ap, tp) { return None; }
    let delta = [aim[0] - from[0], (tp[1] + aim[1]) * 0.5 - from[1], aim[2] - from[2]];
    let velocity = throw_velocity(delta)?;
    Some(Facts { level, actor: a, target: t, player: body.entity(), from, velocity, now: level.game_time(host)?.max(0) as u64, bypass: townhall::op_bypass(host, requester) })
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
    let Some(Some(request)) = try_with_state(|state| checked_request(host, state, player.uuid(), actor, target, slot, &f)) else { return false };
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).enqueue_if_current(request, epoch)
}

fn checked_request(host: &dyn Host, state: &State, requester: u128, actor: u128, target: u128, slot: usize, facts: &Facts) -> Option<Request> {
    identity(state, requester, actor, facts.bypass)?;
    let snapshot = state.cargo.get(&actor)?.stacks.get(slot)?.clone();
    if snapshot.count() == 0 || projectile_kind(host, &snapshot).is_none() { return None; }
    Some(Request { requester, actor, target, slot, snapshot, at: facts.now, generation: 0 })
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
        if QUEUE.lock().unwrap_or_else(|e| e.into_inner()).epoch != epoch { break; }
        if !actor_reservations::recover(host, actor, id, &claim) { report_claim(2, actor, id); }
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

fn execution_snapshot(state: &State, request: &Request, bypass: bool) -> Option<(Identity, Vec<ItemStack>)> {
    let ident = identity(state, request.requester, request.actor, bypass)?;
    Some((ident, state.cargo.get(&request.actor)?.stacks.clone()))
}

fn prepare_and_spawn(host: &mut dyn ServerHost, request: &Request) -> Option<()> {
    let first = facts(host, request.requester, request.actor, request.target)?;
    if first.now < request.at || first.now - request.at > MAX_AGE { return None; }
    let (ident, stacks) = try_with_state(|s| execution_snapshot(s, request, first.bypass)).flatten()?;
    let current = stacks.get(request.slot)?;
    if current.count() != request.snapshot.count() || !ItemResource::of(&request.snapshot).matches(current) { return None; }
    let kind = projectile_kind(host, current)?;
    let mut prepared = actor_reservations::prepare(host, &stacks, request.slot)?;
    let f = facts(host, request.requester, request.actor, request.target)?;
    if f.now < request.at || f.now - request.at > MAX_AGE || f.actor != first.actor || f.target != first.target || f.player != first.player || f.level != first.level || !host.transaction_matches(None) { return None; }
    prepared.set_requester(request.requester);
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
    let outcome = launch_reserved(host, super::state::persist, |host| {
        let mut spawn = EntitySpawn::new(SpawnBody::Thrown { item: one });
        spawn.owner = Some(f.actor);
        spawn.velocity = f.velocity;
        f.level.spawn_entity(host, kind, f.from, &spawn).is_some()
    });
    if outcome == Outcome::Refused {
        actor_reservations::refund(&mut *host, request.actor, request_id);
    } else {
        with_state(|s| {
            actor_reservations::finish_in(s, request.actor, request_id, outcome);
            super::state::persist(host, s);
        });
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).remove(request);
    Some(())
}

fn launch_reserved(
    host: &mut dyn ServerHost,
    persist: impl FnOnce(&mut dyn ServerHost, &mut State) -> bool,
    spawn: impl FnOnce(&mut dyn ServerHost) -> bool,
) -> Outcome {
    if with_state(|state| persist(host, state)) && spawn(host) { Outcome::Accepted } else { Outcome::Refused }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::{EntitiesHost, ItemsHost, PlayersHost};
    use mod_api::testing::FakeHost;

    fn request(actor: u128, at: u64) -> Request {
        let mut host = FakeHost::new();
        let id = Identifier::parse("minecraft:splash_potion").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        Request { requester: 7, actor, target: 8, slot: 0, snapshot: ItemStack::of(host.item_key(&id).unwrap()), at, generation: 0 }
    }

    #[test]
    fn potion_throw_flight_accounts_for_gravity_and_rejects_out_of_range() {
        let delta = [4.0, 0.0, 0.0];
        let mut velocity = throw_velocity(delta).unwrap();
        let mut position = [0.0; 3];
        for _ in 0..16 {
            velocity[1] -= GRAVITY;
            for (p, v) in position.iter_mut().zip(&mut velocity) {
                *v *= DRAG;
                *p += *v;
            }
            if (position[0] - delta[0]).abs() < 1e-9 { break; }
        }
        assert!((position[0] - delta[0]).abs() < 1e-9);
        assert!(position[1].abs() < 1e-9);
        assert!(throw_velocity([12.0, 0.0, 0.0]).is_none());
        assert!(throw_velocity([0.0; 3]).is_none());
    }

    #[test]
    fn potion_identity_is_revalidated_after_drafting_or_permission_changes() {
        let mut state = State::default();
        state.loaded = true;
        let mut camp = crate::core::camp::Camp::new(7, "Home", [0, 64, 0]);
        camp.enlist(42, "Ada", 0);
        camp.colonists[0].drafted = true;
        state.camps.push(camp);
        let mut host = FakeHost::new();
        let potion = Identifier::parse("minecraft:splash_potion").unwrap();
        host.registries.resolve_items(vec![potion.clone()]).unwrap();
        state.cargo.entry(42).or_default().stacks.push(ItemStack::of(host.item_key(&potion).unwrap()));
        host.level.entity(1, "minecraft:villager");
        host.level.entity(2, "minecraft:villager");
        host.join(3, 3);
        let player = host.player(3).unwrap().body(&host).unwrap().entity();
        let facts = Facts {
            level: host.level.level(), actor: host.entity(1).unwrap(), target: host.entity(2).unwrap(),
            player, from: [0.0; 3],
            velocity: [0.0; 3], now: 10, bypass: false,
        };
        let request = checked_request(&host, &state, 7, 42, 43, 0, &facts).unwrap();
        assert!(execution_snapshot(&state, &request, false).is_some());
        state.camps[0].owner = 8;
        assert!(execution_snapshot(&state, &request, false).is_none());
        assert_eq!(state.cargo[&42].stacks[0].count(), 1);
        state.camps[0].owner = 7;
        let duplicate = state.camps[0].colonists[0].clone();
        state.camps[0].colonists.push(duplicate);
        assert!(identity(&state, 7, 42, false).is_none());
        state.camps[0].colonists.pop();
        state.camps[0].colonists[0].drafted = false;
        assert!(identity(&state, 7, 42, false).is_none());
    }

    #[test]
    fn potion_launch_requires_save_and_releases_state_before_the_join_callback() {
        let _guard = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut host = FakeHost::new();
        assert_eq!(launch_reserved(&mut host, |_, _| false, |_| panic!("must save before launching")), Outcome::Refused);
        assert_eq!(launch_reserved(&mut host, |_, _| {
            assert!(try_with_state(|_| ()).is_none());
            true
        }, |_| {
            assert!(try_with_state(|_| ()).is_some());
            cancel(42);
            false
        }), Outcome::Refused);
    }

    #[test]
    fn potion_tick_leaves_the_queue_untouched_in_a_host_transaction() {
        let _guard = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        assert!(QUEUE.lock().unwrap().enqueue(request(42, 10)));
        let mut host = FakeHost::new();
        let mut check = |host: &mut dyn ServerHost, _: &TransactionContext| {
            assert!(!host.transaction_matches(None));
            tick(host);
            let queue = QUEUE.lock().unwrap();
            assert_eq!(queue.entries.len(), 1);
            assert_eq!(queue.diagnostics.tick, 0);
            false
        };
        assert!(!host.with_transaction_scope(&mut check).unwrap());
        reset();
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
