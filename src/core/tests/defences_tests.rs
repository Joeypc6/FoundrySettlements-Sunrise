//! DEF (#851): spike traps and mines (#884), turrets (#885), mortars (#886), cover and quench foam (#887).

use super::*;
use crate::core::camp::Task;
use crate::core::cover;
use crate::core::defences::{self, Body, Charge, Defences, Device, Effect, Hurt, Note, Who};
use crate::core::event_scope::{Target, Weapon, may_target};
use crate::core::fire::Cause;
use crate::core::jobs::{Action as Step, Detail, Job, JobKey};
use crate::core::mortars::{self, Flight, MortarOrder, OrderRefusal, Shell};
use crate::core::permissions::Rank;
use crate::core::pvp::{PvpPhase, PvpRaid};
use crate::core::traders;
use crate::core::traps::{COOLDOWN, TrapKind};
use crate::core::turrets::{self, TurretKind};

/// The settlement of [`camp_with`] is player 7's; the other one is player 8's.
const RIVAL: u128 = 8;
const FAR: Pos = [2_000, 64, 0];
const AT: Pos = [4, 64, 4];

fn duo(m: &mut Mock, n: usize) -> Vec<Camp> {
    let mut a = camp_with(n, m);
    a.colony_id = 1;
    a.rt.stockpiles = vec![STOCK];
    let mut b = Camp::new(RIVAL, "Rival", FAR);
    b.colony_id = 2;
    b.recruit(900, "Enemy", 0).unwrap();
    vec![a, b]
}

fn allow_pvp(camps: &mut [Camp]) {
    camps.iter_mut().for_each(|c| c.rt.rules.pvp_raids_enabled = true);
}

fn war(camps: &mut [Camp]) {
    let (owner, name) = (camps[1].owner, camps[1].name.clone());
    allow_pvp(camps);
    camps[0].pvp.outgoing = Some(PvpRaid { target_owner: owner, target_name: name, phase: PvpPhase::Arrived, ..PvpRaid::default() });
}

fn body(uuid: u128, who: Who, feet: Vec3) -> Body {
    Body { uuid, feet, height: 1.8, who, construct: false, piglin: None }
}

fn on(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

fn put(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
}

/// Sets `device` at `p`, loaded and ready.
fn ready(camp: &mut Camp, m: &mut Mock, p: Pos, device: Device) {
    put(m, p, device.block_id());
    assert!(camp.defences.track(p, device));
    camp.defences.traps.iter_mut().for_each(|t| t.armed = true);
    camp.defences.turrets.iter_mut().for_each(|t| t.ammo = t.kind.magazine());
    if matches!(device, Device::Turret(_)) {
        camp.rt.defences.powered.push(p);
    }
}

/// Runs the devices alone for `ticks`.
fn steps(camps: &mut [Camp], m: &mut Mock, ticks: u64) -> Vec<Effect> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        m.time += 1;
        let now = m.time;
        out.extend(defences::step(camps, m, Vec::new(), now));
    }
    out
}

fn struck(out: &[Effect], who: u128) -> Vec<(f32, Hurt)> {
    out.iter().filter_map(|e| match e { Effect::Strike { body, amount, hurt } if *body == who => Some((*amount, *hurt)), _ => None }).collect()
}

fn boomed(out: &[Effect], what: Charge) -> bool {
    out.iter().any(|e| matches!(e, Effect::Boom { charge, .. } if *charge == what))
}

fn board(camp: &Camp, m: &Mock) -> Vec<Job> {
    let mut board = Vec::new();
    defences::plan(camp, m, &mut board);
    board
}

/// A stockpile next door makes the devices at [`AT`] part of home.
fn homely(camps: &[Camp]) {
    assert!(camps[0].home_area().contains(AT), "the test devices stand at home");
}

// ---- DEF1

#[test]
fn spikes_hurt_a_raider_once_by_their_material_and_pierce_armour() {
    let mut last = 0.0;
    for kind in [TrapKind::WoodSpikes, TrapKind::StoneSpikes, TrapKind::SteelSpikes, TrapKind::PlasteelSpikes] {
        let mut m = Mock::default();
        let mut camps = duo(&mut m, 0);
        ready(&mut camps[0], &mut m, AT, Device::Trap(kind));
        m.bodies = vec![body(50, Who::Foe, on(AT))];
        let out = steps(&mut camps, &mut m, 40);
        let hits = struck(&out, 50);
        assert_eq!(hits, vec![(kind.spikes().unwrap(), Hurt::Spikes)], "sprung once");
        assert!(hits[0].0 > last, "{kind:?} is worse than the one before");
        last = hits[0].0;
        assert!(out.contains(&Effect::Arm { pos: AT, armed: false }));
        assert!(!camps[0].defences.traps[0].armed);
    }
    let pierce = |h: Hurt| defences::penetration(h.damage_type()).unwrap();
    assert!(pierce(Hurt::Spikes) > pierce(Hurt::Round) && pierce(Hurt::Slug) > pierce(Hurt::Spikes));
    assert_eq!(defences::penetration("minecraft:arrow"), None);
}

#[test]
fn own_people_guests_and_animals_never_set_a_trap_off_but_enemies_do() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    camps[0].permissions.set_rank(20, Rank::Friend);
    camps[0].permissions.set_rank(21, Rank::Visitor);
    camps[0].permissions.set_rank(22, Rank::Hostile);
    let own = crate::core::animals::Owner::Colony(1);
    let sprung = |camps: &mut Vec<Camp>, m: &mut Mock, uuid: u128, who: Who| {
        camps[0].defences = Defences::default();
        ready(&mut camps[0], m, AT, Device::Trap(TrapKind::BlastMine));
        m.bodies = vec![body(uuid, who, on(AT))];
        !struck(&steps(camps, m, 8), uuid).is_empty()
    };
    for (uuid, who) in [(100, Who::Colonist), (7, Who::Player), (20, Who::Player), (21, Who::Player), (33, Who::Player), (5, Who::Animal(own)), (6, Who::Other), (900, Who::Colonist), (RIVAL, Who::Player)] {
        assert!(!sprung(&mut camps, &mut m, uuid, who), "{who:?} {uuid} walked over it");
    }
    assert!(sprung(&mut camps, &mut m, 50, Who::Foe));
    camps[0].permissions.set_rank(RIVAL, Rank::Hostile);
    (camps[0].pvp.pvp_opt_in, camps[1].pvp.pvp_opt_in) = (true, true);
    assert!(!sprung(&mut camps, &mut m, RIVAL, Who::Player), "marked hostile, but PvP is off");
    allow_pvp(&mut camps);
    assert!(sprung(&mut camps, &mut m, RIVAL, Who::Player), "marked hostile, and both sides opted in");
    assert!(!sprung(&mut camps, &mut m, 22, Who::Player), "marked hostile, but no settlement of theirs opted in");
    camps[0].permissions.set_rank(RIVAL, Rank::Neutral);
    assert!(!sprung(&mut camps, &mut m, RIVAL, Who::Player));
    war(&mut camps);
    assert!(sprung(&mut camps, &mut m, RIVAL, Who::Player), "the enemy in a war");
    assert!(sprung(&mut camps, &mut m, 900, Who::Colonist), "and the enemy's colonists");
}

#[test]
fn a_hostile_player_is_no_target_while_pvp_is_off() {
    for on in [false, true] {
        let mut m = Mock::default();
        let mut camps = guarded(&mut m, TurretKind::Sentry);
        camps[0].permissions.set_rank(RIVAL, Rank::Hostile);
        (camps[0].pvp.pvp_opt_in, camps[1].pvp.pvp_opt_in) = (true, true);
        camps.iter_mut().for_each(|c| c.rt.rules.pvp_raids_enabled = on);
        m.bodies = vec![body(RIVAL, Who::Player, m.bodies[0].feet)];
        assert_eq!(!struck(&steps(&mut camps, &mut m, 400), RIVAL).is_empty(), on);
    }
}

#[test]
fn a_piglin_the_guards_leave_alone_is_no_target() {
    use crate::core::mobs::piglins::{PIGLIN, Prey};
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    camps[0].rt.mob_rules.piglin_faction = true;
    let calm = Creature { kind: PIGLIN.into(), ..Default::default() };
    m.bodies[0].piglin = Some(calm.clone());
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "at peace");
    m.bodies[0].piglin = Some(Creature { prey: Some(Prey::Colonist), ..calm });
    assert!(!struck(&steps(&mut camps, &mut m, 200), 50).is_empty(), "it goes for a colonist");
    assert!(defences::is_neutral("minecraft:enderman") && !defences::is_neutral("minecraft:zombie"));
}

#[test]
fn nothing_works_in_unloaded_chunks() {
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    let (mine, popper, shelf) = ([AT[0] + 1, 64, AT[2]], [AT[0], 64, AT[2] + 1], [AT[0], 64, AT[2] + 3]);
    ready(&mut camps[0], &mut m, mine, Device::Trap(TrapKind::BlastMine));
    ready(&mut camps[0], &mut m, popper, Device::Trap(TrapKind::QuenchPopper));
    m.bodies.push(body(51, Who::Foe, on(mine)));
    camps[0].rt.blaze.settings.spread = false;
    put(&mut m, shelf, "minecraft:bookshelf");
    assert!(camps[0].ignite_at(&mut m, shelf, 1.0, Cause::Debug));
    camps[0].defences.flights.push(Flight { at: CAMP_SITE, shell: Shell::Blast, lands_at: 5 });
    let blocks = m.blocks.clone();
    for p in [AT, mine, popper, CAMP_SITE] {
        m.blocks.insert(p, BlockView::Unloaded);
    }
    assert_eq!(steps(&mut camps, &mut m, 400), []);
    let d = &camps[0].defences;
    assert_eq!((d.traps.iter().all(|t| t.armed), d.turrets[0].ammo), (true, TurretKind::Sentry.magazine()));
    m.blocks = blocks;
    assert!(boomed(&steps(&mut camps, &mut m, 40), Charge::Foam), "loaded again");
}

#[test]
fn a_device_takes_nothing_from_a_chest_the_settlement_may_not_use() {
    for (blocked, how) in [(0, "permitted"), (1, "kept out"), (2, "somebody else's")] {
        let mut m = Mock::default();
        let mut camps = duo(&mut m, 1);
        ready(&mut camps[0], &mut m, AT, Device::Turret(TurretKind::Sentry));
        camps[0].defences.turrets[0].ammo = 0;
        let (item, n) = TurretKind::Sentry.need().items.unwrap();
        let chest = [2, 64, 2];
        put(&mut m, chest, "minecraft:chest");
        m.containers.insert(chest, Counts::from([(item.to_owned(), n)]));
        camps[0].colony_chests.known.insert(chest);
        camps[0].rt.stockpiles.push(chest);
        match blocked {
            0 => {}
            1 => { camps[0].colony_chests.kept_out.insert(chest); }
            _ => m.foreign_storage.push(chest),
        }
        assert_eq!(board(&camps[0], &m).len(), usize::from(blocked == 0), "{how}");
    }
}

#[test]
fn stock_is_counted_once_however_many_devices_wait() {
    let reads = |devices: i32| {
        let mut m = Mock::default();
        let mut camps = duo(&mut m, 1);
        stock(&mut m, "minecraft:gunpowder", 64);
        for k in 0..devices {
            ready(&mut camps[0], &mut m, [5 + k % 8, 64, 5 + k / 8], Device::Trap(TrapKind::BlastMine));
        }
        camps[0].defences.traps.iter_mut().for_each(|t| t.armed = false);
        m.container_reads.set(0);
        assert_eq!(board(&camps[0], &m).len(), devices as usize);
        m.container_reads.get()
    };
    assert_eq!(reads(1), reads(32));
}

#[test]
fn a_mine_spares_friends_in_its_blast() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::BlastMine));
    let near = [AT[0] as f64 + 1.5, 64.0, AT[2] as f64 + 0.5];
    m.bodies = vec![body(50, Who::Foe, on(AT)), body(51, Who::Foe, near), body(100, Who::Colonist, near), body(33, Who::Player, near)];
    let out = steps(&mut camps, &mut m, 8);
    assert!(struck(&out, 50)[0].0 > struck(&out, 51)[0].0, "less at the edge");
    assert!(struck(&out, 100).is_empty() && struck(&out, 33).is_empty());
    assert!(boomed(&out, Charge::Blast));
}

#[test]
fn a_pulse_stuns_constructs_and_pops_shields_and_a_flame_mine_burns() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 0);
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::PulseMine));
    m.bodies = vec![Body { construct: true, ..body(50, Who::Foe, on(AT)) }, body(51, Who::Foe, on(AT))];
    let out = steps(&mut camps, &mut m, 8);
    assert!(out.contains(&Effect::Pulse { body: 50, construct: true }) && out.contains(&Effect::Pulse { body: 51, construct: false }));
    assert!(struck(&out, 50).is_empty(), "a pulse wounds nobody");
    assert!(defences::is_construct("minecraft:iron_golem") && defences::is_construct("foundry_settlements:blade_stalker") && !defences::is_construct("minecraft:zombie"));

    camps[0].defences = Defences::default();
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::FlameMine));
    let out = steps(&mut camps, &mut m, 8);
    assert!(out.contains(&Effect::Burn { body: 50, ticks: defences::BURN_TICKS }));
}

#[test]
fn a_foam_mine_puts_fires_out_and_leaves_foam() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 0);
    camps[0].rt.blaze.settings.spread = false;
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::FoamMine));
    let shelf = [AT[0] + 6, 64, AT[2]];
    put(&mut m, shelf, "minecraft:bookshelf");
    assert!(camps[0].ignite_at(&mut m, shelf, 1.0, Cause::Debug));
    m.bodies = vec![body(50, Who::Foe, on(AT))];
    let out = steps(&mut camps, &mut m, 8);
    assert!(boomed(&out, Charge::Foam) && struck(&out, 50).is_empty());
    assert!(camps[0].fires.fires.is_empty());
    assert!(!camps[0].ignite_at(&mut m, shelf, 1.0, Cause::Debug), "the foam keeps it from burning");
}

#[test]
fn a_sprung_trap_is_set_again_by_a_colonist_with_what_it_takes() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    homely(&camps);
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::BlastMine));
    m.bodies = vec![body(50, Who::Foe, on(AT))];
    steps(&mut camps, &mut m, 8);
    m.bodies.clear();
    stock(&mut m, "minecraft:gunpowder", 2);
    assert!(board(&camps[0], &m).is_empty(), "it has to cool first");
    m.time += COOLDOWN;
    let jobs = board(&camps[0], &m);
    assert_eq!(jobs[0].key, JobKey::RearmDefence { pos: AT, work: Work::Haul });
    assert_eq!(jobs[0].detail, Detail::RearmDefence { items: Some(("minecraft:gunpowder".into(), 2)), ticks: 60 });

    let id = camps[0].colonists[0].id;
    let act = |camp: &mut Camp, m: &mut Mock| { let now = m.time; defences::act(camp, 0, m, &Step::RearmDefence { pos: AT }, now) };
    assert!(act(&mut camps[0], &mut m).is_err(), "nothing in hand");
    m.cargo.insert(id, Counts::from([("minecraft:gunpowder".to_owned(), 2)]));
    assert_eq!(act(&mut camps[0], &mut m), Ok(true));
    assert!(camps[0].defences.traps[0].armed);
    assert_eq!(m.cargo[&id].get("minecraft:gunpowder").copied().unwrap_or(0), 0);
    assert!(steps(&mut camps, &mut m, 1).contains(&Effect::Arm { pos: AT, armed: true }));

    // Spikes take a builder's hands and nothing else; what is out of stock or under threat waits.
    camps[0].defences = Defences::default();
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::SteelSpikes));
    camps[0].defences.traps[0].armed = false;
    assert_eq!(board(&camps[0], &m)[0].key, JobKey::RearmDefence { pos: AT, work: Work::Build });
    camps[0].rt.threats = vec![Creature { hostile: true, pos: on(AT), ..Default::default() }];
    assert!(board(&camps[0], &m).is_empty(), "not with a raider beside it");
    camps[0].rt.threats.clear();
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::PulseMine));
    camps[0].defences.traps[0].armed = false;
    assert!(board(&camps[0], &m).is_empty(), "no redstone in stock");
}

#[test]
fn a_colonist_walks_out_and_rearms_a_mine() {
    let mut m = Mock::default();
    let mut camp = duo(&mut m, 1).remove(0);
    for x in -4..=14 {
        for z in -4..=14 {
            put(&mut m, [x, 63, z], "minecraft:stone");
        }
    }
    camp.colonists[0].hired = Some(Work::Haul);
    put(&mut m, AT, TrapKind::FoamMine.block_id());
    assert!(camp.defences.track(AT, Device::Trap(TrapKind::FoamMine)));
    assert!(!camp.defences.traps[0].armed, "a new mine is empty");
    stock(&mut m, "minecraft:clay_ball", 2);
    assert!(run(&mut camp, &mut m, 3_000, |c, _| c.defences.traps[0].armed), "{:?}", camp.colonists[0].task.as_ref().map(|t: &Task| &t.kind));
    assert_eq!(m.containers[&STOCK].get("minecraft:clay_ball").copied().unwrap_or(0), 0);
}

// ---- DEF2

fn guarded(m: &mut Mock, kind: TurretKind) -> Vec<Camp> {
    let mut camps = duo(m, 1);
    ready(&mut camps[0], m, AT, Device::Turret(kind));
    m.bodies = vec![body(50, Who::Foe, [AT[0] as f64 + 12.5, 64.0, AT[2] as f64 + 0.5])];
    camps
}

#[test]
fn a_turret_shoots_only_with_power_rounds_and_a_switch_that_is_on() {
    for kind in TurretKind::ALL {
        let mut m = Mock::default();
        let mut camps = guarded(&mut m, kind);
        let out = steps(&mut camps, &mut m, 600);
        assert!(struck(&out, 50).contains(&(kind.gun().damage, kind.hurt())), "{kind:?}");
        let used = kind.magazine() - camps[0].defences.turrets[0].ammo;
        assert_eq!(used as usize, out.iter().filter(|e| matches!(e, Effect::Tracer { .. })).count());

        camps[0].rt.defences.powered.clear();
        assert!(steps(&mut camps, &mut m, 200).is_empty(), "no power");
        camps[0].rt.defences.powered.push(AT);
        assert_eq!(camps[0].defences.toggle(AT), Some(false));
        assert!(steps(&mut camps, &mut m, 200).is_empty(), "switched off");
        camps[0].defences.toggle(AT);
        camps[0].defences.turrets[0].ammo = 0;
        assert!(steps(&mut camps, &mut m, 200).is_empty(), "no rounds");
    }
}

#[test]
fn the_grid_feeds_a_turret_only_at_its_tier() {
    use crate::core::power::{PowerNode, VoltageTier};
    use crate::core::power_machines::ConsumerKind;
    let tiers = TurretKind::ALL.map(|k| k.consumer().max_tier());
    assert_eq!(tiers, [VoltageTier::Lv, VoltageTier::Mv, VoltageTier::Hv]);
    for kind in TurretKind::ALL {
        assert!(matches!(PowerNode::from_block(kind.block_id(), None), Some(PowerNode::Consumer(c)) if c.kind == kind.consumer()));
        assert_eq!(ConsumerKind::from_block_id(kind.block_id()), Some(kind.consumer()));
    }
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    camps[0].sync_power(&crate::core::power::PowerGrid::default());
    assert!(camps[0].rt.defences.powered.is_empty(), "an empty grid feeds nothing");
}

#[test]
fn a_generator_on_the_grid_makes_a_turret_shoot() {
    use crate::core::power::{CableMaterial, CableSpec, CableThickness, Face, PowerGrid, PowerNode, chunk_of};
    use crate::core::power_machines::{ConsumerState, GeneratorKind, GeneratorState};
    use crate::core::rules::Rules;
    let rules = Rules { power_enabled: true, ..Rules::default() };
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    let (source, cable) = ([AT[0] - 2, 64, AT[2]], [AT[0] - 1, 64, AT[2]]);
    let mut grid = PowerGrid::default();
    let mut generator = GeneratorState::new(GeneratorKind::CombustionLv, Face::East);
    generator.add_fuel_item("minecraft:coal").unwrap();
    grid.set_node(source, PowerNode::Generator(generator));
    grid.set_node(cable, PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)));
    grid.set_node(AT, PowerNode::Consumer(ConsumerState::new(TurretKind::Sentry.consumer())));
    [source, cable, AT].into_iter().for_each(|p| grid.on_chunk_load(chunk_of(p)));
    camps[0].sync_power_with_rules(&grid, &rules);
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "nothing has reached it yet");
    for _ in 0..40 {
        grid.begin_tick();
        grid.step_generators(|_| (false, false), &rules, &mut Vec::new());
        grid.step_consumers(&rules);
    }
    camps[0].sync_power_with_rules(&grid, &Rules { power_enabled: false, ..Rules::default() });
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "power is switched off on the server");
    camps[0].sync_power_with_rules(&grid, &rules);
    assert_eq!(camps[0].rt.defences.powered, [AT]);
    assert!(!struck(&steps(&mut camps, &mut m, 200), 50).is_empty());
}

#[test]
fn a_worn_barrel_is_replaced_by_a_job() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    for (kind, work) in [(TurretKind::Sentry, Work::Haul), (TurretKind::Autocannon, Work::Haul), (TurretKind::Longshot, Work::Smith)] {
        camps[0].defences = Defences::default();
        ready(&mut camps[0], &mut m, AT, Device::Turret(kind));
        let (item, n) = kind.need().items.unwrap();
        stock(&mut m, item, n);
        assert!(board(&camps[0], &m).is_empty(), "full");
        camps[0].defences.turrets[0].ammo = kind.magazine() / 4;
        assert_eq!(board(&camps[0], &m)[0].key, JobKey::RearmDefence { pos: AT, work });
        let id = camps[0].colonists[0].id;
        m.cargo.insert(id, Counts::from([(item.to_owned(), n)]));
        assert_eq!(defences::act(&mut camps[0], 0, &mut m, &Step::RearmDefence { pos: AT }, 0), Ok(true));
        assert_eq!(camps[0].defences.turrets[0].ammo, kind.magazine());
    }
    assert_eq!(turrets::Turret::new(AT, TurretKind::Sentry).ammo, 0, "a new one comes without rounds");
}

#[test]
fn a_turret_needs_to_see_its_target_and_holds_its_fire_for_friends() {
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    m.opaque = vec![[AT[0] + 6, 64, AT[2]], [AT[0] + 6, 65, AT[2]]];
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "a wall between");
    m.opaque.clear();
    let mid = [AT[0] as f64 + 6.5, 64.0, AT[2] as f64 + 0.5];
    m.bodies.push(body(100, Who::Colonist, mid));
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "a colonist in the line of fire");
    m.bodies = vec![body(100, Who::Colonist, mid), body(33, Who::Player, mid), body(7, Who::Player, mid), body(900, Who::Colonist, mid)];
    assert!(steps(&mut camps, &mut m, 200).is_empty(), "nobody here is an enemy");
    war(&mut camps);
    m.bodies.retain(|b| b.uuid == 900);
    assert!(!struck(&steps(&mut camps, &mut m, 200), 900).is_empty());
}

#[test]
fn a_destroyed_turret_blows_up_and_takes_its_neighbour_along() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    let (beside, apart) = ([AT[0] + 2, 64, AT[2]], [AT[0] + 9, 64, AT[2]]);
    for p in [AT, beside, apart] {
        ready(&mut camps[0], &mut m, p, Device::Turret(TurretKind::Sentry));
    }
    let near = [AT[0] as f64 + 0.5, 64.0, AT[2] as f64 + 2.0];
    let behind = [beside[0] as f64 + 3.0, 64.0, beside[2] as f64 + 0.5];
    m.bodies = vec![body(50, Who::Foe, near), body(100, Who::Colonist, near), body(33, Who::Player, near), body(51, Who::Foe, behind)];
    m.opaque = vec![beside];
    let mut down = camps.clone();
    let out = defences::step(&mut down, &mut m, vec![Note::Gone { pos: AT, taken_down: true }], 3);
    assert!(!boomed(&out, Charge::Blast), "its own people took it down");
    assert_eq!(down[0].defences.turrets.len(), 2);

    let out = defences::step(&mut camps, &mut m, vec![Note::Gone { pos: AT, taken_down: false }], 3);
    assert!(boomed(&out, Charge::Blast) && out.contains(&Effect::Remove { pos: beside }));
    assert!(!struck(&out, 50).is_empty() && !struck(&out, 100).is_empty(), "whoever stands beside it");
    assert!(struck(&out, 51).is_empty(), "out of its reach");
    m.opaque.clear();
    let out = defences::step(&mut camps, &mut m, vec![Note::Gone { pos: beside, taken_down: false }], 4);
    assert!(boomed(&out, Charge::Blast) && !struck(&out, 51).is_empty(), "the neighbour's own blast");
    assert!(struck(&out, 33).is_empty(), "never a neutral player");
    assert_eq!(camps[0].defences.turrets.iter().map(|t| t.pos).collect::<Vec<_>>(), [apart]);
}

#[test]
fn turrets_over_the_cap_stay_idle() {
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    let second = [AT[0], 64, AT[2] + 3];
    ready(&mut camps[0], &mut m, second, Device::Turret(TurretKind::Sentry));
    camps[0].set_cap(crate::core::scheduler::Cap::Turrets, Some(1));
    steps(&mut camps, &mut m, 200);
    let left: Vec<bool> = camps[0].defences.turrets.iter().map(|t| t.ammo == t.kind.magazine()).collect();
    assert_eq!(left, [false, true]);
    assert_eq!(camps[0].device_status(second, 0).unwrap().key, "message.foundry_settlements.defence_over_cap");
}

#[test]
fn a_paused_settlements_devices_do_nothing() {
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    ready(&mut camps[0], &mut m, [0, 64, 8], Device::Mortar);
    camps[0].defences.flights.push(Flight { at: [40, 64, 0], shell: Shell::Blast, lands_at: 5 });
    let now = m.time;
    camps[0].rt.last_tick = Some(now);
    camps[0].set_running(false, now);
    let ammo = camps[0].defences.turrets[0].ammo;
    assert!(steps(&mut camps, &mut m, 400).is_empty());
    assert_eq!((camps[0].defences.turrets[0].ammo, camps[0].defences.flights.len()), (ammo, 1));
}

// ---- DEF3

const TUBE: Pos = [4, 64, 0];
const CAMP_SITE: Pos = [60, 64, 0];

fn battery(m: &mut Mock) -> Vec<Camp> {
    let mut camps = duo(m, 1);
    ready(&mut camps[0], m, TUBE, Device::Mortar);
    camps
}

fn fire(camps: &mut [Camp], m: &mut Mock, shell: Shell) -> Result<bool, Reason> {
    let (id, now) = (camps[0].colonists[0].id, m.time);
    m.cargo.insert(id, Counts::from([(shell.item().to_owned(), 1)]));
    defences::act(&mut camps[0], 0, m, &Step::FireMortar { pos: TUBE, shell }, now)
}

#[test]
fn a_better_gunner_scatters_less_and_no_shell_leaves_its_circle() {
    let away = 60.0;
    let spreads: Vec<f64> = (1..=crate::core::people::MAX_LEVEL).map(|s| mortars::scatter(s, away)).collect();
    assert!(spreads.windows(2).all(|w| w[1] < w[0]), "{spreads:?}");
    assert!(mortars::scatter(5, 100.0) > mortars::scatter(5, 20.0), "farther is worse");
    for spread in [spreads[0], *spreads.last().unwrap()] {
        let off = |seed| { let [x, z] = mortars::landing(CAMP_SITE, spread, seed); f64::from(x - CAMP_SITE[0]).hypot(f64::from(z - CAMP_SITE[2])) };
        let falls: Vec<f64> = (0..500).map(off).collect();
        assert!(falls.iter().all(|d| *d <= spread + 1.0) && falls.iter().any(|d| *d > spread * 0.6));
    }
}

#[test]
fn an_ordered_mortar_uses_a_shell_a_round_and_reports_done() {
    let mut m = Mock::default();
    let mut camps = battery(&mut m);
    stock(&mut m, Shell::Blast.item(), 4);
    assert!(board(&camps[0], &m).is_empty(), "nothing to shoot at");
    mortars::order(&mut camps, 0, MortarOrder { at: CAMP_SITE, rounds: 2, shell: None }).unwrap();
    assert_eq!(board(&camps[0], &m)[0].detail, Detail::FireMortar { shell: Shell::Blast });

    let id = camps[0].colonists[0].id;
    assert!(defences::act(&mut camps[0], 0, &mut m, &Step::FireMortar { pos: TUBE, shell: Shell::Blast }, 0).is_err(), "no shell in hand");
    assert!(camps[0].defences.flights.is_empty());
    assert_eq!(fire(&mut camps, &mut m, Shell::Blast), Ok(true));
    assert_eq!(m.cargo[&id].get(Shell::Blast.item()).copied().unwrap_or(0), 0);
    assert_eq!(camps[0].defences.flights.len(), 1);
    assert!(board(&camps[0], &m).is_empty(), "the tube cools");
    m.time += mortars::COOLDOWN;
    assert_eq!(fire(&mut camps, &mut m, Shell::Blast), Ok(true));
    assert_eq!(camps[0].defences.order, None, "both rounds are off");
}

#[test]
fn a_shell_lands_and_hurts_foes_burns_or_stuns_but_spares_friends() {
    for shell in Shell::ALL {
        let mut m = Mock::default();
        let mut camps = battery(&mut m);
        camps[0].defences.flights.push(Flight { at: CAMP_SITE, shell, lands_at: 10 });
        let near = on([CAMP_SITE[0] + 1, 64, 0]);
        m.bodies = vec![Body { construct: true, ..body(50, Who::Foe, near) }, body(100, Who::Colonist, near), body(33, Who::Player, near)];
        assert!(!steps(&mut camps, &mut m, 9).iter().any(|e| matches!(e, Effect::Boom { .. })), "still flying");
        let out = steps(&mut camps, &mut m, 1);
        assert!(boomed(&out, shell.yields().charge));
        assert_eq!(struck(&out, 50).is_empty(), shell == Shell::Pulse);
        assert_eq!(out.iter().any(|e| matches!(e, Effect::Burn { body: 50, .. })), shell == Shell::Flame);
        assert_eq!(out.contains(&Effect::Pulse { body: 50, construct: true }), shell == Shell::Pulse);
        assert!(struck(&out, 100).is_empty() && struck(&out, 33).is_empty());
        assert!(camps[0].defences.flights.is_empty());
    }
    assert!(Shell::Starfall.yields().radius > 2.0 * Shell::Blast.yields().radius);
}

#[test]
fn no_mortar_fires_into_a_neighbours_land_without_a_war() {
    let mut m = Mock::default();
    let mut camps = battery(&mut m);
    let there = [104, 64, 0];
    camps[0].claim_radius = 2;
    camps[1] = { let mut b = Camp::new(RIVAL, "Rival", there); b.colony_id = 2; b.claim_radius = 1; b };
    let ask = |at, shell| MortarOrder { at, rounds: 1, shell };
    assert_eq!(mortars::order(&mut camps, 0, ask(there, None)), Err(OrderRefusal::Protected));
    assert_eq!(camps[0].defences.order, None);
    // A shell already on its way when peace came is a dud.
    camps[0].defences.flights.push(Flight { at: there, shell: Shell::Blast, lands_at: 1 });
    m.bodies = vec![body(50, Who::Foe, on(there))];
    assert!(steps(&mut camps, &mut m, 2).is_empty());
    assert_eq!(mortars::order(&mut camps, 0, ask([6, 64, 0], None)), Err(OrderRefusal::OutOfRange), "too near");
    assert_eq!(mortars::order(&mut camps, 0, ask([900, 64, 0], None)), Err(OrderRefusal::OutOfRange));
    war(&mut camps);
    assert!(may_target(&camps, 0, Weapon::Mortar, Target::Foe, there));
    assert_eq!(mortars::order(&mut camps, 0, ask(there, None)), Ok(()));
}

#[test]
fn mortars_find_raiders_themselves_unless_they_hold() {
    let mut m = Mock::default();
    let mut camps = battery(&mut m);
    stock(&mut m, Shell::Flame.item(), 1);
    stock(&mut m, Shell::Starfall.item(), 1);
    camps[0].rt.threats = vec![Creature { handle: 70, hostile: true, pos: on(CAMP_SITE), ..Default::default() }];
    steps(&mut camps, &mut m, mortars::AIM_EVERY);
    assert_eq!(camps[0].rt.defences.mortar_target, None, "a stray monster is not worth a shell");
    camps[0].rt.defence.raiders = vec![70];
    steps(&mut camps, &mut m, mortars::AIM_EVERY);
    assert_eq!(camps[0].rt.defences.mortar_target, Some(CAMP_SITE));
    assert_eq!(board(&camps[0], &m)[0].detail, Detail::FireMortar { shell: Shell::Flame }, "the rare one only when named");
    camps[0].defences.hold = true;
    steps(&mut camps, &mut m, mortars::AIM_EVERY);
    assert_eq!(camps[0].rt.defences.mortar_target, None);
    mortars::order(&mut camps, 0, MortarOrder { at: CAMP_SITE, rounds: 1, shell: Some(Shell::Starfall) }).unwrap();
    assert_eq!(board(&camps[0], &m)[0].detail, Detail::FireMortar { shell: Shell::Starfall });
}

#[test]
fn an_order_without_its_shell_waits_and_the_mortars_go_on_by_themselves() {
    let mut m = Mock::default();
    let mut camps = battery(&mut m);
    let there = [70, 64, 20];
    stock(&mut m, Shell::Blast.item(), 4);
    camps[0].rt.threats = vec![Creature { handle: 70, hostile: true, pos: on(CAMP_SITE), ..Default::default() }];
    camps[0].rt.defence.raiders = vec![70];
    let order = MortarOrder { at: there, rounds: 1, shell: Some(Shell::Starfall) };
    mortars::order(&mut camps, 0, order.clone()).unwrap();
    assert!(board(&camps[0], &m).is_empty());
    steps(&mut camps, &mut m, mortars::AIM_EVERY);
    assert_eq!(camps[0].rt.defences.mortar_target, Some(CAMP_SITE));
    assert_eq!(board(&camps[0], &m)[0].detail, Detail::FireMortar { shell: Shell::Blast });
    fire(&mut camps, &mut m, Shell::Starfall).unwrap();
    assert!(camps[0].defences.flights.is_empty(), "the rare shell is not spent on another target");
    fire(&mut camps, &mut m, Shell::Blast).unwrap();
    assert_eq!((camps[0].defences.flights.len(), camps[0].defences.order.as_ref()), (1, Some(&order)), "no round of the order is used up");

    stock(&mut m, Shell::Starfall.item(), 1);
    steps(&mut camps, &mut m, mortars::COOLDOWN + mortars::AIM_EVERY);
    assert_eq!(camps[0].rt.defences.mortar_target, Some(there));
    fire(&mut camps, &mut m, Shell::Starfall).unwrap();
    assert_eq!(camps[0].defences.order, None);
}

#[test]
fn a_gunner_who_can_fight_loads_and_fires_the_mortar_and_nobody_else() {
    use crate::core::backstories::Backstory;
    let shots = |story: Option<[&str; 2]>| {
        let mut m = Mock::default();
        let mut camps = battery(&mut m);
        for x in -4..=14 {
            for z in -4..=14 {
                put(&mut m, [x, 63, z], "minecraft:stone");
            }
        }
        stock(&mut m, Shell::Blast.item(), 1);
        let c = &mut camps[0].colonists[0];
        c.traits.clear();
        if let Some([child, adult]) = story {
            let id = |s: &str| Some(format!("foundry_settlements:{s}"));
            c.begin_with(Backstory { childhood: id(child), adulthood: id(adult) });
            assert!(c.incapable_of_violence());
        }
        c.hired = Some(Work::Guard);
        c.priorities.set(Work::Guard, 1);
        mortars::order(&mut camps, 0, MortarOrder { at: CAMP_SITE, rounds: 1, shell: None }).unwrap();
        run(&mut camps[0], &mut m, 3_000, |c, _| !c.defences.flights.is_empty());
        camps[0].defences.flights.len()
    };
    assert_eq!(shots(None), 1);
    assert_eq!(shots(Some(["temple_novice", "farmhand"])), 0);
}

#[test]
fn switching_a_mortar_on_by_hand_ends_a_hold_order() {
    let mut m = Mock::default();
    let mut camps = battery(&mut m);
    camps[0].defences.hold = true;
    assert_eq!(camps[0].device_status(TUBE, 0).unwrap().key, "message.foundry_settlements.defence_mortar_hold");
    assert_eq!(camps[0].defences.toggle(TUBE), Some(true));
    assert!(!camps[0].defences.hold);
    assert_eq!(camps[0].defences.toggle(TUBE), Some(false));
    assert_eq!(camps[0].device_status(TUBE, 0).unwrap().key, "message.foundry_settlements.defence_off");
}

#[test]
fn only_what_changes_the_ledger_is_saved_at_once() {
    let mut m = Mock::default();
    let mut camps = guarded(&mut m, TurretKind::Sentry);
    let out = steps(&mut camps, &mut m, 200);
    assert!(!out.is_empty() && out.iter().all(|e| !e.is_lasting()), "shots");
    m.bodies[0].feet = on(TUBE);
    ready(&mut camps[0], &mut m, TUBE, Device::Trap(TrapKind::BlastMine));
    assert!(steps(&mut camps, &mut m, 8).iter().any(Effect::is_lasting));
}

#[test]
fn the_starfall_shell_is_only_ever_bought_from_an_exotic_merchant() {
    let has = |kind, r| traders::make_offers(kind, r).iter().any(|o| o.item == Shell::Starfall.item());
    let seen = (0..400).filter(|&r| has(traders::Kind::Exotic, r)).count();
    assert!((10..=80).contains(&seen), "rare, but it comes: {seen}");
    assert!((0..400).all(|r| !has(traders::Kind::Bulk, r) && !has(traders::Kind::Combat, r)));
    let recipes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/recipe");
    let made = |s: Shell| recipes.join(format!("{}.json", crate::core::short(s.item()))).is_file();
    assert!(!made(Shell::Starfall) && made(Shell::Blast) && made(Shell::Flame) && made(Shell::Pulse));
}

// ---- DEF4

#[test]
fn cover_counts_only_on_the_side_the_shot_comes_from() {
    let victim = [0, 64, 0];
    let east = |p: Pos| if p == [1, 64, 0] { cover::LOW } else { 0.0 };
    let from = |x: f64, z: f64| cover::chance(&east, victim, [x, 64.0, z]);
    assert!((from(20.5, 0.5) - cover::LOW).abs() < 1e-9, "head on");
    assert!(from(20.5, 10.5) < from(20.5, 0.5) && from(20.5, 10.5) > 0.0, "less at an angle");
    assert_eq!((from(-20.0, 0.5), from(0.5, 20.0), from(1.5, 0.5)), (0.0, 0.0, 0.0), "from behind, the side, point blank");
    let wall = |p: Pos| if p == [1, 64, 0] { cover::WALL } else { 0.0 };
    assert!(cover::chance(&wall, victim, [20.5, 64.0, 0.5]) > from(20.5, 0.5));

    assert_eq!(cover::of_block(cover::SANDBAGS, false, false), cover::LOW);
    assert_eq!(cover::of_block(cover::TIMBER, false, false), cover::LOW);
    assert_eq!(cover::of_block("minecraft:stone", true, true), cover::WALL, "a wall's corner");
    assert_eq!(cover::of_block("minecraft:short_grass", false, false), 0.0);
    let stopped = (0..2_000).filter(|&shot| cover::stops(0.55, shot, 9)).count();
    assert!((1_000..1_200).contains(&stopped), "{stopped}");
}

#[test]
fn sandbags_make_a_turret_miss_more() {
    let hits = |bags: bool| {
        let mut m = Mock::default();
        let mut camps = guarded(&mut m, TurretKind::Sentry);
        let foe = block_of(m.bodies[0].feet);
        m.blocks.insert([foe[0] - 1, 64, foe[2]], BlockView::Air);
        if bags {
            put(&mut m, [foe[0] - 1, 64, foe[2]], cover::SANDBAGS);
        }
        struck(&steps(&mut camps, &mut m, 1_500), 50).len()
    };
    let (open, covered) = (hits(false), hits(true));
    assert!(covered * 3 < open * 2 && covered > 0, "{covered} against {open}");
}

#[test]
fn a_popper_bursts_by_itself_near_a_fire_and_is_loaded_again() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 1);
    camps[0].rt.blaze.settings.spread = false;
    ready(&mut camps[0], &mut m, AT, Device::Trap(TrapKind::QuenchPopper));
    m.bodies = vec![body(50, Who::Foe, on(AT))];
    assert!(steps(&mut camps, &mut m, 40).is_empty(), "a step does not set it off");
    let (near, far) = ([AT[0] + 3, 64, AT[2]], [AT[0] - 14, 64, AT[2]]);
    for p in [near, far] {
        put(&mut m, p, "minecraft:bookshelf");
        assert!(camps[0].ignite_at(&mut m, p, 1.0, Cause::Debug));
    }
    let loose = [AT[0] + 2, 65, AT[2] - 4];
    put(&mut m, loose, "minecraft:fire");
    let out = steps(&mut camps, &mut m, 1);
    assert!(boomed(&out, Charge::Foam));
    assert!(camps[0].fires.clears.contains(&loose), "a flame no record owned goes out too");
    assert_eq!(camps[0].fires.fires.iter().map(|f| f.at).collect::<Vec<_>>(), [far], "only what it reaches");
    assert!(!camps[0].rt.filth.queue.is_empty(), "foam lies about");
    assert!(!camps[0].defences.traps[0].armed);
    m.time += COOLDOWN;
    m.bodies.clear();
    camps[0].fires.fires.clear();
    stock(&mut m, "minecraft:clay_ball", 2);
    assert_eq!(board(&camps[0], &m)[0].key, JobKey::RearmDefence { pos: AT, work: Work::Haul });
}

// ---- the ledger

#[test]
fn placed_and_vanished_blocks_reach_the_ledger_of_the_land_they_stand_on() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 0);
    let there = [FAR[0] + 3, 64, 3];
    for (p, d) in [(AT, Device::Mortar), (there, Device::Turret(TurretKind::Longshot)), ([9_000, 64, 0], Device::Mortar)] {
        put(&mut m, p, d.block_id());
        defences::step(&mut camps, &mut m, vec![Note::Placed { pos: p, device: d }], 1);
    }
    assert_eq!((camps[0].defences.len(), camps[1].defences.len()), (1, 1), "nobody keeps the one in the wild");
    m.blocks.insert(AT, BlockView::Air);
    steps(&mut camps, &mut m, 200);
    assert!(camps[0].defences.is_empty(), "gone without a word");
    for k in 0..defences::MAX_DEVICES as i32 {
        assert!(camps[0].defences.track([k, 70, 0], Device::Mortar));
    }
    assert!(!camps[0].defences.track([0, 71, 0], Device::Mortar), "full");
}

#[test]
fn defences_are_saved_and_older_saves_load() {
    let mut m = Mock::default();
    let mut camps = duo(&mut m, 0);
    let plain = serde_json::to_value(&camps[0]).unwrap();
    assert!(plain.get("defences").is_none(), "nothing to save");
    let old: Camp = serde_json::from_value(plain).unwrap();
    assert!(old.defences.is_empty());

    for (k, d) in TrapKind::ALL.map(Device::Trap).into_iter().chain(TurretKind::ALL.map(Device::Turret)).chain([Device::Mortar]).enumerate() {
        camps[0].defences.track([k as i32, 64, 8], d);
        assert_eq!(Device::of_block(d.block_id()), Some(d));
    }
    let d = &mut camps[0].defences;
    d.flights.push(Flight { at: CAMP_SITE, shell: Shell::Starfall, lands_at: 9 });
    d.order = Some(MortarOrder { at: CAMP_SITE, rounds: 3, shell: Some(Shell::Pulse) });
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camps[0]).unwrap()).unwrap();
    assert_eq!(back.defences, camps[0].defences);
    let bare: Defences = serde_json::from_str(r#"{"traps":[{"pos":[1,2,3],"kind":"blast_mine"}],"turrets":[{"pos":[1,2,4],"kind":"sentry"}],"mortars":[{"pos":[1,2,5]}]}"#).unwrap();
    assert!(!bare.traps[0].armed && bare.turrets[0].on && bare.mortars[0].on && !bare.hold);
}
