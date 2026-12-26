//! RAIDS R3: the raiders' goals (march, climb) and the world side of their movement.
//!
//! The goals read only the order board, never the colony state: they run inside the mob's AI step,
//! and are registered inside spawns the level tick makes.

use crate::core::body::Rng;
use crate::core::raid_camp::{self, CampHome};
use crate::core::raiders::unit_id;
use crate::core::raids::RAIDERS;
use crate::core::{Pos, Vec3};
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A raider by its camp fire leaves its stroll only for somebody this close.
const CAMP_CHASE: f64 = 8.0;
const CLIMB_PRIORITY: i32 = 0;
const CAMP_PRIORITY: i32 = 1;
// Above every combat goal (2-4): a raider seeking or carrying a captive never stops for a fight.
const CARRY_PRIORITY: i32 = 1;
// Lower priority than BowAttack (4), MeleeAttack (3/4), and RangedAttack (2) so fights preempt marching.
const MARCH_PRIORITY: i32 = 5;
// Lower priority than March (5) and combat goals (2-4), higher than vanilla RandomStroll (7).
const CAMP_WALK_PRIORITY: i32 = 6;
const CAMP_HOMES_CAP: usize = 1024;
/// The push into the wall and up while on a ladder.
const CLIMB_PUSH: f64 = 0.15;
const CLIMB_UP: f64 = 0.2;
const EXTRAS: [&str; 5] = [
    crate::core::raiders::WITCH,
    crate::core::raiders::EVOKER,
    crate::core::raiders::RAVAGER,
    crate::core::mobs::illagers::PILLAGER,
    crate::core::mobs::illagers::VINDICATOR,
];

/// What a raider's order is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderKind {
    March,
    Camp,
    Carry,
}

/// Where a raider was last sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    pub to: Pos,
    pub speed: f64,
    pub camping: bool,
    pub kind: OrderKind,
    /// New for every request, so the goal asks for one path per request.
    pub seq: u64,
}

static ORDERS: Mutex<BTreeMap<u32, Order>> = Mutex::new(BTreeMap::new());
static CAMP_HOMES: Mutex<BTreeMap<u32, CampHome>> = Mutex::new(BTreeMap::new());
static SEQ: AtomicU64 = AtomicU64::new(1);

pub fn order_of(entity: u32) -> Option<Order> {
    ORDERS.lock().ok().and_then(|o| o.get(&entity).copied())
}

pub fn is_carrying_order(entity: u32) -> bool {
    order_of(entity).is_some_and(|o| o.kind == OrderKind::Carry)
}

/// A raider on a carry order takes no new fight target: it reads only the order board.
pub fn change_target(event: &mut LivingChangeTargetEvent<'_>) {
    if event.new_target.is_some() && is_carrying_order(event.mob.entity().id().get()) {
        *event.new_target = None;
    }
}

/// Registers a world-gen camp raider's stroll anchor (RAIDS R9, `CampWalkAI`).
pub fn register_camp(entity: u32, origin: Pos) {
    if let Ok(mut homes) = CAMP_HOMES.lock() {
        if homes.len() >= CAMP_HOMES_CAP && !homes.contains_key(&entity) {
            homes.clear();
        }
        homes.entry(entity).or_insert_with(|| CampHome::new(origin));
    }
}

pub fn camp_home_of(entity: u32) -> Option<CampHome> {
    CAMP_HOMES.lock().ok().and_then(|h| h.get(&entity).copied())
}

fn step_camp_home(entity: u32, now: u64) -> Option<Pos> {
    let mut homes = CAMP_HOMES.lock().ok()?;
    let home = homes.get_mut(&entity)?;
    let mut rng = Rng::new(u64::from(entity).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ now.wrapping_add(1));
    home.step(now, &mut rng)
}

fn send_kind(entity: u32, to: Pos, speed: f64, kind: OrderKind) {
    if let Ok(mut orders) = ORDERS.lock() {
        orders.insert(entity, Order { to, speed, camping: kind == OrderKind::Camp, kind, seq: SEQ.fetch_add(1, Ordering::Relaxed) });
    }
}

fn send(entity: u32, to: Pos, speed: f64, camping: bool) {
    send_kind(entity, to, speed, if camping { OrderKind::Camp } else { OrderKind::March });
}

pub fn forget(entity: u32) {
    if let Ok(mut orders) = ORDERS.lock() {
        orders.remove(&entity);
    }
    if let Ok(mut homes) = CAMP_HOMES.lock() {
        homes.remove(&entity);
    }
}

pub fn reset() {
    if let Ok(mut orders) = ORDERS.lock() {
        orders.clear();
    }
    if let Ok(mut homes) = CAMP_HOMES.lock() {
        homes.clear();
    }
}

/// Whether the march gives way to the raider's attack goal.
fn yields(camping: bool, target_distance: Option<f64>, hurt: bool) -> bool {
    hurt || target_distance.is_some_and(|d| !camping || d <= CAMP_CHASE)
}

/// Whether a march goal of `kind` walks now: a carry order walks through any fight.
fn should_march(kind: OrderKind, target_distance: Option<f64>, hurt: bool) -> bool {
    kind == OrderKind::Carry || !yields(kind == OrderKind::Camp, target_distance, hurt)
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn pick_foe(target: Option<Vec3>, aggressive: bool, nearest_player: Option<Vec3>) -> Option<Vec3> {
    target.or_else(|| aggressive.then_some(nearest_player).flatten())
}

/// The push of a ladder facing `facing`: into its wall, when `aim` lies beyond it and not below.
fn climb_push(facing: &str, at: Vec3, aim: Vec3) -> Option<[f64; 2]> {
    let wall = match facing {
        "north" => [0.0, 1.0],
        "south" => [0.0, -1.0],
        "west" => [1.0, 0.0],
        "east" => [-1.0, 0.0],
        _ => return None,
    };
    let beyond = (aim[0] - at[0]) * wall[0] + (aim[2] - at[2]) * wall[1] > 0.5;
    (beyond && aim[1] > at[1] - 1.5).then_some(wall)
}

fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn target_pos(host: &dyn Host, mob: MobRef) -> Option<Vec3> {
    mob.target(host)?.entity().position(host)
}

fn ladder_facing(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let state = level.block_state(host, p)?;
    if state.block().id(host) != Some(crate::core::raid_move::LADDER) {
        return None;
    }
    let meta = host.block_states().metadata()?;
    state.property(&*meta, "facing").ok().flatten().map(|v| v.to_string())
}

/// The ladder the mob is on, or just stepped off at the top, or stands before: the way it climbs.
fn ladder(cx: &GoalContext<'_>) -> Option<[f64; 2]> {
    let host = cx.host();
    let entity = cx.mob().entity();
    let order = order_of(entity.id().get())?;
    let at = entity.position(host)?;
    let level = entity.level(host)?;
    let aim = target_pos(host, cx.mob()).unwrap_or_else(|| centre(order.to));
    let [x, y, z] = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let (dx, dz) = (aim[0] - at[0], aim[2] - at[2]);
    let ahead = if dx.abs() >= dz.abs() { [x + dx.signum() as i32, y, z] } else { [x, y, z + dz.signum() as i32] };
    [[x, y, z], [x, y - 1, z], ahead].into_iter().find_map(|p| climb_push(&ladder_facing(host, level, p)?, at, aim))
}

/// Vanilla paths never go up a ladder: this pushes the raider into the column until it is over the wall.
struct Climb;

impl Goal for Climb {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        ladder(cx).is_some()
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some([x, z]) = ladder(cx) {
            cx.set_delta_movement([x * CLIMB_PUSH, CLIMB_UP, z * CLIMB_PUSH]);
        }
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "FoundryClimb"
    }
}

/// Walks where the raid's movement sends the raider, while it has nobody to fight.
struct March {
    kind: OrderKind,
    sent: u64,
}

fn marching(cx: &GoalContext<'_>, kind: OrderKind) -> Option<Order> {
    let host = cx.host();
    let entity = cx.mob().entity();
    let order = order_of(entity.id().get()).filter(|o| o.kind == kind)?;
    let distance = target_pos(host, cx.mob()).zip(entity.position(host)).map(|(t, at)| dist(t, at));
    let hurt = host.living(entity).and_then(|l| l.last_attacker(host)).is_some();
    should_march(kind, distance, hurt).then_some(order)
}

impl Goal for March {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        marching(cx, self.kind).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.sent = 0;
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some(order) = marching(cx, self.kind).filter(|o| o.seq != self.sent) {
            self.sent = order.seq;
            cx.move_to(centre(order.to), order.speed);
        }
    }
    fn name(&self) -> &'static str {
        match self.kind {
            OrderKind::Camp => "FoundryCamp",
            OrderKind::Carry => "FoundryCarry",
            OrderKind::March => "FoundryMarch",
        }
    }
}

/// RAIDS R9 (`CampWalkAI`): world-gen camp raiders stroll inside a ±10 x ±5 box around their
/// spawn point every 30 s when idle, with no ties to any colony raid.
struct CampWalk {
    target: Option<Pos>,
    started: u64,
}

fn game_time(cx: &GoalContext<'_>) -> u64 {
    let host = cx.host();
    cx.mob().entity().level(host).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64
}

impl Goal for CampWalk {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let host = cx.host();
        let entity = cx.mob().entity();
        let id = entity.id().get();
        let Some(home) = camp_home_of(id) else { return false };
        let has_target = target_pos(host, cx.mob()).is_some();
        let hurt = host.living(entity).and_then(|l| l.last_attacker(host)).is_some();
        raid_camp::should_stroll(order_of(id).is_some(), true, has_target, hurt, game_time(cx), home.next_tick)
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let Some(target) = self.target else { return false };
        let host = cx.host();
        let entity = cx.mob().entity();
        let Some(at) = entity.position(host) else { return false };
        let has_target = target_pos(host, cx.mob()).is_some();
        let hurt = host.living(entity).and_then(|l| l.last_attacker(host)).is_some();
        let elapsed = game_time(cx).saturating_sub(self.started);
        raid_camp::keep_strolling(order_of(entity.id().get()).is_some(), has_target, hurt, at, target, elapsed)
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        let now = game_time(cx);
        let id = cx.mob().entity().id().get();
        self.started = now;
        self.target = step_camp_home(id, now);
        if let Some(target) = self.target {
            cx.move_to(centre(target), raid_camp::STROLL_SPEED);
        }
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        self.target = None;
        cx.stop_navigation();
    }
    fn name(&self) -> &'static str {
        "FoundryCampWalk"
    }
}

/// Idle without an order, so a raid's vanilla extras can carry it too.
struct RaiderPart;

#[mod_api::sunrise_part]
impl EntityPart for RaiderPart {
    fn register_goals(&self, _host: &mut dyn ServerHost, event: &mut RegisterGoalsEvent<'_, '_>) {
        event.goals.add_goal(CLIMB_PRIORITY, Climb);
        event.goals.add_goal(CAMP_PRIORITY, March { kind: OrderKind::Camp, sent: 0 });
        event.goals.add_goal(CARRY_PRIORITY, March { kind: OrderKind::Carry, sent: 0 });
        event.goals.add_goal(MARCH_PRIORITY, March { kind: OrderKind::March, sent: 0 });
        event.goals.add_goal(CAMP_WALK_PRIORITY, CampWalk { target: None, started: 0 });
    }
}

pub fn register(r: &mut dyn Registrar) {
    for kind in RAIDERS.iter().map(|r| r.0).chain(EXTRAS) {
        debug_assert!(unit_id(kind).is_some());
        r.entity_part(kind, RaiderPart);
    }
}

/// Paths lead through closed doors, which the raid then breaks.
pub fn door_paths(host: &mut dyn ServerHost, mob: MobRef) {
    let _ = mob.set_can_open_doors(host, true);
    let _ = mob.set_can_pass_doors(host, true);
}

pub fn walk(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, target: Pos, speed: f64) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        send(entity.id().get(), target, speed, false);
    }
}

/// Walks a raider that approaches or carries off a captive: its fight target is dropped and the walk outranks every fight.
pub fn carry_walk(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, target: Pos, speed: f64) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_target(host, None);
        }
        send_kind(entity.id().get(), target, speed, OrderKind::Carry);
    }
}

pub fn stroll(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, target: Pos, speed: f64) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        send(entity.id().get(), target, speed, true);
    }
}

fn nearest_player_pos(host: &dyn ServerHost, level: LevelRef, at: Vec3, range: f64) -> Option<Vec3> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level) && matches!(p.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
        .filter_map(|p| p.body(host).and_then(|b| b.entity().position(host)))
        .filter(|&pos| dist(at, pos) <= range)
        .min_by(|a, b| dist(at, *a).total_cmp(&dist(at, *b)))
}

pub fn foe(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<Vec3> {
    let entity = level.entity_by_uuid(host, EntityUuid(uuid))?;
    let mob = host.mob(entity)?;
    let target = target_pos(host, mob);
    let aggressive = mob.is_aggressive(host) == Some(true);
    let hunts_all = !crate::core::mobs::constructs::is_construct(&super::kind_of(host, entity));
    let player = (target.is_none() && aggressive && hunts_all)
        .then(|| entity.position(host).and_then(|at| nearest_player_pos(host, level, at, crate::core::raiders::FOLLOW_RANGE)))
        .flatten();
    pick_foe(target, aggressive, player)
}

pub fn hurt(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, amount: f32) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        let _ = entity.hurt(host, "minecraft:generic", amount, None, None);
    }
}

pub fn hardness(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<f32> {
    let state = level.block_state(host, pos)?;
    Some(host.block_states().destroy_speed(state)? * super::sculpture_keep::hit_points(host, state))
}

pub fn break_block(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, drop: bool) -> bool {
    let original = level.block_state(&*host, pos).and_then(|state| {
        let states = host.block_states();
        let meta = states.metadata()?;
        let id = meta.name(state.block()).ok()?.to_owned();
        let mut props = Vec::new();
        let _ = state.visit_properties(&*meta, &mut |k, v| props.push((k.to_owned(), v.to_owned())));
        Some((id, props))
    });
    super::rooms::changed(pos);
    let broken = matches!(level.destroy_block(host, pos, drop, None, None, false), Ok(Some(_)));
    let destroyed = broken && level.block_state(&*host, pos).is_some_and(|state| host.block_states().is_air(state) == Some(true));
    if let Some((id, props)) = original {
        if let Some(record) = super::power::raid_generator_repair(pos, &id, props, super::townhall::on_claim(pos), destroyed) {
            super::power::record_raider_repair(record);
        }
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_march_gives_way_to_a_fight_but_camp_only_to_a_close_one() {
        assert!(!yields(false, None, false));
        assert!(yields(false, Some(60.0), false), "marching, any target is the attack goal's");
        assert!(yields(false, None, true), "marching, being hurt yields even when mob_target is None");
        assert!(!yields(true, Some(30.0), false), "by the camp fire a far colonist is left alone");
        assert!(yields(true, Some(5.0), false));
        assert!(yields(true, None, true), "by the camp fire being hurt makes the raider fight back");
    }

    #[test]
    fn march_priority_yields_to_all_raider_attack_goals() {
        // BowAttack/Ravager MeleeAttack sit at priority 4, Zombie MeleeAttack at 3, Witch RangedAttack at 2.
        assert!(MARCH_PRIORITY > 4);
        assert!(CAMP_PRIORITY < 2);
    }

    #[test]
    fn a_carry_order_outranks_every_combat_goal_and_never_yields() {
        assert!(CARRY_PRIORITY < 2);
        assert!(should_march(OrderKind::Carry, Some(1.0), true));
        assert!(should_march(OrderKind::Carry, None, false));
        assert!(!should_march(OrderKind::March, Some(1.0), false));
        assert!(should_march(OrderKind::March, None, false));
        assert!(!should_march(OrderKind::Camp, Some(5.0), false));
    }

    #[test]
    fn a_carry_order_is_a_carrying_order_until_replaced_or_forgotten() {
        let id = 4101;
        forget(id);
        assert!(!is_carrying_order(id));
        send_kind(id, [1, 64, 1], 1.1, OrderKind::Carry);
        assert!(is_carrying_order(id));
        assert!(!order_of(id).unwrap().camping);
        send(id, [1, 64, 1], 1.1, false);
        assert!(!is_carrying_order(id));
        assert_eq!(order_of(id).unwrap().kind, OrderKind::March);
        send_kind(id, [1, 64, 1], 1.1, OrderKind::Carry);
        forget(id);
        assert!(!is_carrying_order(id));
    }

    #[test]
    fn foe_falls_back_to_nearest_player_when_aggressive_and_target_is_none() {
        let colonist = [10.0, 64.0, 0.0];
        let player = [5.0, 64.0, 0.0];
        assert_eq!(pick_foe(Some(colonist), true, Some(player)), Some(colonist));
        assert_eq!(pick_foe(None, true, Some(player)), Some(player));
        assert_eq!(pick_foe(None, false, Some(player)), None);
        assert_eq!(pick_foe(None, true, None), None);
    }

    #[test]
    fn a_ladder_is_climbed_only_toward_what_lies_beyond_its_wall() {
        let at = [0.5, 64.0, 0.5];
        assert_eq!(climb_push("west", at, [10.0, 64.0, 0.5]), Some([1.0, 0.0]), "the wall is east");
        assert_eq!(climb_push("west", at, [-10.0, 64.0, 0.5]), None, "the aim is the other way");
        assert_eq!(climb_push("west", at, [10.0, 60.0, 0.5]), None, "never climbs to go down");
        assert_eq!(climb_push("south", at, [0.5, 66.0, -8.0]), Some([0.0, -1.0]));
    }

    #[test]
    fn each_request_is_a_new_order_and_leaving_forgets_it() {
        send(4001, [1, 64, 1], 1.1, false);
        let first = order_of(4001).expect("sent");
        send(4001, [1, 64, 1], 1.1, false);
        assert!(order_of(4001).unwrap().seq > first.seq);
        forget(4001);
        assert_eq!(order_of(4001), None);
    }

    #[test]
    fn camp_walk_registers_steps_within_box_and_forgets() {
        assert!(CAMP_WALK_PRIORITY > MARCH_PRIORITY);
        let id = 4099;
        let origin = [50, 64, -20];
        forget(id);
        register_camp(id, origin);
        assert_eq!(camp_home_of(id), Some(CampHome::new(origin)));
        let dest = step_camp_home(id, 100).expect("first stroll");
        assert!(raid_camp::in_box(origin, dest));
        assert_eq!(step_camp_home(id, 500), None, "30 s cooldown");
        forget(id);
        assert_eq!(camp_home_of(id), None);
    }
}
