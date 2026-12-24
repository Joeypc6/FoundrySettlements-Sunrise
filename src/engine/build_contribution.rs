use super::state::with_state;
use super::{lang, preview::GhostTarget, world, DIMENSION};
use crate::core::build_contribution::{self, Decision, Target};
use crate::core::build_menu::{self, EntryTarget};
use crate::core::camp::Camp;
use crate::core::placement::CellState;
use crate::core::Pos;
use mod_api::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static CLIENT_ENABLED: AtomicBool = AtomicBool::new(false);
/// The value last sent to each player.
static SENT: Mutex<BTreeMap<u128, bool>> = Mutex::new(BTreeMap::new());
static TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<bool>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static INBOX: Mutex<Inbox<Session>> = Mutex::new(Inbox::new());

/// The login (entity id) and level a request was sent from; a request from any other is stale.
type Session = (u32, LevelRef);

/// Requests waiting for the next tick: one per player, the newest, in arrival order.
struct Inbox<S> {
    waiting: Vec<(u128, S, ContributionRequest)>,
    last_id: BTreeMap<u128, u64>,
}

impl<S> Inbox<S> {
    const fn new() -> Self {
        Self { waiting: Vec::new(), last_id: BTreeMap::new() }
    }

    /// False for a replay: the ids of one login only grow.
    fn push(&mut self, player: u128, session: S, id: u64, ask: ContributionRequest) -> bool {
        if self.last_id.get(&player).is_some_and(|&last| id <= last) { return false; }
        self.last_id.insert(player, id);
        // A question never replaces a contribution waiting for the same tick: it only answers Needs.
        if ask.ask_only && self.waiting.iter().any(|(waiting, _, pending)| *waiting == player && !pending.ask_only) { return true; }
        self.waiting.retain(|(waiting, ..)| *waiting != player);
        self.waiting.push((player, session, ask));
        true
    }

    fn forget(&mut self, player: u128) {
        self.waiting.retain(|(waiting, ..)| *waiting != player);
        self.last_id.remove(&player);
    }
}

fn inbox() -> std::sync::MutexGuard<'static, Inbox<Session>> {
    INBOX.lock().unwrap_or_else(|e| e.into_inner())
}

/// The waiting requests whose player is still here, in the session that sent them.
fn due<S: PartialEq, P>(waiting: Vec<(u128, S, ContributionRequest)>, mut current: impl FnMut(u128) -> Option<(S, P)>) -> Vec<(P, ContributionRequest)> {
    waiting.into_iter()
        .filter_map(|(player, session, ask)| current(player).filter(|(now, _)| *now == session).map(|(_, p)| (p, ask)))
        .collect()
}

fn session(host: &dyn ServerHost, player: PlayerRef) -> Option<Session> {
    Some((player.body(host)?.entity().id().get(), player.level(host)?))
}

/// The packet side: it only reads the host and queues, since the game is busy with this player's turn.
fn receive(host: &dyn ServerHost, player: PlayerRef, json: &str) -> Result<(), String> {
    let (id, ask): (u64, ContributionRequest) = ::serde_json::from_str(json).map_err(|e| e.to_string())?;
    let Some(session) = session(host, player) else { return Ok(()) };
    // A replayed or stale id is dropped without a reply: the sender is the only one who could read it.
    let _ = inbox().push(player.uuid(), session, id, ask);
    Ok(())
}

/// Runs what arrived since the last tick, checking everything again.
pub fn drain(host: &mut dyn ServerHost) {
    let waiting = std::mem::take(&mut inbox().waiting);
    let asks = due(waiting, |uuid| {
        let player = host.player(uuid)?;
        if player.body(&*host)?.entity().is_alive(&*host) != Some(true) { return None; }
        Some((session(&*host, player)?, player))
    });
    for (player, ask) in asks {
        if let Validation::Needed(item) = contribute(host, player, ask).validation {
            let _ = player.action_bar(host, Validation::needed_message(&item));
        }
    }
}

pub fn forget(player: u128) {
    inbox().forget(player);
    sent().remove(&player);
}

fn sent() -> std::sync::MutexGuard<'static, BTreeMap<u128, bool>> {
    SENT.lock().unwrap_or_else(|e| e.into_inner())
}

fn packet(target: GhostTarget, ask_only: bool) -> ::serde_json::Result<String> {
    let ask = ContributionRequest { ask_only, ..target.into() };
    ::serde_json::to_string(&(NEXT_ID.fetch_add(1, Ordering::Relaxed), ask))
}

fn send(host: &mut dyn ClientHost, target: GhostTarget, ask_only: bool) -> bool {
    match (TO_SERVER.get(), packet(target, ask_only)) {
        (Some(token), Ok(json)) => token.send(host, &json).is_ok(),
        _ => false,
    }
}

fn enabled() -> bool {
    with_state(|state| state.loaded && state.rules.ghost_contribute)
}

fn when_enabled<T>(enabled: bool, f: impl FnOnce() -> T) -> Option<T> {
    enabled.then(f)
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    // "2": the request carries an id since the tick queue; an older build is refused at login, not kicked on a click.
    let mut reg = payloads.registrar("2");
    let request = reg.play_to_server_typed::<String>(PayloadId("foundry_settlements:ghost_contribute".into()), |json, cx| {
        if when_enabled(enabled(), || ()).is_none() { return Ok(()); }
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        receive(&*host, player, &json)
    });
    let sync = reg.play_to_client_typed::<bool>(PayloadId("foundry_settlements:ghost_contribute_cfg".into()), |value, _cx| {
        CLIENT_ENABLED.store(value, Ordering::Release);
        Ok(())
    });
    let _ = TO_SERVER.set(request);
    let _ = TO_CLIENT.set(sync);
}

/// Whether this player's client should intercept Use: an owed refund would refuse every contribution.
fn enabled_for(uuid: u128) -> bool {
    enabled() && !super::contribution_refunds::pending(uuid)
}

/// Records the player's value; true when it must be sent.
fn record(sent: &mut BTreeMap<u128, bool>, uuid: u128, value: bool, resend: bool) -> bool {
    sent.insert(uuid, value) != Some(value) || resend
}

pub fn publish(host: &mut dyn ServerHost, time: u64) {
    super::contribution_refunds::retry_all(host);
    let Some(token) = TO_CLIENT.get() else { return };
    for player in host.players().server_players() {
        let value = enabled_for(player.uuid());
        if record(&mut sent(), player.uuid(), value, time % 40 == 0) {
            let _ = token.send(host, player, &value);
        }
    }
}

pub fn sync_player(host: &mut dyn ServerHost, uuid: u128) {
    let value = enabled_for(uuid);
    if let (Some(token), Some(player)) = (TO_CLIENT.get(), host.player(uuid)) {
        record(&mut sent(), uuid, value, true);
        let _ = token.send(host, player, &value);
    }
}

pub fn clear_client() {
    CLIENT_ENABLED.store(false, Ordering::Release);
    hold().release();
}
pub fn reset() {
    sent().clear();
    *inbox() = Inbox::new();
}

/// What one Use attempt looks like to the client.
#[derive(Clone, Copy)]
struct Press<'a> {
    attempt: InteractionAttempt,
    ghost: Option<GhostTarget>,
    /// Whether the server could still place into the ghost's cell.
    cell_open: bool,
    held: Option<&'a str>,
    offhand: Option<&'a str>,
    needed: Option<&'a str>,
    /// The block under the crosshair; None when the ray hits nothing.
    aim: Option<Aim>,
    /// The player's look as a quarter turn (0 south, 1 west), which lays a bed's head.
    turn: u8,
    may_build: bool,
    /// The item just contributed, if this click could be its double-click.
    just_filled: Option<&'a str>,
}

#[derive(Clone, Copy)]
struct Aim {
    pos: Pos,
    face: [i32; 3],
    replaceable: bool,
    /// Vanilla's click uses this block and places nothing.
    opens: bool,
}

/// Whether vanilla's Use on this block acts on the block itself.
fn opens_on_use(id: &str) -> bool {
    let short = crate::core::short(id);
    if matches!(short, "iron_door" | "iron_trapdoor") { return false; }
    ["_door", "_trapdoor", "_fence_gate", "_button", "_bed", "chest", "shulker_box", "_sign", "anvil", "flower_pot"].iter().any(|end| short.ends_with(end))
        || short.starts_with("potted_")
        || short.starts_with("hut_")
        || matches!(
            short,
            "barrel" | "furnace" | "blast_furnace" | "smoker" | "crafting_table" | "crafter" | "smithing_table" | "stonecutter"
                | "cartography_table" | "loom" | "grindstone" | "enchanting_table" | "brewing_stand" | "beacon" | "hopper"
                | "dispenser" | "dropper" | "lever" | "repeater" | "comparator" | "daylight_detector" | "note_block"
                | "lectern"
        )
}

/// Whether vanilla's click with a wrong block could put it into the ghost's cell.
fn lands_in_ghost(press: Press, ghost: GhostTarget) -> bool {
    let Some(held) = press.held else { return false };
    match press.aim {
        // Nothing behind: keep the click, unless an offhand shield or food wants it.
        None => press.offhand.is_none_or(catalogue_item),
        Some(aim) if aim.opens => false,
        Some(aim) => {
            let cell = crate::core::preview::placement_cell(aim.pos, aim.face, aim.replaceable);
            cell == ghost.pos || crate::core::blueprint::companions(held, cell, Some(press.turn)).iter().any(|(other, ..)| *other == ghost.pos)
        }
    }
}

/// Whether a ghost's cell holding this block is still fillable: the server reads it as fluid or air.
fn open_cell(id: &str, air: bool, replaceable: bool) -> bool {
    matches!(id, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column" | "minecraft:fire" | "minecraft:soul_fire")
        || crate::core::reads_as_air(id, air, replaceable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UseAction {
    Pass,
    /// Ask the server what this ghost needs, and still let vanilla act.
    Ask(GhostTarget),
    /// A wrong block: cancel it so it can't land in the ghost, and ask what the ghost needs.
    Refuse(GhostTarget),
    /// Cancel it and ask the server to place this ghost's block.
    Contribute(GhostTarget),
    /// A repeat of an intercepted hold: vanilla must not use the item.
    Swallow,
}

/// Whether the press is a contribution; anything else in either hand (food, bow, shield, tools) keeps its use.
fn intercepts(press: Press) -> bool {
    press.attempt == InteractionAttempt::Press
        && press.ghost.is_some()
        && press.may_build
        // A block standing in the ghost cell (chest, torch, slab) keeps the click, wherever it points.
        && press.cell_open
        // No needed item: the server can never fill this ghost.
        && press.needed.is_some_and(|needed| {
            // The server only reads the main hand, so an offhand item keeps its own use.
            press.held.map_or(press.offhand.is_none(), |held| held == needed || catalogue_item(held))
        })
}

/// Whether an intercepted press is still held.
#[derive(Default)]
struct HoldLatch(bool);

impl HoldLatch {
    const fn new() -> Self {
        Self(false)
    }

    fn on_use(&mut self, press: Press) -> UseAction {
        let action = match press.attempt {
            InteractionAttempt::Press => {
                let double_click = press.just_filled.is_some_and(|filled| {
                    press.held.or(press.offhand).is_some_and(|item| item == filled || catalogue_item(item))
                });
                match press.ghost.filter(|_| intercepts(press)) {
                    Some(ghost) if press.held.is_some() && press.held == press.needed => UseAction::Contribute(ghost),
                    Some(ghost) if lands_in_ghost(press, ghost) => UseAction::Refuse(ghost),
                    _ if double_click => UseAction::Swallow,
                    Some(ghost) => UseAction::Ask(ghost),
                    None => UseAction::Pass,
                }
            }
            _ if self.0 => UseAction::Swallow,
            _ => UseAction::Pass,
        };
        if press.attempt == InteractionAttempt::Press {
            self.0 = matches!(action, UseAction::Contribute(_) | UseAction::Refuse(_) | UseAction::Swallow);
        }
        action
    }

    fn release(&mut self) {
        self.0 = false;
    }

    /// `use_down` is None where the Use mapping can't be read, which keeps the hold.
    fn tick(&mut self, use_down: Option<bool>) {
        if use_down == Some(false) {
            self.release();
        }
    }
}

static HOLD: Mutex<HoldLatch> = Mutex::new(HoldLatch::new());

/// How long after a contribution a second click on or beside that cell counts as the same double-click.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(400);

/// The cell this client last contributed to.
struct Filled {
    pos: Pos,
    item: String,
    at: std::time::Instant,
}

static LAST_FILLED: Mutex<Option<Filled>> = Mutex::new(None);

/// The filled item, if within the window the click is on that cell or on a ghost next to it.
fn just_filled(filled: Option<&Filled>, aim: Option<Aim>, ghost: Option<Pos>, now: std::time::Instant) -> Option<&str> {
    let filled = filled.filter(|f| now.saturating_duration_since(f.at) < DOUBLE_CLICK)?;
    let on_cell = aim.is_some_and(|a| a.pos == filled.pos);
    // A chest or door behind the next ghost is still opened.
    let on_next = ghost.is_some_and(|g| (0..3).all(|i| (filled.pos[i] - g[i]).abs() <= 1)) && !aim.is_some_and(|a| a.opens);
    (on_cell || on_next).then_some(filled.item.as_str())
}

fn hold() -> std::sync::MutexGuard<'static, HoldLatch> {
    HOLD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ends an intercepted hold once Use is let go.
pub fn client_tick(host: &mut dyn ClientHost) {
    if !hold().0 {
        return;
    }
    let use_down = host.vanilla_key_mapping("key.use").and_then(|key| key.is_down(&*host)).ok();
    hold().tick(use_down);
}

/// Whether the build menu offers `item` as a single block, in any colony.
fn catalogue_item(item: &str) -> bool {
    static ITEMS: OnceLock<HashSet<String>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        build_menu::catalogue(&Camp::new(0, "", [0; 3]), |_| true)
            .into_iter()
            .filter_map(|e| match e.target {
                EntryTarget::Block { item, .. } => Some(item),
                _ => None,
            })
            .collect()
    }).contains(item)
}

fn ghost_cell_open(host: &dyn ClientHost, pos: Pos) -> bool {
    let Some(state) = host.local_player().and_then(|p| p.level(host)).and_then(|level| level.block_state(host, pos)) else { return false };
    let states = host.block_states();
    state.block().id(host).is_some_and(|id| open_cell(id, states.is_air(state) == Some(true), states.replaceable(state) == Some(true)))
}

fn hand_item(host: &dyn ClientHost, hand: Hand) -> Option<String> {
    let player = host.local_player()?;
    let stack = host.living(player.body(host)?.entity())?.with_hand_item(host, hand, |v| v.project())??;
    (stack.count() > 0).then(|| stack.item().id(host).map(str::to_owned)).flatten()
}

pub fn interaction_key(host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    if !CLIENT_ENABLED.load(Ordering::Acquire) || !host.playing() || event.key != InteractionKey::Use || event.hand != Hand::Main {
        return Flow::Continue;
    }
    // An entity under the crosshair is what the player is clicking.
    // Ghosts with an occupied cell or nothing to give are skipped while picking, so they never hide a
    // fillable ghost behind them.
    let ghost = if matches!(host.crosshair_target(), Some(CrosshairTarget::Entity { .. })) {
        None
    } else {
        let view: &dyn ClientHost = &*host;
        super::preview::aimed_order_ghost(view, |g| ghost_cell_open(view, g.pos) && super::preview::needed_item(*g).is_some())
    };
    let cell_open = ghost.is_some_and(|g| ghost_cell_open(&*host, g.pos));
    let held = hand_item(&*host, Hand::Main);
    let offhand = hand_item(&*host, Hand::Off);
    let needed = ghost.and_then(super::preview::needed_item);
    let player = host.local_player();
    // Sneaking with an item in hand skips the block's own use.
    let sneaking = player.and_then(|p| p.is_secondary_use_active(&*host)) == Some(true);
    let may_build = player.and_then(|p| p.may_build(&*host)) != Some(false);
    let yaw = player.and_then(|p| p.body(&*host)).and_then(|b| b.entity().rotation(&*host)).map_or(0.0, |r| r[0]);
    let aim = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, state, hit }) => Some(Aim {
            pos: [pos.x, pos.y, pos.z],
            face: hit.face,
            replaceable: host.block_states().replaceable(state) == Some(true),
            opens: !sneaking && state.block().id(&*host).is_some_and(opens_on_use),
        }),
        _ => None,
    };
    let last_filled = LAST_FILLED.lock().unwrap_or_else(|e| e.into_inner());
    let press = Press {
        attempt: event.attempt,
        ghost,
        cell_open,
        held: held.as_deref(),
        offhand: offhand.as_deref(),
        needed: needed.as_deref(),
        aim,
        turn: (yaw / 90.0).round().rem_euclid(4.0) as u8,
        may_build,
        just_filled: just_filled(last_filled.as_ref(), aim, ghost.map(|g| g.pos), std::time::Instant::now()),
    };
    let action = hold().on_use(press);
    drop(last_filled);
    match action {
        UseAction::Pass => return Flow::Continue,
        UseAction::Ask(target) => {
            send(host, target, true);
            return Flow::Continue;
        }
        UseAction::Swallow => {}
        UseAction::Refuse(target) => {
            send(host, target, true);
        }
        UseAction::Contribute(target) => {
            if !send(host, target, false) {
                hold().release();
                return Flow::Continue;
            }
            *LAST_FILLED.lock().unwrap_or_else(|e| e.into_inner()) =
                needed.map(|item| Filled { pos: target.pos, item, at: std::time::Instant::now() });
        }
    }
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
    /// Only say what the ghost needs; never reserve, debit or place.
    pub ask_only: bool,
}

impl From<GhostTarget> for ContributionRequest {
    fn from(target: GhostTarget) -> Self {
        Self {
            pos: target.pos,
            order: target.order,
            origin: target.origin,
            repair: target.repair,
            ask_only: false,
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
        (ask.order == 0 && ghost.order_origin() == ask.origin && !ghost.turned)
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
    if ask.ask_only || held != Some(target.item.as_str()) {
        return Validation::Needed(target.item);
    }
    Validation::Ready {
        camp: (camp.owner, camp.name.clone()),
        target,
    }
}

/// Refuses a ghost contribution.
macro_rules! refuse {
    () => {{
        return Validation::Refused;
    }};
}

pub(crate) fn validate(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    ask: ContributionRequest,
) -> Validation {
    let Some(body) = player.body(&*host) else {
        refuse!();
    };
    if player.is_fake(&*host) != Some(false) || body.entity().is_alive(&*host) != Some(true) {
        refuse!();
    }
    let Some(level) = player
        .level(&*host)
        .filter(|&level| host.level(DIMENSION) == Some(level))
    else {
        refuse!();
    };
    let entity = body.entity();
    let Some(eye) = entity.eye_position(&*host) else {
        refuse!();
    };
    let Some([yaw, pitch]) = entity.rotation(&*host) else {
        refuse!();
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
        refuse!();
    };
    if !limit.is_finite() || limit <= 0.0 {
        refuse!();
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
        _ => refuse!(),
    }
    if !aimed(ask.pos, eye, dir, limit) {
        refuse!();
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
    let Some(entity) = player.body(&*host).map(|b| b.entity()) else { return Some(stack) };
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

/// The one item a contribution takes, and what stays in the slot.
fn split_one(mut stack: ItemStack) -> Option<(ItemStack, Option<ItemStack>)> {
    let left = stack.count().checked_sub(1)?;
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    let rest = if left == 0 {
        None
    } else {
        stack.set_count(left).ok()?;
        Some(stack)
    };
    Some((one, rest))
}

#[must_use]
pub(crate) struct ContributionResult {
    pub validation: Validation,
}

pub(crate) fn contribute(host: &mut dyn ServerHost, player: PlayerRef, ask: ContributionRequest) -> ContributionResult {
    let Some(mut guard) = ContributionGuard::acquire(player.uuid(), ask.pos) else {
        return ContributionResult { validation: Validation::Refused };
    };
    if !enabled() { return ContributionResult { validation: Validation::Refused }; }
    if super::contribution_refunds::pending(player.uuid()) || !with_state(|s| s.loaded) {
        return ContributionResult { validation: Validation::Refused };
    }
    let validation = contribute_inner(host, player, ask, &mut guard);
    ContributionResult { validation }
}

/// The world side of one contribution, once every check has passed.
trait Exchange {
    /// Takes the one item out of the player's slot.
    fn take(&mut self) -> bool;
    fn place(&mut self) -> Result<(), PlayerWorldRefusal>;
    /// Whether the order's block stands there after all.
    fn stands(&mut self) -> bool;
    /// Returns the item; false while some of it is still owed.
    fn give_back(&mut self) -> bool;
}

/// Some(true) if this placed the block, Some(false) if it already stood; `owed` is None in creative.
fn settle(exchange: &mut impl Exchange, player: u128, owed: Option<Compound>) -> Option<bool> {
    let pays = owed.is_some();
    if let Some(raw) = owed {
        if !super::contribution_refunds::reserve(player, raw) {
            log::debug!("foundry: ghost contribution refused: the item could not be reserved");
            return None;
        }
        if !exchange.take() {
            super::contribution_refunds::finish_reservation(player, true);
            log::debug!("foundry: ghost contribution refused: the item could not be taken");
            return None;
        }
    }
    let outcome = exchange.place();
    if pays {
        let settled = outcome.is_ok() || exchange.give_back();
        super::contribution_refunds::finish_reservation(player, settled);
    }
    match outcome {
        Ok(()) => Some(true),
        Err(PlayerWorldRefusal::Unchanged) => exchange.stands().then_some(false),
        Err(e) => {
            log::debug!("foundry: ghost contribution place_block refused: {e:?}");
            None
        }
    }
}

struct PlayerExchange<'a> {
    host: &'a mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    state: BlockState,
    companion: Option<(Pos, &'static str, &'static str)>,
    slot: u32,
    one: ItemStack,
    remaining: Option<ItemStack>,
}

impl Exchange for PlayerExchange<'_> {
    fn take(&mut self) -> bool {
        self.player.set_inventory_slot(self.host, self.slot, self.remaining.clone()).is_ok()
    }
    fn place(&mut self) -> Result<(), PlayerWorldRefusal> {
        world::intend_state(&*self.host, self.pos, self.state);
        self.player.place_block(self.host, self.level, self.pos, self.state, BlockFace::Up, true)
    }
    fn stands(&mut self) -> bool {
        let (host, level, state) = (&*self.host, self.level, self.state);
        level.block_state(host, self.pos) == Some(state) && self.companion.is_none_or(|(pos, key, value)| {
            host.block_states().metadata().and_then(|meta| meta.with(state, key, value).ok())
                .is_some_and(|expected| level.block_state(host, pos) == Some(expected))
        })
    }
    fn give_back(&mut self) -> bool {
        refund(self.host, self.player, self.slot, self.one.clone()).is_none()
    }
}

fn contribute_inner(host: &mut dyn ServerHost, player: PlayerRef, ask: ContributionRequest, guard: &mut ContributionGuard) -> Validation {
    let (camp, target) = match validate(host, player, ask) {
        Validation::Ready { camp, target } => (camp, target),
        other => return other,
    };
    let Some(level) = player.level(&*host) else { refuse!() };
    if player.may_build(&*host) != Some(true) { refuse!(); }
    // A click on a door's top or a bed's head ghost places from the first half.
    let pos = target.pos;
    let Some(state) = world::exact_build_state(host, level, pos, &target.block, target.turn.map(|t| f32::from(t) * 90.0), &target.props) else { refuse!() };
    let mut facing = None;
    if let Some(meta) = host.block_states().metadata() {
        let _ = state.visit_properties(&*meta, &mut |key, value| {
            if key == "facing" {
                facing = match value { "south" => Some(0), "west" => Some(1), "north" => Some(2), "east" => Some(3), _ => None };
            }
        });
    }
    let companion = crate::core::blueprint::second_half(&target.block, pos, facing);
    // A second half, or a big bed's other cells: all must be free.
    let others: Vec<Pos> = crate::core::blueprint::companions(&target.block, pos, facing).into_iter().map(|c| c.0).collect();
    if !guard.reserve_companion(Some(pos)) || !guard.reserve_companion(others.first().copied()) { refuse!(); }
    let permitted = with_state(|s| s.camps.iter().find(|c| (c.owner, &c.name) == (camp.0, &camp.1)).is_some_and(|c| {
        live_target(c, player.uuid(), ask, &target) && others.iter().all(|&p| crate::core::claims::Claim::of(c).holds(p))
    }));
    if !permitted { refuse!(); }
    for pos in std::iter::once(pos).chain(others.iter().copied()) {
        if !matches!(world::cell_state(host, level, pos), CellState::Air | CellState::Fluid) { refuse!(); }
        if let Err(reason) = world::exact_placement_probe(host, level, pos, log::Level::Debug) {
            log::debug!("foundry: ghost contribution refused: the probe at {pos:?} answered {reason:?}");
            return Validation::Refused;
        }
        let min = pos.map(f64::from);
        let max = min.map(|v| v + 1.0);
        let mut occupied = false;
        if level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.is_alive(&*host) == Some(true) && host.living(e).is_some() { occupied = true; }
            std::ops::ControlFlow::Continue(())
        }).is_err() || occupied { refuse!(); }
    }
    if level.can_survive(&*host, pos, state) != Ok(true) { refuse!(); }
    if !with_state(|s| s.camps.iter().find(|c| (c.owner, &c.name) == (camp.0, &camp.1)).is_some_and(|c| live_target(c, player.uuid(), ask, &target))) { refuse!(); }
    let Some(slot) = player.selected_slot(&*host).map(|slot| slot as u32) else { refuse!() };
    let Some(stack) = player.with_inventory(&*host, |inv| inv.get(slot).and_then(|v| v.project())).flatten() else { refuse!() };
    if stack.count() == 0 || stack.item().id(&*host) != Some(target.item.as_str()) { refuse!(); }
    let creative = player.is_creative(&*host) == Some(true);
    let Some((one, remaining)) = split_one(stack) else { refuse!() };
    let Some(raw) = one.to_nbt(&*host) else { refuse!() };
    let mut exchange = PlayerExchange { host: &mut *host, player, level, pos, state, companion, slot, one, remaining };
    let Some(fresh) = settle(&mut exchange, player.uuid(), (!creative).then_some(raw)) else { refuse!() };
    with_state(|s| {
        if let Some(c) = s.camps.iter_mut().find(|c| (c.owner, &c.name) == (camp.0, &camp.1) && live_target(c, player.uuid(), ask, &target)) {
            build_contribution::placed(c, &target);
            s.dirty = true;
        }
    });
    if fresh {
        if let Some(sound) = host.block_states().sound(state) {
            let (volume, pitch) = crate::core::construction::place_sound_levels(sound.volume, sound.pitch);
            let at = pos.map(|v| f64::from(v) + 0.5);
            level.play_sound(host, sound.place.as_str(), at, SoundSource::Blocks, volume, pitch, None);
        }
    }
    Validation::Ready { camp, target }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::blueprint::{Blueprint, Part};
    use mod_api::prelude::{ItemsHost, PlayersHost};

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
                ask_only: false,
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
    fn an_ask_only_request_with_the_needed_item_in_hand_only_answers_needs() {
        let (camp, ask) = setup();
        let ask = ContributionRequest { ask_only: true, ..ask };
        // `contribute_inner` returns on anything but Ready, before it reserves, takes or places.
        assert!(matches!(decide(&camp, 1, ask, &CellState::Air, Some("minecraft:stone")), Validation::Needed(item) if item == "minecraft:stone"));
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
        let collision = contribute(&mut host, second, ContributionRequest { pos: companion, ..ask });
        assert!(matches!(collision.validation, Validation::Refused));
    }

    #[test]
    fn door_companion_is_the_upper_cell() {
        assert_eq!(crate::core::blueprint::second_half("minecraft:oak_door", [2, 64, 0], Some(3)).map(|v| v.0), Some([2, 65, 0]));
    }

    fn ask_at(x: i32) -> ContributionRequest {
        ContributionRequest { pos: [x, 64, 0], order: 1, origin: [x, 64, 0], repair: false, ask_only: false }
    }

    #[test]
    fn the_queue_keeps_the_newest_per_player_drains_once_and_refuses_replays() {
        let mut inbox = Inbox::<u8>::new();
        assert!(inbox.push(1, 0, 1, ask_at(1)));
        assert!(inbox.push(2, 0, 2, ask_at(2)));
        assert!(inbox.push(1, 0, 3, ask_at(3)));
        assert!(!inbox.push(1, 0, 3, ask_at(4)), "a repeated id");
        assert!(!inbox.push(1, 0, 1, ask_at(4)), "an older id");
        let now = |uuid| Some((0u8, uuid));
        assert_eq!(due(std::mem::take(&mut inbox.waiting), now), vec![(2, ask_at(2)), (1, ask_at(3))]);
        assert!(due(std::mem::take(&mut inbox.waiting), now).is_empty());
        assert!(!inbox.push(1, 0, 3, ask_at(3)), "a resend after the drain");
        inbox.forget(1);
        assert!(inbox.push(1, 0, 1, ask_at(3)), "a new login counts from its own start");
        inbox.forget(1);
        assert!(inbox.waiting.is_empty(), "a disconnect drops the pending request");
    }

    #[test]
    fn a_question_in_the_same_tick_keeps_the_waiting_contribution() {
        let mut inbox = Inbox::<u8>::new();
        assert!(inbox.push(1, 0, 1, ask_at(1)));
        assert!(inbox.push(1, 0, 2, ContributionRequest { ask_only: true, ..ask_at(2) }));
        let now = |uuid| Some((0u8, uuid));
        assert_eq!(due(std::mem::take(&mut inbox.waiting), now), vec![(1, ask_at(1))]);
        assert!(inbox.push(1, 0, 3, ContributionRequest { ask_only: true, ..ask_at(3) }));
        assert!(inbox.push(1, 0, 4, ask_at(4)), "a contribution still replaces a waiting question");
        assert_eq!(due(std::mem::take(&mut inbox.waiting), now), vec![(1, ask_at(4))]);
    }

    #[test]
    fn a_missing_player_or_a_changed_session_is_skipped() {
        let mut inbox = Inbox::new();
        for player in 1..=4u128 {
            assert!(inbox.push(player, (10u32, "overworld"), 1, ask_at(player as i32)));
        }
        // 1 is gone or dead, 2 logged in again, 3 changed dimension, 4 is unchanged.
        let kept = due(std::mem::take(&mut inbox.waiting), |uuid| match uuid {
            1 => None,
            2 => Some(((11, "overworld"), uuid)),
            3 => Some(((10, "the_nether"), uuid)),
            _ => Some(((10, "overworld"), uuid)),
        });
        assert_eq!(kept, vec![(4, ask_at(4))]);
    }

    #[test]
    fn the_packet_side_only_reads_the_host_and_queues() {
        let mut host = mod_api::testing::FakeHost::new();
        let uuid = 0x294301;
        host.join(uuid, 301);
        let player = host.player(uuid).unwrap();
        let json = packet(GHOST, false).unwrap();
        // `receive` takes the host shared, so it can't write the world or an inventory.
        receive(&host, player, &json).unwrap();
        receive(&host, player, &json).unwrap();
        let queued: Vec<_> = inbox().waiting.iter().filter(|(p, ..)| *p == uuid).map(|(_, s, ask)| (s.0, *ask)).collect();
        assert_eq!(queued, vec![(301, ContributionRequest::from(GHOST))]);
        assert!(receive(&host, player, r#"[9,{"pos":[0,0,0],"order":1,"origin":[0,0,0],"repair":false,"ask_only":false,"extra":1}]"#).is_err());
        forget(uuid);
        assert!(inbox().waiting.iter().all(|(p, ..)| *p != uuid));
    }

    /// A player's items and the one cell, standing in for the world.
    struct FakeExchange {
        held: u32,
        answer: Result<(), PlayerWorldRefusal>,
        takes: bool,
        returns: bool,
        stands: bool,
        calls: Vec<&'static str>,
    }

    impl FakeExchange {
        fn new(answer: Result<(), PlayerWorldRefusal>) -> Self {
            Self { held: 1, answer, takes: true, returns: true, stands: false, calls: Vec::new() }
        }
    }

    impl Exchange for FakeExchange {
        fn take(&mut self) -> bool {
            self.calls.push("take");
            if self.takes { self.held -= 1; }
            self.takes
        }
        fn place(&mut self) -> Result<(), PlayerWorldRefusal> {
            self.calls.push("place");
            self.answer
        }
        fn stands(&mut self) -> bool {
            self.stands
        }
        fn give_back(&mut self) -> bool {
            self.calls.push("give_back");
            if self.returns { self.held += 1; }
            self.returns
        }
    }

    /// Runs `f` with a loaded colony state, which reservations need.
    fn with_loaded_state(f: impl FnOnce()) {
        let _q = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let was = with_state(|s| std::mem::replace(&mut s.loaded, true));
        f();
        with_state(|s| s.loaded = was);
    }

    #[test]
    fn a_refused_placement_refunds_in_full_releases_the_reservation_and_credits_nothing() {
        use super::super::contribution_refunds::{finish_reservation, pending, reserve};
        with_loaded_state(|| {
            let player = 0x294401;
            for refusal in [PlayerWorldRefusal::Canceled, PlayerWorldRefusal::NotLoaded { pos: [2, 64, 0] }, PlayerWorldRefusal::Unchanged] {
                let mut x = FakeExchange::new(Err(refusal));
                assert_eq!(settle(&mut x, player, Some(Compound::new())), None, "{refusal:?}");
                assert_eq!((x.held, x.calls.as_slice()), (1, ["take", "place", "give_back"].as_slice()));
                assert!(!pending(player), "{refusal:?}");
            }
            let mut x = FakeExchange::new(Ok(()));
            x.takes = false;
            assert_eq!(settle(&mut x, player, Some(Compound::new())), None);
            assert_eq!((x.held, x.calls.as_slice(), pending(player)), (1, ["take"].as_slice(), false));
            // An item still owed blocks the reservation: nothing is taken or placed.
            assert!(reserve(player, Compound::new()));
            let mut x = FakeExchange::new(Ok(()));
            assert_eq!(settle(&mut x, player, Some(Compound::new())), None);
            assert!(x.calls.is_empty() && x.held == 1);
            finish_reservation(player, true);
            // A refund with nowhere to go stays owed.
            let mut x = FakeExchange::new(Err(PlayerWorldRefusal::Canceled));
            x.returns = false;
            assert_eq!(settle(&mut x, player, Some(Compound::new())), None);
            assert!(pending(player));
            with_state(|s| s.contribution_refunds = Compound::new());
        });
    }

    #[test]
    fn a_placement_takes_once_and_a_block_already_there_is_refunded_and_creative_pays_nothing() {
        use super::super::contribution_refunds::pending;
        with_loaded_state(|| {
            let player = 0x294402;
            let mut x = FakeExchange::new(Ok(()));
            assert_eq!(settle(&mut x, player, Some(Compound::new())), Some(true));
            assert_eq!((x.held, pending(player)), (0, false));
            let mut x = FakeExchange::new(Err(PlayerWorldRefusal::Unchanged));
            x.stands = true;
            assert_eq!(settle(&mut x, player, Some(Compound::new())), Some(false));
            assert_eq!((x.held, pending(player)), (1, false));
            let mut x = FakeExchange::new(Err(PlayerWorldRefusal::Canceled));
            assert_eq!(settle(&mut x, player, None), None);
            assert_eq!((x.held, x.calls.as_slice()), (1, ["place"].as_slice()));
        });
    }

    #[test]
    fn two_players_and_two_requests_in_one_tick_debit_and_credit_one_cell_once() {
        use super::super::contribution_refunds::pending;
        with_loaded_state(|| {
            let (mut camp, ask) = setup();
            camp.permissions.set_rank(2, crate::core::permissions::Rank::Officer);
            camp.rt.build_supply.set_order(ask.order, vec![([1, 64, 0], "minecraft:stone".into(), 2)], Vec::new());
            for player in [1, 2] {
                assert!(matches!(decide(&camp, player, ask, &CellState::Air, Some("minecraft:stone")), Validation::Ready { .. }));
            }
            let mut inbox = Inbox::new();
            assert!(inbox.push(1, (), 1, ask));
            assert!(inbox.push(2, (), 1, ask));
            assert!(inbox.push(1, (), 2, ask));
            let due = due(std::mem::take(&mut inbox.waiting), |uuid| Some(((), uuid)));
            assert_eq!(due.len(), 2);
            let mut cell = CellState::Air;
            let mut debited = 0;
            for (player, ask) in due {
                let Validation::Ready { target, .. } = decide(&camp, player, ask, &cell, Some("minecraft:stone")) else { continue };
                let mut x = FakeExchange::new(Ok(()));
                assert_eq!(settle(&mut x, player, Some(Compound::new())), Some(true));
                debited += 1 - x.held;
                build_contribution::placed(&mut camp, &target);
                cell = CellState::Solid { id: target.block, container: false };
                assert!(!pending(player));
            }
            assert_eq!(debited, 1);
            assert_eq!(camp.rt.build_supply.reserved_at([1, 64, 0], "minecraft:stone"), 1);
        });
    }

    const GHOST: GhostTarget = GhostTarget { order: 7, origin: [2, 64, 0], repair: false, pos: [2, 64, 0] };

    fn press(held: Option<&'static str>) -> Press<'static> {
        Press {
            attempt: InteractionAttempt::Press,
            ghost: Some(GHOST),
            cell_open: true,
            held,
            offhand: None,
            needed: Some("minecraft:dirt"),
            aim: None,
            turn: 0,
            may_build: true,
            just_filled: None,
        }
    }

    /// A block right behind `GHOST`, clicked on the face that places into the ghost's cell.
    const BEHIND: Aim = Aim { pos: [3, 64, 0], face: [-1, 0, 0], replaceable: false, opens: false };

    #[test]
    fn empty_hands_ask_what_the_ghost_needs_and_keep_the_click() {
        let mut latch = HoldLatch::new();
        assert_eq!(latch.on_use(press(None)), UseAction::Ask(GHOST));
        // Not latched: the chest or door behind the ghost gets the click and its hold.
        assert_eq!(latch.on_use(repeat(None)), UseAction::Pass);
        // A block in hand still goes to the ghost in front of the chest.
        assert_eq!(HoldLatch::new().on_use(press(Some("minecraft:dirt"))), UseAction::Contribute(GHOST));
    }

    const FILLED: Option<&str> = Some("minecraft:oak_planks");

    #[test]
    fn a_quick_second_click_after_a_contribution_places_nothing() {
        let mut latch = HoldLatch::new();
        let second = Press { ghost: None, just_filled: FILLED, ..press(FILLED) };
        assert_eq!(latch.on_use(second), UseAction::Swallow);
        // Its hold stays swallowed too, until release.
        assert_eq!(latch.on_use(Press { attempt: InteractionAttempt::Held, ..second }), UseAction::Swallow);
        latch.release();
        // An offhand block would be placed by vanilla just the same.
        let offhand = Press { ghost: None, just_filled: FILLED, offhand: Some("minecraft:torch"), ..press(None) };
        assert_eq!(HoldLatch::new().on_use(offhand), UseAction::Swallow);
        // Empty hands may still open what they aim at (a just-built door or chest).
        assert_eq!(HoldLatch::new().on_use(Press { ghost: None, just_filled: FILLED, ..press(None) }), UseAction::Pass);
    }

    #[test]
    fn food_bow_and_shield_keep_their_use_right_after_a_contribution() {
        for item in ["minecraft:bread", "minecraft:bow", "minecraft:shield"] {
            let main = Press { ghost: None, just_filled: FILLED, ..press(Some(item)) };
            assert_eq!(HoldLatch::new().on_use(main), UseAction::Pass, "{item}");
            let offhand = Press { ghost: None, just_filled: FILLED, offhand: Some(item), ..press(None) };
            assert_eq!(HoldLatch::new().on_use(offhand), UseAction::Pass, "offhand {item}");
        }
    }

    #[test]
    fn a_quick_click_on_the_next_ghost_still_contributes() {
        let next = Press { just_filled: FILLED, ..press(Some("minecraft:dirt")) };
        assert_eq!(HoldLatch::new().on_use(next), UseAction::Contribute(GHOST));
    }

    #[test]
    fn the_double_click_covers_the_filled_cell_and_the_next_ghost_only_briefly() {
        let at = std::time::Instant::now();
        let filled = Filled { pos: [2, 64, 0], item: "minecraft:oak_planks".into(), at };
        let on = |pos, opens| Some(Aim { pos, opens, ..BEHIND });
        let f = Some(&filled);
        assert_eq!(just_filled(f, on([2, 64, 0], false), None, at), FILLED);
        assert_eq!(just_filled(f, on([5, 64, 0], false), Some([3, 64, 0]), at), FILLED, "the ghost next to it");
        assert_eq!(just_filled(f, None, Some([2, 65, 0]), at), FILLED);
        assert_eq!(just_filled(f, on([3, 64, 0], false), None, at), None, "an unrelated block beside it");
        assert_eq!(just_filled(f, on([5, 64, 0], true), Some([3, 64, 0]), at), None, "a chest behind the next ghost");
        assert_eq!(just_filled(f, None, Some([4, 64, 0]), at), None);
        assert_eq!(just_filled(f, on([2, 64, 0], false), None, at + DOUBLE_CLICK), None);
        assert_eq!(just_filled(None, on([2, 64, 0], false), None, at), None);
        // A chest beside the filled cell opens even with the same planks in hand.
        let chest = on([3, 64, 0], true);
        let click = Press { ghost: None, aim: chest, just_filled: just_filled(f, chest, None, at), ..press(FILLED) };
        assert_eq!(HoldLatch::new().on_use(click), UseAction::Pass);
    }

    #[test]
    fn a_wrong_block_with_a_chest_behind_the_ghost_opens_it_and_asks() {
        // Aimed on the face that would place into the ghost, which a chest never does.
        let chest = Press { aim: Some(Aim { opens: true, ..BEHIND }), ..press(Some("minecraft:chest")) };
        let mut latch = HoldLatch::new();
        assert_eq!(latch.on_use(chest), UseAction::Ask(GHOST));
        assert_eq!(latch.on_use(Press { attempt: InteractionAttempt::Held, ..chest }), UseAction::Pass);
    }

    #[test]
    fn a_wrong_block_is_kept_out_of_the_ghost_cell_only() {
        let wrong = press(Some("minecraft:chest"));
        let act = |p| HoldLatch::new().on_use(p);
        assert_eq!(act(wrong), UseAction::Refuse(GHOST), "air behind");
        assert_eq!(act(Press { aim: Some(BEHIND), ..wrong }), UseAction::Refuse(GHOST));
        assert_eq!(act(Press { aim: Some(Aim { face: [0, 1, 0], ..BEHIND }), ..wrong }), UseAction::Ask(GHOST), "placed elsewhere");
        let grass = Aim { pos: GHOST.pos, face: [0, 1, 0], replaceable: true, opens: false };
        assert_eq!(act(Press { aim: Some(grass), ..wrong }), UseAction::Refuse(GHOST), "grass in the ghost cell");
        // A door placed below the ghost reaches into it with its upper half.
        let below = Aim { pos: [2, 62, 0], face: [0, 1, 0], replaceable: false, opens: false };
        assert_eq!(act(Press { aim: Some(below), ..press(Some("minecraft:oak_door")) }), UseAction::Refuse(GHOST));
    }

    #[test]
    fn an_offhand_shield_behind_the_ghost_is_not_swallowed() {
        let shield = Press { offhand: Some("minecraft:shield"), ..press(Some("minecraft:chest")) };
        assert_eq!(HoldLatch::new().on_use(shield), UseAction::Ask(GHOST));
        let torch = Press { offhand: Some("minecraft:torch"), ..shield };
        assert_eq!(HoldLatch::new().on_use(torch), UseAction::Refuse(GHOST));
    }

    #[test]
    fn a_player_who_cannot_build_is_never_intercepted() {
        for held in [None, Some("minecraft:dirt"), Some("minecraft:chest")] {
            assert_eq!(HoldLatch::new().on_use(Press { may_build: false, ..press(held) }), UseAction::Pass, "{held:?}");
        }
    }

    #[test]
    fn a_lectern_opens_but_blocks_that_pass_a_wrong_block_do_not() {
        assert!(opens_on_use("minecraft:lectern"));
        // These pass Use on to the held block when they have nothing to do with it, so a wrong block could land in the ghost.
        for id in ["composter", "cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron", "jukebox", "chiseled_bookshelf", "bookshelf"] {
            assert!(!opens_on_use(&format!("minecraft:{id}")), "{id}");
        }
    }

    #[test]
    fn use_passes_on_a_removal_order_ghost() {
        let (mut camp, ask) = setup();
        camp.orders[0].kind = crate::core::construction::Kind::Remove;
        let ghost = crate::core::preview::of_order(&camp.orders[0], |_, _| false);
        let needed = ghost.item_at(ask.pos);
        assert_eq!(needed, None);
        for held in [None, Some("minecraft:stone"), Some("minecraft:chest")] {
            assert_eq!(HoldLatch::new().on_use(Press { needed, ..press(held) }), UseAction::Pass, "{held:?}");
        }
    }

    #[test]
    fn a_player_with_an_owed_refund_is_told_it_is_off() {
        use super::super::contribution_refunds::{finish_reservation, reserve};
        with_loaded_state(|| {
            let (player, other) = (0x294501, 0x294502);
            let (rule, held) = with_state(|s| (std::mem::replace(&mut s.rules.ghost_contribute, true), s.contribution_refunds_held.clone()));
            assert!(enabled_for(player), "no refund");
            with_state(|s| s.contribution_refunds_held.insert(format!("{player:032x}").as_str().into(), Tag::Int(1)));
            assert!(!enabled_for(player), "a held refund");
            assert!(enabled_for(other), "another player's refund");
            with_state(|s| s.contribution_refunds_held = held);
            assert!(reserve(player, Compound::new()));
            assert!(!enabled_for(player), "a refund in flight");
            finish_reservation(player, false);
            assert!(!enabled_for(player), "a queued refund");
            with_state(|s| {
                s.contribution_refunds = Compound::new();
                s.rules.ghost_contribute = false;
            });
            assert!(!enabled_for(player), "rule off");
            with_state(|s| s.rules.ghost_contribute = rule);
        });
    }

    #[test]
    fn a_value_is_sent_when_it_changes_or_is_due() {
        let mut sent = BTreeMap::new();
        assert!(record(&mut sent, 1, false, false), "first value");
        assert!(!record(&mut sent, 1, false, false));
        assert!(record(&mut sent, 1, true, false), "changed");
        assert!(record(&mut sent, 2, true, false), "per player");
        assert!(!record(&mut sent, 1, true, false));
        assert!(record(&mut sent, 1, true, true), "due");
    }

    #[test]
    fn an_unreadable_world_never_queues_reserves_takes_or_retries_a_contribution() {
        use super::super::contribution_refunds::{pending, reserve};
        with_loaded_state(|| {
            let player = 0x294503;
            let was = with_state(|s| (
                std::mem::replace(&mut s.loaded, false),
                std::mem::replace(&mut s.camps_unreadable, true),
                std::mem::replace(&mut s.rules.ghost_contribute, true),
            ));
            assert!(!enabled() && !enabled_for(player));
            assert_eq!(when_enabled(enabled(), || ()), None, "a request is never queued");
            let mut host = mod_api::testing::FakeHost::new();
            host.join(player, 503);
            let joined = host.player(player).unwrap();
            assert!(matches!(contribute(&mut host, joined, setup().1).validation, Validation::Refused));
            let mut x = FakeExchange::new(Ok(()));
            assert_eq!(settle(&mut x, player, Some(Compound::new())), None);
            assert!(x.calls.is_empty() && x.held == 1);
            assert!(!reserve(player, Compound::new()));
            assert!(!pending(player), "nothing is left to retry");
            with_state(|s| (s.loaded, s.camps_unreadable, s.rules.ghost_contribute) = was);
        });
    }

    #[test]
    fn doors_and_chests_open_on_use_but_iron_doors_and_stone_do_not() {
        for id in ["minecraft:oak_door", "minecraft:chest", "minecraft:barrel", "minecraft:copper_chest", "minecraft:lever"] {
            assert!(opens_on_use(id), "{id}");
        }
        for id in ["minecraft:iron_door", "minecraft:iron_trapdoor", "minecraft:stone", "minecraft:oak_planks"] {
            assert!(!opens_on_use(id), "{id}");
        }
    }

    fn repeat(held: Option<&'static str>) -> Press<'static> {
        Press { attempt: InteractionAttempt::Held, ..press(held) }
    }

    #[test]
    fn use_passes_through_food_bow_crossbow_shield_and_tools() {
        for item in ["minecraft:bread", "minecraft:bow", "minecraft:crossbow", "minecraft:shield", "minecraft:iron_pickaxe", "minecraft:diamond_axe", "minecraft:shears"] {
            assert!(!intercepts(press(Some(item))), "{item}");
        }
    }

    #[test]
    fn use_is_intercepted_for_empty_hand_needed_item_and_wrong_block() {
        assert!(intercepts(press(None)));
        assert!(!catalogue_item("minecraft:dirt"), "the needed item counts even outside the build menu");
        assert!(intercepts(press(Some("minecraft:dirt"))));
        assert!(intercepts(press(Some("minecraft:chest"))));
    }

    #[test]
    fn an_empty_main_hand_leaves_any_offhand_item_its_use() {
        for item in ["minecraft:shield", "minecraft:bread", "minecraft:bow", "minecraft:iron_pickaxe", "minecraft:torch", "minecraft:chest", "minecraft:dirt"] {
            assert!(!intercepts(Press { offhand: Some(item), ..press(None) }), "{item}");
        }
    }

    #[test]
    fn a_block_standing_in_the_ghost_cell_keeps_its_click() {
        // The cell alone decides, so aiming past a torch or slab changes nothing.
        for id in ["minecraft:torch", "minecraft:oak_slab", "minecraft:chest", "minecraft:oak_door"] {
            let cell_open = open_cell(id, false, false);
            for held in [None, Some("minecraft:dirt"), Some("minecraft:chest")] {
                assert_eq!(HoldLatch::new().on_use(Press { cell_open, ..press(held) }), UseAction::Pass, "{id} {held:?}");
            }
        }
        for (id, air, replaceable) in [("minecraft:air", true, true), ("minecraft:short_grass", false, true), ("minecraft:water", false, true), ("minecraft:lava", false, true)] {
            assert!(intercepts(Press { cell_open: open_cell(id, air, replaceable), ..press(None) }), "{id}");
        }
    }

    #[test]
    fn a_ghost_without_an_item_never_intercepts() {
        for held in [None, Some("minecraft:dirt"), Some("minecraft:chest")] {
            assert!(!intercepts(Press { needed: None, ..press(held) }), "{held:?}");
        }
    }

    #[test]
    fn use_needs_a_press_and_a_ghost_hit() {
        for blocked in [Press { ghost: None, ..press(None) }, repeat(None)] {
            assert_eq!(HoldLatch::new().on_use(blocked), UseAction::Pass);
        }
    }

    #[test]
    fn an_intercepted_hold_stays_intercepted_through_its_repeats() {
        let mut latch = HoldLatch::new();
        assert_eq!(latch.on_use(press(Some("minecraft:chest"))), UseAction::Refuse(GHOST));
        for _ in 0..5 {
            assert_eq!(latch.on_use(repeat(Some("minecraft:chest"))), UseAction::Swallow);
        }
    }

    #[test]
    fn a_hold_that_was_not_intercepted_passes_every_repeat() {
        for item in ["minecraft:bread", "minecraft:bow"] {
            let mut latch = HoldLatch::new();
            assert_eq!(latch.on_use(press(Some("minecraft:chest"))), UseAction::Refuse(GHOST));
            assert_eq!(latch.on_use(press(Some(item))), UseAction::Pass);
            for _ in 0..5 {
                assert_eq!(latch.on_use(repeat(Some(item))), UseAction::Pass, "{item}");
            }
        }
    }

    #[test]
    fn only_release_ends_an_intercepted_hold() {
        let held = Some("minecraft:chest");
        let mut latch = HoldLatch::new();
        latch.on_use(press(held));
        assert_eq!(latch.on_use(Press { ghost: None, ..repeat(held) }), UseAction::Swallow);
        // What `client_tick` passes on: still down, or unreadable, keeps the hold.
        for down in [Some(true), None] {
            latch.tick(down);
            assert_eq!(latch.on_use(repeat(held)), UseAction::Swallow, "{down:?}");
        }
        latch.tick(Some(false));
        assert_eq!(latch.on_use(repeat(held)), UseAction::Pass);
    }

    #[test]
    fn a_hold_moved_onto_a_second_ghost_stays_intercepted() {
        let held = Some("minecraft:chest");
        let mut latch = HoldLatch::new();
        latch.on_use(press(held));
        let second = GhostTarget { pos: [3, 64, 0], ..GHOST };
        assert_eq!(latch.on_use(Press { ghost: Some(second), ..repeat(held) }), UseAction::Swallow);
    }

    #[test]
    fn holding_after_a_placement_places_nothing_more() {
        let mut latch = HoldLatch::new();
        assert_eq!(latch.on_use(press(Some("minecraft:dirt"))), UseAction::Contribute(GHOST));
        // The placed block hides the ghost, and the last item may be gone.
        for held in [Some("minecraft:dirt"), None] {
            assert_eq!(latch.on_use(Press { ghost: None, needed: None, ..repeat(held) }), UseAction::Swallow);
        }
    }

    #[test]
    fn a_contribution_takes_exactly_one_item_with_its_data() {
        let mut host = mod_api::testing::FakeHost::new();
        let id = Identifier::parse("minecraft:stone").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let plain = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        let named = plain.with_component(&host, &ComponentId::new("minecraft:custom_name").unwrap(), Tag::String("Named".into())).unwrap();
        let (one, rest) = split_one(named.to_stack(3).unwrap()).unwrap();
        assert_eq!((one.count(), rest.as_ref().map(ItemStack::count)), (1, Some(2)));
        assert!(named.matches(&one) && named.matches(&rest.unwrap()));
        let (one, rest) = split_one(named.to_stack(1).unwrap()).unwrap();
        assert!(one.count() == 1 && rest.is_none());
    }

    /// A one-part order for `block`, with two of its item reserved for it.
    fn two_cell_order(block: &str) -> (Camp, ContributionRequest) {
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let part = Part { at: [0, 0, 0], block: block.into(), item: block.into(), facing: Some(0), props: Vec::new() };
        let blueprint = Blueprint { name: "room".into(), parts: vec![part], style: None, graves: Vec::new(), volume: None };
        let pos = [2, 64, 0];
        let order = camp.place_order(blueprint, pos, 0, None, &[], None).unwrap();
        camp.rt.build_supply.set_order(order, vec![([1, 64, 0], block.into(), 2)], Vec::new());
        (camp, ContributionRequest { pos, order, origin: pos, repair: false, ask_only: false })
    }

    fn ready(camp: &Camp, ask: ContributionRequest, item: &str) -> Target {
        let Validation::Ready { target, .. } = decide(camp, 1, ask, &CellState::Air, Some(item)) else { panic!("expected a target") };
        target
    }

    #[test]
    fn a_door_or_bed_order_takes_one_contribution_and_none_into_its_companion() {
        for (block, companion) in [("minecraft:oak_door", [2, 65, 0]), ("minecraft:red_bed", [2, 64, 1])] {
            let (mut camp, ask) = two_cell_order(block);
            let target = ready(&camp, ask, block);
            assert_eq!((target.pos, target.turn, target.block.as_str()), (ask.pos, Some(0), block));
            assert_eq!(crate::core::blueprint::second_half(block, target.pos, target.turn).map(|v| v.0), Some(companion));
            build_contribution::placed(&mut camp, &target);
            assert_eq!(camp.rt.build_supply.reserved_at([1, 64, 0], block), 1);
            let solid = CellState::Solid { id: block.into(), container: false };
            assert!(matches!(decide(&camp, 1, ask, &solid, Some(block)), Validation::Refused));
            assert!(matches!(decide(&camp, 1, ContributionRequest { pos: companion, ..ask }, &CellState::Air, Some(block)), Validation::Refused));
        }
    }

    /// A built two-cell block whose two cells are both repair ghosts, with a repair order reserving its item.
    fn broken(block: &str, first: &[(&str, &str)], second: &[(&str, &str)], other: Pos) -> (Camp, ContributionRequest) {
        let (mut camp, order) = two_cell_order(block);
        camp.orders[0].done = true;
        camp.rt.build_supply.set_order(order.order, Vec::new(), Vec::new());
        camp.rt.damage.settings.cap = usize::MAX;
        let seen = |pos: Pos, props: &[(&str, &str)]| crate::core::damage::Seen {
            pos,
            block: block.into(),
            props: props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
            turned: false,
        };
        assert!(camp.record_removed(order.pos, vec![seen(order.pos, first), seen(other, second)], 0));
        let mut repair = camp.orders[0].clone();
        (repair.id, repair.done, repair.ghosts) = (order.order + 1, false, true);
        camp.rt.build_supply.set_order(repair.id, vec![([1, 64, 0], block.into(), 2)], Vec::new());
        camp.orders.push(repair);
        (camp, ContributionRequest { order: 0, repair: true, ..order })
    }

    #[test]
    fn either_half_of_a_repair_door_or_bed_places_from_the_first_half_once() {
        let door = (
            "minecraft:oak_door",
            [("facing", "south"), ("half", "lower")],
            [("facing", "south"), ("half", "upper")],
            [2, 65, 0],
        );
        let bed = (
            "minecraft:red_bed",
            [("facing", "south"), ("part", "foot")],
            [("facing", "south"), ("part", "head")],
            [2, 64, 1],
        );
        for (block, first, second, other) in [door, bed] {
            for aimed_at in [[2, 64, 0], other] {
                let (mut camp, ask) = broken(block, &first, &second, other);
                let ask = ContributionRequest { pos: aimed_at, ..ask };
                let target = ready(&camp, ask, block);
                assert_eq!(target.pos, [2, 64, 0], "{block} aimed at {aimed_at:?}");
                assert!(!target.props.iter().any(|(k, v)| v == "upper" || (k == "part" && v == "head")));
                assert!(live_target(&camp, 1, ask, &target));
                build_contribution::placed(&mut camp, &target);
                assert!(camp.damage.get([2, 64, 0]).is_none() && camp.damage.get(other).is_none());
                assert_eq!(camp.rt.build_supply.reserved_at([1, 64, 0], block), 1);
                for pos in [[2, 64, 0], other] {
                    assert!(matches!(decide(&camp, 1, ContributionRequest { pos, ..ask }, &CellState::Air, Some(block)), Validation::Refused));
                }
            }
        }
    }

    #[test]
    fn a_second_half_ghost_without_its_first_half_is_refused() {
        let (mut camp, order) = two_cell_order("minecraft:oak_door");
        camp.orders[0].done = true;
        camp.rt.damage.settings.cap = usize::MAX;
        let upper = crate::core::damage::Seen { pos: [2, 65, 0], block: "minecraft:oak_door".into(), props: vec![("half".into(), "upper".into())], turned: false };
        assert!(camp.record_removed(order.pos, vec![upper], 0));
        let ask = ContributionRequest { pos: [2, 65, 0], order: 0, repair: true, ..order };
        assert!(matches!(decide(&camp, 1, ask, &CellState::Air, Some("minecraft:oak_door")), Validation::Refused));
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
