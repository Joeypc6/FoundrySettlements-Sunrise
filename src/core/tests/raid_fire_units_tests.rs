use super::*;
use crate::core::body::Rng;
use crate::core::claims::Claim;
use crate::core::fire::{self, Cause};
use crate::core::raid_ai::RaidAi;
use crate::core::raid_fire_units::{self as rfu, FIRE_ARCHER_ONE_IN, FIRE_ARCHER_RAID_SIZE, PHARAOH, TORCH_COOLDOWN, TORCH_ITEM};
use crate::core::raids::{Active, Culture, Member, Phase, Point, Role};
use std::collections::BTreeSet;

const OWNER: u128 = 0xB0B;
const SHELF: &str = "minecraft:bookshelf";

fn put(m: &mut Mock, p: Pos, id: &str) {
    m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
}

fn camp_with_raid(count: u32, culture: Culture, phase: Phase) -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Ashford", [0, 64, 0]);
    camp.rt.blaze.settings = fire::Settings::default();
    let mut m = Mock { time: 1000, ..Mock::default() };
    let mut members = Vec::new();
    let archer_kind = crate::core::raiders::kind_of(culture, Role::Archer);
    let melee_kind = crate::core::raiders::kind_of(culture, Role::Melee);
    let chief_kind = crate::core::raiders::kind_of(culture, Role::Chief);
    for i in 0..count {
        let kind = if i == 0 {
            chief_kind
        } else if i % 3 == 1 {
            archer_kind
        } else {
            melee_kind
        };
        let uuid = 100 + u128::from(i);
        m.raid.raiders.insert(uuid, (kind, [10.5, 64.0, 10.5]));
        members.push(Member { uuid, kind: kind.to_owned(), elite: false, turned_record: None });
    }
    camp.raids.active = Some(Active {
        culture,
        started: 1000,
        phase,
        amount: count,
        initial: count,
        points: vec![Point { spawn: [40, 64, 0], members, ..Point::default() }],
        ..Active::default()
    });
    (camp, m)
}

#[test]
fn small_raid_below_eight_assigns_no_torches_or_fire_archers() {
    let (mut camp, mut m) = camp_with_raid(7, Culture::Barbarian, Phase::Raiding);
    rfu::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fire.torches.is_empty());
    assert!(camp.raid_ai.fire.fire_archers.is_empty());
    assert!(m.raid.offhand.is_empty());
}

#[test]
fn raid_of_ten_assigns_one_in_five_torches_and_archers() {
    let (mut camp, mut m) = camp_with_raid(10, Culture::Barbarian, Phase::Raiding);
    rfu::tick(&mut camp, &mut m);
    assert_eq!(camp.raid_ai.fire.torches.len(), 2);
    for t in &camp.raid_ai.fire.torches {
        assert_eq!(m.raid.offhand.get(&t.uuid).and_then(|o| o.as_deref()), Some(TORCH_ITEM));
    }
    let mut total_archers = 0usize;
    let mut chosen_archers = 0usize;
    let pool: Vec<u128> = (1..=10).collect();
    for seed in 1..=200u64 {
        let mut rng = Rng::new(seed * 7919);
        chosen_archers += rfu::select_one_in(&pool, 10, FIRE_ARCHER_RAID_SIZE, FIRE_ARCHER_ONE_IN, &mut rng).len();
        total_archers += pool.len();
    }
    assert_eq!(chosen_archers * 5, total_archers);
}

#[test]
fn torch_carrier_lights_flammable_wall_after_40_ticks_and_joins_incident() {
    let wall: Pos = [11, 64, 10];
    let (mut camp, mut m) = camp_with_raid(10, Culture::Barbarian, Phase::Raiding);
    put(&mut m, wall, SHELF);
    rfu::tick(&mut camp, &mut m);
    camp.raid_ai.fire.torches.truncate(1);
    let carrier = camp.raid_ai.fire.torches[0].uuid;
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [10.5, 64.0, 10.5];
    let mut good_seed = 1u64;
    while !Rng::new(good_seed).chance(fire::raider::TORCH_CHANCE) {
        good_seed += 1;
    }
    camp.raid_ai.fire.rng = good_seed;
    rfu::tick(&mut camp, &mut m);
    assert_eq!(camp.raid_ai.fire.torches[0].working, Some((wall, 1000)));
    m.time = 1039;
    rfu::tick(&mut camp, &mut m);
    assert!(camp.fires.at(wall).is_none(), "not before 40 ticks");
    m.time = 1040;
    rfu::tick(&mut camp, &mut m);
    let f = camp.fires.at(wall).expect("wall should ignite at 40 ticks");
    assert_eq!(f.cause, Cause::Raider);
    assert!((f.size - fire::raider::TORCH_SIZE).abs() < 1e-5);
    assert!(f.incident > 0, "new fire joins an incident");
    assert_eq!(camp.raid_ai.fire.torches[0].cooldown_until, 1040 + TORCH_COOLDOWN);
}

#[test]
fn torch_carrier_waits_full_600_tick_cooldown_after_attempt() {
    let wall1: Pos = [11, 64, 10];
    let wall2: Pos = [10, 64, 11];
    let (mut camp, mut m) = camp_with_raid(10, Culture::Barbarian, Phase::Raiding);
    put(&mut m, wall1, SHELF);
    put(&mut m, wall2, SHELF);
    rfu::tick(&mut camp, &mut m);
    camp.raid_ai.fire.torches.truncate(1);
    let carrier = camp.raid_ai.fire.torches[0].uuid;
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [10.5, 64.0, 10.5];
    let mut fail_seed = 1u64;
    while Rng::new(fail_seed).chance(fire::raider::TORCH_CHANCE) {
        fail_seed += 1;
    }
    camp.raid_ai.fire.rng = fail_seed;
    rfu::tick(&mut camp, &mut m);
    m.time = 1040;
    rfu::tick(&mut camp, &mut m);
    assert!(camp.fires.fires.is_empty(), "failed 35% roll");
    assert_eq!(camp.raid_ai.fire.torches[0].cooldown_until, 1640);
    m.time = 1639;
    rfu::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fire.torches[0].working.is_none(), "still on cooldown");
    m.time = 1640;
    rfu::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fire.torches[0].working.is_some(), "cooldown elapsed");
}

#[test]
fn torch_carrier_respects_preparing_phase_arson_off_and_claim_boundary() {
    let wall: Pos = [11, 64, 10];
    let (mut camp, mut m) = camp_with_raid(10, Culture::Barbarian, Phase::Preparing);
    put(&mut m, wall, SHELF);
    rfu::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fire.torches[0].working.is_none(), "no arson while preparing");

    camp.raids.active.as_mut().unwrap().phase = Phase::Raiding;
    camp.rt.blaze.settings.arson = false;
    rfu::tick(&mut camp, &mut m);
    for t in &camp.raid_ai.fire.torches {
        assert_eq!(m.raid.offhand.get(&t.uuid).and_then(|o| o.as_deref()), None, "torch put away when arson is off");
        assert!(t.working.is_none());
    }

    camp.rt.blaze.settings.arson = true;
    camp.raid_ai.fire.torches.truncate(1);
    let carrier = camp.raid_ai.fire.torches[0].uuid;
    let rim_wall: Pos = [82, 64, 0];
    assert!(!Claim::of(&camp).holds(rim_wall));
    assert!(camp.fire_footprint().contains(rim_wall));
    put(&mut m, rim_wall, SHELF);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [81.5, 64.0, 0.5];
    rfu::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fire.torches[0].working.is_none(), "no torch fires outside claims");
}

#[test]
fn burning_arrow_hit_uses_projectile_chance_and_respects_arson_and_claims() {
    let wall: Pos = [12, 64, 10];
    let stone: Pos = [13, 64, 10];
    let outside: Pos = [82, 64, 0];
    let (mut camp, mut m) = camp_with_raid(5, Culture::Egyptian, Phase::Raiding);
    put(&mut m, wall, SHELF);
    put(&mut m, stone, "minecraft:stone");
    put(&mut m, outside, SHELF);

    assert!(!rfu::on_arrow_hit(&mut camp, &mut m, stone), "stone cannot catch");
    assert!(!rfu::on_arrow_hit(&mut camp, &mut m, outside), "no fire outside claim");

    camp.rt.blaze.settings.arson = false;
    assert!(!rfu::on_arrow_hit(&mut camp, &mut m, wall), "arson off stops burning arrows");

    camp.rt.blaze.settings.arson = true;
    let mut hit_seed = 1u64;
    while !Rng::new(hit_seed).chance(fire::projectile_chance(1.0)) {
        hit_seed += 1;
    }
    camp.raid_ai.fire.rng = hit_seed;
    assert!(rfu::on_arrow_hit(&mut camp, &mut m, wall));
    let f = camp.fires.at(wall).expect("arrow lit bookshelf");
    assert_eq!(f.cause, Cause::Raider);
    assert!((f.size - fire::PROJECTILE_SIZE).abs() < 1e-5);
    assert!(f.incident > 0);
}

#[test]
fn pharaoh_always_shoots_fire_arrows_and_old_saves_load() {
    let empty = BTreeSet::new();
    assert!(rfu::is_fire_shooter(PHARAOH, None, &empty));
    assert!(!rfu::is_fire_shooter("foundry_settlements:archerbarbarian", Some(42), &empty));
    let mut set = BTreeSet::new();
    set.insert(42);
    assert!(rfu::is_fire_shooter("foundry_settlements:archerbarbarian", Some(42), &set));

    let old_json = r#"{"groups":[]}"#;
    let ai: RaidAi = serde_json::from_str(old_json).expect("old save without fire field loads");
    assert!(ai.fire.is_empty());
}

#[test]
fn a_carrier_without_two_working_hands_puts_the_torch_away() {
    let (mut camp, mut m) = camp_with_raid(10, Culture::Barbarian, Phase::Raiding);
    rfu::tick(&mut camp, &mut m);
    let carrier = camp.raid_ai.fire.torches[0].uuid;
    assert_eq!(m.raid.offhand.get(&carrier).and_then(|o| o.as_deref()), Some(TORCH_ITEM));
    m.raid.one_handed.insert(carrier);
    rfu::tick(&mut camp, &mut m);
    assert_eq!(m.raid.offhand.get(&carrier).and_then(|o| o.as_deref()), None);
}
