use super::state::with_state;
use super::{lang, preview::GhostTarget, world, DIMENSION};
use crate::core::build_contribution::{self, Decision, Target};
use crate::core::camp::Camp;
use crate::core::placement::CellState;
use crate::core::Pos;
use mod_api::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

static CLIENT_ENABLED: AtomicBool = AtomicBool::new(false);
static SERVER_PUBLISHED: AtomicBool = AtomicBool::new(false);
static TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<bool>> = OnceLock::new();

fn enabled() -> bool {
    with_state(|state| state.loaded && state.rules.ghost_contribute)
}

fn when_enabled<T>(enabled: bool, f: impl FnOnce() -> T) -> Option<T> {
    enabled.then(f)
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let request = reg.play_to_server_typed::<String>(PayloadId("foundry_settlements:ghost_contribute".into()), |json, cx| {
        if when_enabled(enabled(), || ()).is_none() { return Ok(()); }
        let ask: ContributionRequest = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        let result = contribute(host, player, ask);
        if result.undelivered.is_some() {
            log::error!("Foundry Settlements: could not queue contribution refund for {:032x}", player.uuid());
        }
        if let Validation::Needed(item) = result.validation {
            let _ = player.action_bar(host, Validation::needed_message(&item));
        }
        Ok(())
    });
    let sync = reg.play_to_client_typed::<bool>(PayloadId("foundry_settlements:ghost_contribute_cfg".into()), |value, _cx| {
        CLIENT_ENABLED.store(value, Ordering::Release);
        Ok(())
    });
    let _ = TO_SERVER.set(request);
    let _ = TO_CLIENT.set(sync);
}

pub fn publish(host: &mut dyn ServerHost, time: u64) {
    let value = enabled();
    if SERVER_PUBLISHED.swap(value, Ordering::AcqRel) != value || time % 40 == 0 {
        if let Some(token) = TO_CLIENT.get() { let _ = token.send_to_all(host, &value); }
    }
    super::contribution_refunds::retry_all(host);
}

pub fn sync_player(host: &mut dyn ServerHost, uuid: u128) {
    let value = enabled();
    if let (Some(token), Some(player)) = (TO_CLIENT.get(), host.player(uuid)) {
        let _ = token.send(host, player, &value);
    }
}

pub fn clear_client() { CLIENT_ENABLED.store(false, Ordering::Release); }
pub fn reset() { SERVER_PUBLISHED.store(false, Ordering::Release); }

pub fn interaction_key(host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    if !CLIENT_ENABLED.load(Ordering::Acquire) || !host.playing() || event.key != InteractionKey::Use
        || event.hand != Hand::Main || event.attempt != InteractionAttempt::Press { return Flow::Continue; }
    let Some(target) = super::preview::aimed_order_ghost(&*host) else { return Flow::Continue };
    let (Some(token), Ok(json)) = (TO_SERVER.get(), ::serde_json::to_string(&ContributionRequest::from(target))) else { return Flow::Continue };
    if token.send(host, &json).is_err() { return Flow::Continue; }
    event.swing_hand = false;
    Flow::Cancel
}

#[derive(Default)]
struct ActiveContributions {
    players: HashSet<u128>,
    positions: HashSet<Pos>,
}

static ACTIVE: OnceLock<Mutex<ActiveContributions>> = OnceLock::new();

struct ContributionGuard { player: u128, pos: Pos, companion: Option<Pos> }

impl ContributionGuard {
    fn acquire(player: u128, pos: Pos) -> Option<Self> {
        let mut active = ACTIVE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if active.players.contains(&player) || active.positions.contains(&pos) { return None; }
        active.players.insert(player);
        active.positions.insert(pos);
        Some(Self { player, pos, companion: None })
    }

    fn reserve_companion(&mut self, pos: Option<Pos>) -> bool {
        let Some(pos) = pos.filter(|pos| *pos != self.pos) else { return true };
        let mut active = ACTIVE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if !active.positions.insert(pos) { return false; }
        self.companion = Some(pos);
        true
    }
}

impl Drop for ContributionGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        active.players.remove(&self.player);
        active.positions.remove(&self.pos);
        if let Some(pos) = self.companion { active.positions.remove(&pos); }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContributionRequest {
    pub pos: Pos,
    pub order: u32,
    pub origin: Pos,
    pub repair: bool,
}

impl From<GhostTarget> for ContributionRequest {
    fn from(target: GhostTarget) -> Self {
        Self {
            pos: target.pos,
            order: target.order,
            origin: target.origin,
            repair: target.repair,
        }
    }
}

pub(crate) enum Validation {
    Refused,
    Needed(String),
    Ready {
        camp: (u128, String),
        target: Target,
    },
}

impl Validation {
    pub(crate) fn needed_message(item: &str) -> Text {
        let (namespace, path) = item.split_once(':').unwrap_or(("minecraft", item));
        let name = Text::translate_with_fallback(
            &format!("block.{namespace}.{path}"),
            crate::core::modules::item_name(item),
            Vec::new(),
        );
        lang::trt(
            "screen.foundry_settlements.wo_needs",
            "Needs %s %s",
            vec![Text::literal("1"), name],
        )
    }
}

fn aimed(pos: Pos, eye: [f64; 3], dir: [f64; 3], limit: f64) -> bool {
    if !limit.is_finite() || limit <= 0.0 || eye.iter().chain(dir.iter()).any(|v| !v.is_finite()) {
        return false;
    }
    let min = std::array::from_fn(|i| (f64::from(pos[i]) - eye[i]) as f32);
    let max = std::array::from_fn(|i| min[i] + 1.0);
    let dir = dir.map(|v| v as f32);
    crate::core::hitboxes::ray_aabb([0.0; 3], dir, min, max, limit as f32)
        .is_some_and(|t| t < limit as f32)
}

fn expected_item<'a>(camp: &'a Camp, ask: ContributionRequest) -> Option<&'a str> {
    if ask.repair {
        let ghost = camp.damage.get(ask.pos)?;
        (ask.order == 0 && ghost.building == ask.origin && !ghost.turned)
            .then_some(ghost.item.as_deref())
            .flatten()
    } else {
        let order = camp.orders.iter().find(|o| {
            o.id == ask.order
                && o.origin == ask.origin
                && !o.done
                && !o.ghosts
                && o.kind != crate::core::construction::Kind::Remove
        })?;
        order
            .blueprint
            .parts
            .iter()
            .enumerate()
            .find(|(i, _)| order.part_pos(*i) == ask.pos)
            .map(|(_, part)| part.item.as_str())
    }
}

fn decide(
    camp: &Camp,
    player: u128,
    ask: ContributionRequest,
    cell: &CellState,
    held: Option<&str>,
) -> Validation {
    let Some(item) = expected_item(camp, ask) else {
        return Validation::Refused;
    };
    let Decision::Place(target) =
        build_contribution::decide(camp, player, ask.pos, cell, Some(item))
    else {
        return Validation::Refused;
    };
    if target.repair != ask.repair || (!ask.repair && target.order != Some(ask.order)) {
        return Validation::Refused;
    }
    if held != Some(target.item.as_str()) {
        return Validation::Needed(target.item);
    }
    Validation::Ready {
        camp: (camp.owner, camp.name.clone()),
        target,
    }
}

pub(crate) fn validate(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    ask: ContributionRequest,
) -> Validation {
    if player.is_fake(&*host) != Some(false) || player.entity().is_alive(&*host) != Some(true) {
        return Validation::Refused;
    }
    let Some(level) = player
        .level(&*host)
        .filter(|&level| host.level(DIMENSION) == Some(level))
    else {
        return Validation::Refused;
    };
    let entity = player.entity();
    let Some(eye) = entity.eye_position(&*host) else {
        return Validation::Refused;
    };
    let Some([yaw, pitch]) = entity.rotation(&*host) else {
        return Validation::Refused;
    };
    let (yaw, pitch) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let dir = [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let Some(mut limit) = host
        .living(entity)
        .and_then(|living| living.attribute_value(&*host, "minecraft:block_interaction_range"))
    else {
        return Validation::Refused;
    };
    if !limit.is_finite() || limit <= 0.0 {
        return Validation::Refused;
    }
    let end = std::array::from_fn(|i| eye[i] + dir[i] * limit);
    match level.clip(
        &*host,
        eye,
        end,
        ClipBlock::Outline,
        ClipFluid::None,
        CollisionContext::Entity(entity),
    ) {
        Ok(ClipOutcome::Hit(hit)) => {
            limit = limit.min(
                ((hit.location[0] - eye[0]).powi(2)
                    + (hit.location[1] - eye[1]).powi(2)
                    + (hit.location[2] - eye[2]).powi(2))
                .sqrt(),
            );
        }
        Ok(ClipOutcome::Miss) => {}
        _ => return Validation::Refused,
    }
    if !aimed(ask.pos, eye, dir, limit) {
        return Validation::Refused;
    }
    let held = host.living(entity).and_then(|living| {
        living
            .with_hand_item(&*host, Hand::Main, |v| v.project())
            .flatten()
    });
    let held_id = held
        .as_ref()
        .filter(|stack| stack.count() > 0)
        .and_then(|stack| stack.item().id(&*host))
        .map(str::to_owned);
    let cell = world::cell_state(host, level, ask.pos);
    with_state(|state| {
        state
            .camps
            .iter()
            .map(|camp| decide(camp, player.uuid(), ask, &cell, held_id.as_deref()))
            .find(|v| !matches!(v, Validation::Refused))
            .unwrap_or(Validation::Refused)
    })
}

fn live_target(camp: &Camp, player: u128, ask: ContributionRequest, target: &Target) -> bool {
    matches!(decide(camp, player, ask, &CellState::Air, Some(&target.item)), Validation::Ready { target: current, .. } if current == *target)
}

trait RefundTransport<T> {
    fn give(&mut self, stack: T) -> Result<Option<T>, ()>;
    fn drop(&mut self, stack: T) -> Result<Option<T>, ()>;
}

fn refund_fallback<T: Clone>(transport: &mut impl RefundTransport<T>, stack: T) -> Option<T> {
    let rest = match transport.give(stack.clone()) {
        Ok(None) => return None,
        Ok(Some(rest)) => rest,
        Err(()) => stack,
    };
    match transport.drop(rest.clone()) {
        Ok(remainder) => remainder,
        Err(()) => Some(rest),
    }
}

struct PlayerRefund<'a> {
    host: &'a mut dyn ServerHost,
    player: PlayerRef,
}

impl RefundTransport<ItemStack> for PlayerRefund<'_> {
    fn give(&mut self, stack: ItemStack) -> Result<Option<ItemStack>, ()> {
        self.player.give_stack(self.host, stack).map_err(|_| ())
    }
    fn drop(&mut self, stack: ItemStack) -> Result<Option<ItemStack>, ()> {
        self.player.drop_stack(self.host, stack, false).map_err(|_| ())
    }
}

fn refund(host: &mut dyn ServerHost, player: PlayerRef, slot: u32, stack: ItemStack) -> Option<ItemStack> {
    let entity = player.entity();
    let Some(level) = player.level(&*host) else { return Some(stack) };
    if entity.is_alive(&*host) != Some(true) || entity.level(&*host) != Some(level) || entity.position(&*host).is_none() {
        return Some(stack);
    }
    let current = player.with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project())).flatten();
    let restored = match current {
        None => Some(stack.clone()),
        Some(mut held) if ItemResource::of(&held) == ItemResource::of(&stack) => {
            if held.set_count(held.count() + 1).is_ok() { Some(held) } else { None }
        }
        _ => None,
    };
    if restored.is_some_and(|s| player.set_inventory_slot(host, slot, Some(s)).is_ok()) {
        return None;
    }
    refund_fallback(&mut PlayerRefund { host, player }, stack)
}

#[must_use]
pub(crate) struct ContributionResult {
    pub validation: Validation,
    pub undelivered: Option<Compound>,
}

pub(crate) fn contribute(host: &mut dyn ServerHost, player: PlayerRef, ask: ContributionRequest) -> ContributionResult {
    let Some(mut guard) = ContributionGuard::acquire(player.uuid(), ask.pos) else {
        return ContributionResult { validation: Validation::Refused, undelivered: None };
    };
    if !enabled() { return ContributionResult { validation: Validation::Refused, undelivered: None }; }
    if super::contribution_refunds::pending(player.uuid()) || !with_state(|s| s.loaded) {
        return ContributionResult { validation: Validation::Refused, undelivered: None };
    }
    let mut undelivered = None;
    let validation = contribute_inner(host, player, ask, &mut undelivered, &mut guard);
    if let Some(raw) = undelivered.take() {
        undelivered = super::contribution_refunds::queue(player.uuid(), raw).err();
    }
    ContributionResult { validation, undelivered }
}

fn contribute_inner(host: &mut dyn ServerHost, player: PlayerRef, ask: ContributionRequest, undelivered: &mut Option<Compound>, guard: &mut ContributionGuard) -> Validation {
    let (camp, target) = match validate(host, player, ask) {
        Validation::Ready { camp, target } => (camp, target),
        other => return other,
    };
    let Some(level) = player.level(&*host) else { return Validation::Refused };
    if player.may_build(&*host) != Some(true) { return Validation::Refused; }
    let Some(state) = world::exact_build_state(host, level, ask.pos, &target.block, target.turn.map(|t| f32::from(t) * 90.0), &target.props) else { return Validation::Refused };
    let mut facing = None;
    if let Some(meta) = host.block_states().metadata() {
        let _ = state.visit_properties(&*meta, &mut |key, value| {
            if key == "facing" {
                facing = match value { "south" => Some(0), "west" => Some(1), "north" => Some(2), "east" => Some(3), _ => None };
            }
        });
    }
    let companion = crate::core::blueprint::second_half(&target.block, ask.pos, facing);
    let second = companion.map(|v| v.0);
    if !guard.reserve_companion(second) { return Validation::Refused; }
    let permitted = with_state(|s| s.camps.iter().find(|c| (c.owner, &c.name) == (camp.0, &camp.1)).is_some_and(|c| {
        live_target(c, player.uuid(), ask, &target) && second.is_none_or(|p| crate::core::claims::Claim::of(c).holds(p))
    }));
    if !permitted { return Validation::Refused; }
    for pos in std::iter::once(ask.pos).chain(second) {
        if !matches!(world::cell_state(host, level, pos), CellState::Air | CellState::Fluid)
            || world::exact_placement_probe(host, level, pos).is_err() { return Validation::Refused; }
        let min = pos.map(f64::from);
        let max = min.map(|v| v + 1.0);
        let mut occupied = false;
        if level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.is_alive(&*host) == Some(true) && host.living(e).is_some() { occupied = true; }
            std::ops::ControlFlow::Continue(())
        }).is_err() || occupied { return Validation::Refused; }
    }
    if level.can_survive(&*host, ask.pos, state) != Ok(true) { return Validation::Refused; }
    if !with_state(|s| s.camps.iter().find(|c| (c.owner, &c.name) == (camp.0, &camp.1)).is_some_and(|c| live_target(c, player.uuid(), ask, &target))) { return Validation::Refused; }
    let Some(slot) = player.selected_slot(&*host).map(|slot| slot as u32) else { return Validation::Refused };
    let Some(mut stack) = player.with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project())).flatten() else { return Validation::Refused };
    if stack.count() == 0 || stack.item().id(&*host) != Some(target.item.as_str()) { return Validation::Refused; }
    let creative = player.is_creative(&*host) == Some(true);
    let mut one = stack.clone();
    if one.set_count(1).is_err() { return Validation::Refused; }
    let Some(raw) = one.to_nbt(&*host) else { return Validation::Refused };
    if !creative {
        let left = stack.count() - 1;
        let remaining = if left == 0 { None } else if stack.set_count(left).is_ok() { Some(stack) } else { return Validation::Refused };
        if player.set_inventory_slot(host, slot, remaining).is_err() { return Validation::Refused; }
    }
    world::intend_state(&*host, ask.pos, state);
    let outcome = player.place_block(host, level, ask.pos, state, BlockFace::Up, true);
    let placed = match &outcome {
        Ok(()) => true,
        Err(PlayerWorldRefusal::Unchanged) => {
            if !creative && refund(host, player, slot, one.clone()).is_some() { *undelivered = Some(raw.clone()); }
            level.block_state(&*host, ask.pos) == Some(state) && companion.is_none_or(|(pos, key, value)| {
                host.block_states().metadata().and_then(|meta| meta.with(state, key, value).ok())
                    .is_some_and(|expected| level.block_state(&*host, pos) == Some(expected))
            })
        }
        Err(_) => {
            if !creative && refund(host, player, slot, one).is_some() { *undelivered = Some(raw); }
            false
        }
    };
    if !placed { return Validation::Refused; }
    with_state(|s| {
        if let Some(c) = s.camps.iter_mut().find(|c| (c.owner, &c.name) == (camp.0, &camp.1) && live_target(c, player.uuid(), ask, &target)) {
            build_contribution::placed(c, &target);
            s.dirty = true;
        }
    });
    if outcome.is_ok() {
        if let Some(sound) = host.block_states().sound(state) {
            let (volume, pitch) = crate::core::construction::place_sound_levels(sound.volume, sound.pitch);
            let at = ask.pos.map(|v| f64::from(v) + 0.5);
            level.play_sound(host, sound.place.as_str(), at, SoundSource::Blocks, volume, pitch, None);
        }
    }
    Validation::Ready { camp, target }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::{Blueprint, Part};

    #[test]
    fn disabled_handler_never_runs_dispatch() {
        let mut called = false;
        assert_eq!(when_enabled(false, || { called = true; }), None);
        assert!(!called);
        assert_eq!(when_enabled(true, || 7), Some(7));
    }

    fn setup() -> (Camp, ContributionRequest) {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let blueprint = Blueprint {
            name: "wall".into(),
            parts: vec![Part {
                at: [0, 0, 0],
                block: "minecraft:stone".into(),
                item: "minecraft:stone".into(),
                facing: None,
                props: Vec::new(),
            }],
            style: None,
            graves: Vec::new(),
            volume: None,
        };
        let pos = [2, 64, 0];
        let order = camp
            .place_order(blueprint, pos, 0, None, &[], None)
            .unwrap();
        (
            camp,
            ContributionRequest {
                pos,
                order,
                origin: pos,
                repair: false,
            },
        )
    }

    #[test]
    fn validates_live_identity_permission_item_and_cell() {
        let (mut camp, ask) = setup();
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")),
            Validation::Ready { .. }
        ));
        assert!(
            matches!(decide(&camp, 1, ask, &CellState::Air, None), Validation::Needed(item) if item == "minecraft:stone")
        );
        assert!(matches!(
            decide(&camp, 2, ask, &CellState::Air, None),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    origin: [0; 3],
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    repair: true,
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ask,
                &CellState::Solid {
                    id: "minecraft:stone".into(),
                    container: false
                },
                None
            ),
            Validation::Refused
        ));
        camp.orders[0].done = true;
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, None),
            Validation::Refused
        ));
    }

    #[test]
    fn ray_requires_reach_and_rejects_obstruction() {
        let pos = [2, 64, 0];
        let eye = [0.5, 64.5, 0.5];
        assert!(aimed(pos, eye, [1.0, 0.0, 0.0], 4.5));
        assert!(!aimed(pos, eye, [1.0, 0.0, 0.0], 1.0));
        assert!(!aimed(pos, eye, [0.0, 0.0, 1.0], 4.5));
    }

    #[test]
    fn repair_requires_current_damage_and_building_identity() {
        let (mut camp, order) = setup();
        camp.orders[0].done = true;
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = crate::core::damage::Seen {
            pos: order.pos,
            block: "minecraft:stone".into(),
            props: Vec::new(),
            turned: false,
        };
        assert!(camp.record_removed(order.pos, vec![seen], 0));
        let ask = ContributionRequest {
            order: 0,
            repair: true,
            ..order
        };
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")),
            Validation::Ready { .. }
        ));
        assert!(matches!(
            decide(
                &camp,
                1,
                ContributionRequest {
                    origin: [99; 3],
                    ..ask
                },
                &CellState::Air,
                None
            ),
            Validation::Refused
        ));
        camp.settle_ghost(ask.pos);
        assert!(matches!(
            decide(&camp, 1, ask, &CellState::Air, None),
            Validation::Refused
        ));
    }

    #[test]
    fn canceled_order_is_no_longer_the_live_target() {
        let (mut camp, ask) = setup();
        let Validation::Ready { target, .. } = decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")) else { panic!("expected target") };
        assert!(live_target(&camp, 1, ask, &target));
        camp.orders.clear();
        assert!(!live_target(&camp, 1, ask, &target));
    }

    #[test]
    fn guard_rejects_reentrant_player_and_position_then_releases() {
        let pos = [1937, 64, 2119];
        let mut guard = ContributionGuard::acquire(0x294001, pos).unwrap();
        let companion = [1937, 65, 2119];
        assert!(guard.reserve_companion(Some(companion)));
        assert!(ContributionGuard::acquire(0x294001, [1938, 64, 2119]).is_none());
        assert!(ContributionGuard::acquire(0x294002, pos).is_none());
        assert!(ContributionGuard::acquire(0x294002, companion).is_none());
        drop(guard);
        assert!(ContributionGuard::acquire(0x294002, pos).is_some());
    }

    #[test]
    fn reentered_request_and_companion_collision_refuse_before_host_access() {
        let mut host = mod_api::testing::FakeHost::new();
        host.join(0x294101, 101);
        host.join(0x294102, 102);
        let first = host.player(0x294101).unwrap();
        let second = host.player(0x294102).unwrap();
        let (_, mut ask) = setup();
        ask.pos = [2937, 64, 2119];
        let companion = [2937, 65, 2119];
        let mut active = ContributionGuard::acquire(first.uuid(), ask.pos).unwrap();
        assert!(active.reserve_companion(Some(companion)));
        let nested = contribute(&mut host, first, ask);
        assert!(matches!(nested.validation, Validation::Refused));
        assert!(nested.undelivered.is_none());
        let collision = contribute(&mut host, second, ContributionRequest { pos: companion, ..ask });
        assert!(matches!(collision.validation, Validation::Refused));
        assert!(collision.undelivered.is_none());
    }

    #[test]
    fn door_companion_is_the_upper_cell() {
        assert_eq!(crate::core::blueprint::second_half("minecraft:oak_door", [2, 64, 0], Some(3)).map(|v| v.0), Some([2, 65, 0]));
    }

    #[test]
    fn rejected_refund_retains_exact_payload_and_partial_remainder() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct Stack { count: u32, component: &'static str }
        struct Refuse { partial: bool }
        impl RefundTransport<Stack> for Refuse {
            fn give(&mut self, mut stack: Stack) -> Result<Option<Stack>, ()> {
                if !self.partial { return Err(()); }
                stack.count -= 1;
                Ok(Some(stack))
            }
            fn drop(&mut self, _stack: Stack) -> Result<Option<Stack>, ()> { Err(()) }
        }
        let stack = Stack { count: 2, component: "custom component" };
        assert_eq!(refund_fallback(&mut Refuse { partial: false }, stack.clone()), Some(stack.clone()));
        assert_eq!(refund_fallback(&mut Refuse { partial: true }, stack), Some(Stack { count: 1, component: "custom component" }));
    }
}
