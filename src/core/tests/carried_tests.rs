//! A player carries a downed colonist (Carry On): who may, where it is set down, and what happens on the way.

use super::*;
use crate::core::animals::trained::pick_colonist_bed;
use crate::core::blueprint::Blueprint;
use crate::core::body::{Body, Damage, Kind as PartKind, Medicine, Rest, Rng, Side};
use crate::core::carried::{Animal, MayCarry, SetDown, animal, animal_allowed, corpse_picked_up, may_carry, may_carry_corpse};
use crate::core::corpses;
use crate::core::events::{Guest, Rescue, Role};
use crate::core::jobs::{Action, Stage};
use crate::core::permissions::Rank;
use crate::core::prison::{self, Kind};
use crate::core::rules::{CarryRules, Rules};
use crate::core::surgery::Bed as TableBed;

const OWNER: u128 = 7;
const OFFICER: u128 = 8;
const FRIEND: u128 = 9;
const STRANGER: u128 = 10;
const BED: Pos = [4, 64, 4];
const SICKBED: Pos = [8, 64, 4];

fn down(camp: &mut Camp, m: &mut Mock, i: usize) -> ColonistId {
    camp.colonists[i].body.blood = 0.15;
    camp.update_downed(i, m, 0);
    camp.colonists[i].id
}

/// Two colonists, C1 down; an ordinary bed and a hospital bed.
fn ward(m: &mut Mock) -> (Camp, ColonistId) {
    let mut camp = camp_with(2, m);
    for bed in [BED, SICKBED] {
        for p in [bed, [bed[0], bed[1], bed[2] + 1]] {
            m.blocks.insert(p, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
        }
    }
    camp.rt.beds = vec![BED, SICKBED];
    camp.rt.doctor_beds = vec![SICKBED];
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    let id = down(&mut camp, m, 1);
    (camp, id)
}

fn carry(camp: &mut Camp, m: &mut Mock, id: ColonistId, to: SetDown) {
    camp.player_picked_up(id);
    camp.player_set_down(id, to, [1, 64, 1], 5);
    camp.apply_set_downs(m, 5);
}

fn patient(camp: &Camp, id: ColonistId) -> &Colonist {
    &camp.colonists[camp.index(id).unwrap()]
}

fn add_prison(camp: &mut Camp) -> Vec<Pos> {
    let json = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/prison1.json");
    let bp = Blueprint::from_import("warden_hut_1", "medievaloak", json).unwrap();
    let order = camp.add_order(bp, [20, 64, 20], 0, None).unwrap();
    camp.orders.iter_mut().find(|o| o.id == order).unwrap().done = true;
    let station = camp.orders[0].at([0, 0, 0]);
    camp.workplaces.push(Workplace { id: 50, work: Work::Warden, tier: 1, origin: [20, 64, 20], rot: 0, station, upgrading: None, style: None, building: String::new() });
    camp.jail_cells().into_iter().map(|c| c.cot).collect()
}

#[test]
fn only_a_rank_that_manages_the_colony_carries_a_downed_colonist() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.permissions.set_rank(OFFICER, Rank::Officer);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), OWNER, id, false), MayCarry::Yes);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), OFFICER, id, false), MayCarry::Yes);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), FRIEND, id, false), MayCarry::NotYours);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), STRANGER, id, false), MayCarry::NotYours);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), STRANGER, id, true), MayCarry::Yes);
    let standing = camp.colonists[0].id;
    assert_eq!(camp.may_player_carry(&CarryRules::default(), OWNER, standing, false), MayCarry::NotDowned);
}

#[test]
fn a_downed_prisoner_needs_only_access() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    let cot = add_prison(&mut camp)[0];
    let i = camp.index(id).unwrap();
    assert!(camp.imprison(i, cot, 0));
    assert_eq!(camp.may_player_carry(&CarryRules::default(), FRIEND, id, false), MayCarry::Yes);
    assert_eq!(camp.may_player_carry(&CarryRules::default(), STRANGER, id, false), MayCarry::NotYours);
}

#[test]
fn another_colony_decides_for_its_own_and_unknown_people_refuse() {
    let mut m = Mock::default();
    let (camp, id) = ward(&mut m);
    let uuid = patient(&camp, id).uuid;
    let mut other = Camp::new(STRANGER, "Other", [200, 64, 200]);
    other.recruit(900, "O0", 0).unwrap();
    let mut camps = vec![other, camp];
    assert_eq!(may_carry(&camps, &CarryRules::default(), STRANGER, uuid, false), MayCarry::NotYours);
    camps[1].permissions.set_rank(STRANGER, Rank::Officer);
    assert_eq!(may_carry(&camps, &CarryRules::default(), STRANGER, uuid, false), MayCarry::Yes);
    assert_eq!(may_carry(&camps, &CarryRules::default(), OWNER, 555, false), MayCarry::NotCarryable, "a traveller or trader is on no roster");
}

#[test]
fn a_hospital_bed_makes_a_patient() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    carry(&mut camp, &mut m, id, SetDown::Bed(SICKBED));
    let c = patient(&camp, id);
    assert_eq!((c.sickbed, c.bed), (Some(SICKBED), None));
    assert!(matches!(c.task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)));
    assert_eq!(m.laid, vec![(id, SICKBED)]);
    assert_eq!(m.bodies_down.get(&id), Some(&(false, false)));
}

#[test]
fn a_vanilla_bed_in_the_claim_is_lain_in_but_never_owned_also_by_its_foot() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    carry(
        &mut camp,
        &mut m,
        id,
        SetDown::Bed([BED[0], BED[1], BED[2] + 1]),
    );
    let c = patient(&camp, id);
    assert_eq!((c.sickbed, c.bed), (None, None));
    assert!(matches!(
        c.task.as_ref().map(|t| &t.kind),
        Some(TaskKind::Sleep)
    ));
    assert_eq!(m.laid, vec![(id, BED)]);
}

#[test]
fn an_ordinary_mod_bed_is_slept_in_and_owned_if_free() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    for (p, part) in [(BED, "head"), ([BED[0], BED[1], BED[2] - 1], "foot")] {
        block(&mut m, p, "foundry_settlements:single_bed");
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    carry(&mut camp, &mut m, id, SetDown::Bed(BED));
    let c = patient(&camp, id);
    assert_eq!((c.sickbed, c.bed), (None, Some(BED)));
    assert_eq!(m.laid, vec![(id, BED)]);
}

#[test]
fn a_patient_in_an_unowned_vanilla_bed_heals_as_in_a_bed() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    carry(&mut camp, &mut m, id, SetDown::Bed(BED));
    let i = camp.index(id).unwrap();
    assert_heals_as(&mut camp, &mut m, i, Rest::Bed);
}

#[test]
fn a_patient_in_an_unowned_mod_bed_still_heals_as_on_the_ground() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    for (p, part) in [(BED, "head"), ([BED[0], BED[1], BED[2] - 1], "foot")] {
        block(&mut m, p, "foundry_settlements:single_bed");
        m.props.insert((p, "part".into()), part.into());
        m.props.insert((p, "facing".into()), "south".into());
    }
    let i = camp.index(id).unwrap();
    camp.settle_in_bed(i, BED, 0);
    assert_eq!(camp.colonists[i].bed, None);
    assert_heals_as(&mut camp, &mut m, i, Rest::Ground);
}

fn assert_heals_as(camp: &mut Camp, m: &mut Mock, i: usize, rest: Rest) {
    let torso = camp.colonists[i]
        .body
        .find(PartKind::Torso, Side::Center)
        .unwrap();
    camp.colonists[i].body.hurt(torso, 20.0, Damage::Blunt);
    camp.colonists[i].body_rng = Rng::new(1);
    let (mut body, mut rng) = (
        camp.colonists[i].body.clone(),
        camp.colonists[i].body_rng.clone(),
    );
    body.tick(&mut rng, 1.0, rest);
    camp.rt.body_acc = 999.0;
    camp.tick(m);
    let wounds = |b: &Body| {
        b.parts
            .iter()
            .flat_map(|p| p.injuries.iter())
            .map(|i| i.hp)
            .sum::<f32>()
    };
    assert!((wounds(&camp.colonists[i].body) - wounds(&body)).abs() < 1e-4);
}

#[test]
fn a_second_patient_is_not_laid_on_an_occupied_vanilla_bed() {
    let mut m = Mock::default();
    let (mut camp, first) = ward(&mut m);
    carry(&mut camp, &mut m, first, SetDown::Bed(BED));
    let second = down(&mut camp, &mut m, 0);
    carry(&mut camp, &mut m, second, SetDown::Bed(BED));
    assert_eq!(m.laid, vec![(first, BED)]);
}

#[test]
fn a_patient_in_an_unowned_vanilla_bed_can_be_operated_on() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    carry(&mut camp, &mut m, id, SetDown::Bed(BED));
    let i = camp.index(id).unwrap();
    assert_ne!(
        camp.operation_setting(0, i, Medicine::None, &m).bed,
        TableBed::None
    );
}

#[test]
fn an_occupied_vanilla_bed_is_free_again_once_its_patient_leaves() {
    let mut m = Mock::default();
    let (mut camp, first) = ward(&mut m);
    carry(&mut camp, &mut m, first, SetDown::Bed(BED));
    let second = down(&mut camp, &mut m, 0);
    carry(&mut camp, &mut m, second, SetDown::Bed(BED));
    assert_eq!(m.laid, vec![(first, BED)]);
    carry(&mut camp, &mut m, first, SetDown::Elsewhere);
    carry(&mut camp, &mut m, second, SetDown::Bed(BED));
    assert_eq!(m.laid, vec![(first, BED), (second, BED)]);
    assert_eq!(patient(&camp, first).bed, None);
    assert_eq!(patient(&camp, second).bed, None);
}

#[test]
fn a_woken_patient_no_longer_occupies_the_vanilla_bed() {
    let mut m = Mock::default();
    let (mut camp, first) = ward(&mut m);
    carry(&mut camp, &mut m, first, SetDown::Bed(BED));
    let i = camp.index(first).unwrap();
    camp.colonists[i].asleep = false;
    let second = down(&mut camp, &mut m, 0);
    carry(&mut camp, &mut m, second, SetDown::Bed(BED));
    assert_eq!(m.laid, vec![(first, BED), (second, BED)]);
}

#[test]
fn surgery_finds_no_stale_table_after_the_patient_leaves_the_vanilla_bed() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    carry(&mut camp, &mut m, id, SetDown::Bed(BED));
    let i = camp.index(id).unwrap();
    assert_eq!(camp.operation_setting(0, i, Medicine::None, &m).bed, TableBed::Bed);
    carry(&mut camp, &mut m, id, SetDown::Elsewhere);
    camp.colonists[i].asleep = true;
    assert_eq!(camp.operation_setting(0, i, Medicine::None, &m).bed, TableBed::None);
}

#[test]
fn a_hospital_bed_is_held_by_its_patient_not_by_an_old_claim() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.colonists[0].sickbed = Some(SICKBED);
    carry(&mut camp, &mut m, id, SetDown::Bed(SICKBED));
    assert!(m.laid.is_empty());
    camp.colonists[0].sickbed = None;
    camp.colonists[0].bed = Some(SICKBED);
    carry(&mut camp, &mut m, id, SetDown::Bed(SICKBED));
    assert_eq!(m.laid, vec![(id, SICKBED)]);
}

/// Where colonist 0, carrying the survivor from far off, walks to.
fn survivor_bound_for(camp: &mut Camp, m: &mut Mock) -> Option<Pos> {
    let Role::Survivor { rescue, .. } = &mut camp.trade.guests[0].role else {
        panic!("no survivor")
    };
    *rescue = Rescue::Carried;
    let carrier = camp.colonists[0].id;
    m.target.remove(&carrier);
    camp.rescue_round(m, 0, 5, SURVIVOR, 5, Some([40.5, 64.0, 40.5]));
    m.target.get(&carrier).copied()
}

fn dog_bed_for(camp: &Camp) -> Option<Pos> {
    let lain: Vec<Pos> = camp.lain_beds().collect();
    pick_colonist_bed(
        [1.5, 64.0, 1.5],
        None,
        &camp.hospital_beds(),
        &camp.rt.beds,
        &lain,
    )
}

#[test]
fn survivor_and_dog_rescues_skip_a_lain_in_vanilla_bed_until_it_is_left() {
    for moved in [true, false] {
        let mut m = Mock::default();
        let (mut camp, id) = ward(&mut m);
        camp.rt.beds = vec![BED];
        camp.rt.doctor_beds.clear();
        survivor(&mut camp, &mut m);
        carry(&mut camp, &mut m, id, SetDown::Bed(BED));
        assert_eq!(patient(&camp, id).bed, None);
        assert_eq!(survivor_bound_for(&mut camp, &mut m), None);
        assert_eq!(dog_bed_for(&camp), None);
        if moved {
            carry(&mut camp, &mut m, id, SetDown::Elsewhere);
        } else {
            let i = camp.index(id).unwrap();
            camp.colonists[i].asleep = false;
        }
        assert_eq!(survivor_bound_for(&mut camp, &mut m), Some(BED));
        assert_eq!(dog_bed_for(&camp), Some(BED));
    }
}

#[test]
fn survivor_and_dog_rescues_leave_an_occupied_hospital_bed_alone() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    survivor(&mut camp, &mut m);
    carry(&mut camp, &mut m, id, SetDown::Bed(SICKBED));
    assert_eq!(patient(&camp, id).sickbed, Some(SICKBED));
    assert_eq!(survivor_bound_for(&mut camp, &mut m), Some(BED));
    assert_eq!(dog_bed_for(&camp), Some(BED));
    carry(&mut camp, &mut m, id, SetDown::Elsewhere);
    assert_eq!(survivor_bound_for(&mut camp, &mut m), Some(SICKBED));
    assert_eq!(dog_bed_for(&camp), Some(SICKBED));
}

#[test]
fn a_taken_bed_or_the_floor_assigns_nothing_and_the_colonist_lies_there() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.colonists[0].bed = Some(BED);
    for to in [SetDown::Bed(BED), SetDown::Bed([0, 63, 0]), SetDown::Elsewhere] {
        m.poses.clear();
        m.bodies_down.clear();
        carry(&mut camp, &mut m, id, to);
        assert!(m.laid.is_empty(), "{to:?}");
        assert_eq!(patient(&camp, id).bed, None);
        assert_eq!(m.poses.get(&id), Some(&3), "lying again");
        assert_eq!(m.bodies_down.get(&id), Some(&(true, false)));
        assert_eq!(m.speeds.get(&id), Some(&0.0));
    }
}

#[test]
fn a_prison_cot_arrests_the_camps_own_downed_colonist() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    let cot = add_prison(&mut camp)[0];
    carry(&mut camp, &mut m, id, SetDown::Bed(cot));
    let p = patient(&camp, id).prisoner.as_ref().expect("arrested");
    assert_eq!((p.cot, p.kind, p.was_colonist), (cot, Kind::Innocent, true));
    assert_eq!(m.laid, vec![(id, cot)]);
}

#[test]
fn a_prisoner_takes_the_free_cot_it_is_put_on_but_not_a_held_one() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    let cots = add_prison(&mut camp);
    assert!(cots.len() >= 2, "{cots:?}");
    let i = camp.index(id).unwrap();
    assert!(camp.imprison(i, cots[0], 0));
    carry(&mut camp, &mut m, id, SetDown::Bed(cots[1]));
    assert_eq!(patient(&camp, id).prisoner.as_ref().map(|p| p.cot), Some(cots[1]));
    camp.add_prisoner(901, "Pillager", Kind::Pillager, cots[0], 0);
    m.laid.clear();
    carry(&mut camp, &mut m, id, SetDown::Bed(cots[0]));
    assert_eq!(patient(&camp, id).prisoner.as_ref().map(|p| p.cot), Some(cots[1]));
    assert!(m.laid.is_empty());
    assert!(prison::free_cot(&cots, &cots).is_none());
}

#[test]
fn picking_up_cancels_the_colonists_own_helpers() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    let helper = camp.colonists[0].id;
    camp.colonists[0].task = Some(Task::new(TaskKind::Job(JobKey::Rescue { patient: id.0 }), vec![Stage::new(BED, Action::Hold)], vec![], 0));
    camp.rt.claims.insert(JobKey::Rescue { patient: id.0 }, helper);
    camp.rt.carrying.push((id, helper));
    camp.player_picked_up(id);
    assert!(camp.colonists[0].task.is_none());
    assert!(camp.rt.claims.is_empty());
    assert!(camp.rt.carrying.is_empty());
}

#[test]
fn a_release_waits_until_the_entity_is_there() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.player_picked_up(id);
    let at = m.pos.remove(&id).unwrap();
    camp.player_set_down(id, SetDown::Bed(SICKBED), [1, 64, 1], 5);
    camp.apply_set_downs(&mut m, 5);
    assert!(m.laid.is_empty());
    m.pos.insert(id, at);
    camp.apply_set_downs(&mut m, 6);
    assert_eq!(m.laid, vec![(id, SICKBED)]);
}

#[test]
fn a_death_in_the_players_arms_is_sent_again_when_set_down() {
    let mut m = Mock::default();
    m.kill_needs_entity = true;
    let (mut camp, id) = ward(&mut m);
    camp.player_picked_up(id);
    let at = m.pos.remove(&id).unwrap();
    let i = camp.index(id).unwrap();
    camp.colonists[i].body.blood = 0.0;
    camp.sync_body(i, &mut m, 1);
    assert!(m.killed.is_empty(), "no entity to kill yet");
    m.pos.insert(id, at);
    camp.player_set_down(id, SetDown::Bed(SICKBED), [1, 64, 1], 5);
    camp.apply_set_downs(&mut m, 5);
    assert_eq!(m.killed.len(), 1);
    assert!(m.laid.is_empty(), "the dead get no bed");
}

#[test]
fn thrown_away_leaves_no_ghost_and_no_body() {
    let mut m = Mock::default();
    let (mut camp, id) = ward(&mut m);
    camp.player_picked_up(id);
    camp.player_set_down(id, SetDown::Discarded, [1, 64, 1], 5);
    assert!(camp.index(id).is_none());
    assert!(!camp.colonist_downed(id));
    assert!(camp.corpses.is_empty());
    assert!(camp.rt.set_down.is_empty());
    assert_eq!(camp.memorials.last().map(|x| x.cause.as_str()), Some("taken away"));
}

const SURVIVOR: u128 = 4_242;

fn survivor(camp: &mut Camp, m: &mut Mock) {
    let role = Role::Survivor { skill: Work::Farm, level: 1, rescue: Rescue::Down, capture: false };
    camp.trade.guests.push(Guest { uuid: SURVIVOR, name: "Ivo".into(), role, leaves: 50_000, ..Guest::default() });
    m.guests.insert(SURVIVOR, [1.5, 64.0, 1.5]);
}

fn rescue_of(camp: &Camp) -> Rescue {
    let Some(Role::Survivor { rescue, .. }) = camp.trade.guests.first().map(|g| g.role.clone()) else { panic!("no survivor") };
    rescue
}

fn off(key: &str) -> CarryRules {
    let mut r = Rules::default();
    r.set(key, "off").unwrap();
    r.carry
}

#[test]
fn each_switch_stops_only_its_own_kind() {
    let mut m = Mock::default();
    let (mut camp, knocked_out) = ward(&mut m);
    let on = CarryRules::default();
    assert_eq!(camp.may_player_carry(&on, OWNER, knocked_out, false), MayCarry::Yes);
    assert_eq!(camp.may_player_carry(&off("carry.downed"), OWNER, knocked_out, false), MayCarry::SwitchedOff("carry.downed"));
    assert_eq!(camp.may_player_carry(&off("carry.disabled"), OWNER, knocked_out, false), MayCarry::Yes);

    let patient = camp.colonists[0].id;
    camp.settle_in_bed(0, BED, 0);
    camp.colonists[0].asleep = true;
    assert_eq!(camp.may_player_carry(&on, OWNER, patient, false), MayCarry::Yes, "bedridden");
    assert_eq!(camp.may_player_carry(&off("carry.disabled"), OWNER, patient, false), MayCarry::SwitchedOff("carry.disabled"));
    assert_eq!(camp.may_player_carry(&off("carry.downed"), OWNER, patient, false), MayCarry::Yes);

    let cot = add_prison(&mut camp)[0];
    assert!(camp.imprison(0, cot, 0));
    assert_eq!(camp.may_player_carry(&on, OWNER, patient, false), MayCarry::Yes, "in custody");
    assert_eq!(camp.may_player_carry(&off("carry.prisoners"), OWNER, patient, false), MayCarry::SwitchedOff("carry.prisoners"));

    survivor(&mut camp, &mut m);
    let camps = vec![camp];
    assert_eq!(may_carry(&camps, &on, OWNER, SURVIVOR, false), MayCarry::Yes);
    assert_eq!(may_carry(&camps, &on, STRANGER, SURVIVOR, false), MayCarry::NotYours);
    assert_eq!(may_carry(&camps, &off("carry.visitors"), OWNER, SURVIVOR, false), MayCarry::SwitchedOff("carry.visitors"));
}

#[test]
fn a_switch_whose_system_is_missing_says_so_and_still_saves() {
    let mut r = Rules::default();
    assert!(!r.carry.any_mob, "any mob is off by default");
    let said = r.set("carry.any_mob", "on").unwrap().to_english();
    assert!(said.starts_with("carry.any_mob = true") && said.contains("Any mob may be carried"), "{said}");
    assert!(r.carry.any_mob);
    assert_eq!(Rules::decode(&r.encode()).carry, r.carry);
    let said = r.set("carry.any_mob", "off").unwrap().to_english();
    assert!(said.starts_with("carry.any_mob = false") && said.contains("Only downed creatures, corpses and tamed animals can be carried"), "{said}");
    assert!(!r.carry.any_mob);
    for key in ["carry.raiders", "carry.kidnapped", "carry.animals_downed", "carry.animal_corpses", "carry.animals_tamed"] {
        let said = r.set(key, "off").unwrap().to_english();
        assert!(said.starts_with(&format!("{key} = false")) && said.contains("No effect yet"), "{said}");
    }
    assert_eq!(r.set("carry.downed", "off").unwrap().to_english(), "carry.downed = false");
    assert_eq!(Rules::decode(&r.encode()).carry, r.carry);
    assert_eq!(Rules::decode("{}").carry, CarryRules::default(), "an older save gets current defaults");
}

#[test]
fn each_animal_switch_allows_only_its_own_state() {
    let on = CarryRules::default();
    let cases = [
        (Animal { downed: true, ..Animal::default() }, "carry.animals_downed"),
        (Animal { corpse: true, ..Animal::default() }, "carry.animal_corpses"),
        (Animal { tamed: true, ..Animal::default() }, "carry.animals_tamed"),
    ];
    for (a, key) in cases {
        assert!(animal_allowed(&on, a));
        assert!(!animal_allowed(&off(key), a), "{key}");
    }
    assert!(!animal_allowed(&on, Animal::default()), "a plain animal is left to Carry On");
    assert_eq!(animal(&[], 1), Animal::default(), "stubs until the animal and taming systems land");
}

#[test]
fn a_bedridden_patient_moves_to_another_bed_without_a_rescue_thought() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    let id = camp.colonists[0].id;
    camp.settle_in_bed(0, BED, 0);
    carry(&mut camp, &mut m, id, SetDown::Bed(SICKBED));
    assert_eq!(camp.colonists[0].sickbed, Some(SICKBED));
    assert!(camp.colonists[0].thoughts.total(5, &camp.colonists[0].traits) == 0);
}

#[test]
fn a_survivor_in_a_players_arms_is_not_given_up_as_missing() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    survivor(&mut camp, &mut m);
    assert!(camp.guest_picked_up(SURVIVOR));
    m.guests.remove(&SURVIVOR);
    for t in 0..100 {
        camp.guests_step(&mut m, 60_000 + t);
    }
    assert_eq!(rescue_of(&camp), Rescue::Held);
}

#[test]
fn a_survivor_set_on_a_free_bed_rests_there_and_a_cot_jails_them() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    survivor(&mut camp, &mut m);
    camp.guest_picked_up(SURVIVOR);
    camp.guest_set_down(SURVIVOR, SetDown::Bed(SICKBED));
    camp.apply_set_downs(&mut m, 5);
    assert_eq!(rescue_of(&camp), Rescue::Resting { since: 5, bed: SICKBED });

    let cot = add_prison(&mut camp)[0];
    camp.guest_picked_up(SURVIVOR);
    camp.guest_set_down(SURVIVOR, SetDown::Bed(cot));
    camp.apply_set_downs(&mut m, 6);
    assert!(camp.trade.guests.is_empty(), "the prison takes over");
}

#[test]
fn a_thrown_away_survivor_is_lost() {
    let mut m = Mock::default();
    let (mut camp, _) = ward(&mut m);
    survivor(&mut camp, &mut m);
    camp.guest_picked_up(SURVIVOR);
    assert!(camp.guest_set_down(SURVIVOR, SetDown::Discarded));
    assert!(camp.trade.guests.is_empty());
}

const AT: Pos = [8, 64, 8];

/// A colony with one colonist's body lying at `AT`.
fn body(m: &mut Mock) -> Camp {
    let mut camp = camp_with(2, m);
    let dead = camp.colonists[1].id;
    camp.died(dead, "minecraft:zombie", AT, 0);
    camp.corpse_pass(m);
    assert_eq!(camp.corpses[0].pos, AT);
    camp
}

/// Carry On takes the block after asking; the camp hears of it on the next tick.
fn lift(camp: &mut Camp, m: &mut Mock) {
    let pos = camp.corpses[0].pos;
    m.blocks.insert(pos, BlockView::Air);
    assert!(corpse_picked_up(std::slice::from_mut(camp), OWNER, pos));
}

/// Carry On sets the block down at `at`, then the camp hears of it.
fn put(camp: &mut Camp, m: &mut Mock, to: SetDown, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: corpses::BLOCK.into(), mature: false });
    assert!(camp.corpse_released(OWNER, to, at));
    camp.corpse_pass(m);
}

fn bodies(m: &Mock) -> Vec<Pos> {
    m.blocks.iter().filter(|(_, b)| b.id() == Some(corpses::BLOCK)).map(|(p, _)| *p).collect()
}

fn graveyard(camp: &mut Camp) -> (Pos, Vec<Pos>) {
    let json = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/graveyard1.json");
    let bp = Blueprint::from_import("graveyard_hut_1", "medievaloak", json).unwrap();
    camp.research.grant_huts("graveyard");
    let order = camp.add_order(bp, [40, 72, 40], 0, None).unwrap();
    assert!(camp.finish_order(order, 0));
    let wp = camp.workplaces.iter().find(|p| p.building_id() == "graveyard").unwrap();
    (wp.station, camp.grave_spots[&wp.id].iter().map(|(p, _)| *p).collect())
}

#[test]
fn a_body_needs_access_the_switch_and_a_record() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    let mut camps = vec![camp];
    let on = CarryRules::default();
    assert_eq!(may_carry_corpse(&camps, &on, OWNER, AT, false), MayCarry::Yes);
    assert_eq!(may_carry_corpse(&camps, &on, FRIEND, AT, false), MayCarry::Yes);
    assert_eq!(may_carry_corpse(&camps, &on, STRANGER, AT, false), MayCarry::NotYours);
    assert_eq!(may_carry_corpse(&camps, &on, STRANGER, AT, true), MayCarry::Yes);
    assert_eq!(may_carry_corpse(&camps, &off("carry.corpses"), OWNER, AT, false), MayCarry::SwitchedOff("carry.corpses"));
    assert_eq!(may_carry_corpse(&camps, &on, OWNER, [1, 64, 1], false), MayCarry::Untracked);
    let hauler = camps[0].colonists[0].id;
    let id = camps[0].corpses[0].id;
    camps[0].rt.carried_corpse.insert(id, hauler);
    assert_eq!(may_carry_corpse(&camps, &on, OWNER, AT, false), MayCarry::Untracked, "a colonist has it");
}

#[test]
fn a_carried_body_is_never_laid_twice() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    lift(&mut camp, &mut m);
    camp.corpses[0].rot = 3.5;
    for _ in 0..3 {
        camp.corpse_pass(&mut m);
        camp.step_corpses(&mut m);
    }
    assert!(bodies(&m).is_empty());
    assert_eq!((camp.corpses.len(), camp.corpses[0].held_by), (1, Some(OWNER)), "even rotted away it waits for its release");
    assert_eq!(may_carry_corpse(std::slice::from_ref(&camp), &CarryRules::default(), OWNER, AT, false), MayCarry::Untracked);
    let saved: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    assert_eq!(saved.corpses[0].held_by, Some(OWNER), "quitting while carrying keeps it so");
}

#[test]
fn a_pickup_that_left_the_block_is_undone() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    assert!(corpse_picked_up(std::slice::from_mut(&mut camp), OWNER, AT));
    camp.corpse_pass(&mut m);
    assert_eq!((camp.corpses[0].held_by, camp.corpses[0].placed), (None, true));
    assert_eq!(bodies(&m), vec![AT]);
}

#[test]
fn a_body_set_down_elsewhere_moves_there() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    for to in [SetDown::Elsewhere, SetDown::Bed([2, 63, 2])] {
        lift(&mut camp, &mut m);
        put(&mut camp, &mut m, to, [2, 64, 2]);
        assert_eq!((camp.corpses[0].pos, camp.corpses[0].placed, camp.corpses[0].held_by), ([2, 64, 2], true, None));
        assert_eq!(bodies(&m), vec![[2, 64, 2]]);
        assert!(camp.burials.is_empty());
    }
}

#[test]
fn a_body_set_on_a_free_grave_is_buried_there() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    let grave = [3, 64, 3];
    m.blocks.insert(grave, BlockView::Block { id: corpses::GRAVE.into(), mature: false });
    lift(&mut camp, &mut m);
    put(&mut camp, &mut m, SetDown::Bed(grave), [3, 65, 3]);
    assert!(camp.corpses.is_empty() && bodies(&m).is_empty());
    assert_eq!(camp.burial_at(grave).map(|b| b.name.clone()), Some(camp.memorials[0].name.clone()));
    assert_eq!(camp.memorials[0].buried, Some(grave));
}

#[test]
fn a_body_delivered_to_the_graveyard_gets_a_named_grave() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    let (hut, spots) = graveyard(&mut camp);
    lift(&mut camp, &mut m);
    put(&mut camp, &mut m, SetDown::Bed(hut), [hut[0], hut[1] + 1, hut[2]]);
    assert!(camp.corpses.is_empty() && bodies(&m).is_empty());
    let (at, _) = m.gravestones[0];
    assert!(spots.contains(&at));
    assert_eq!(camp.memorials[0].buried, Some(at));
}

#[test]
fn a_full_graveyard_leaves_the_body_lying() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    let (hut, spots) = graveyard(&mut camp);
    for p in &spots {
        m.blocks.insert(*p, BlockView::Block { id: corpses::NAMED_GRAVE.into(), mature: false });
    }
    let above = [hut[0], hut[1] + 1, hut[2]];
    lift(&mut camp, &mut m);
    put(&mut camp, &mut m, SetDown::Bed(hut), above);
    assert_eq!((camp.corpses[0].pos, camp.corpses[0].placed), (above, true));
    assert!(camp.burials.is_empty() && m.gravestones.is_empty());
}

#[test]
fn a_thrown_away_body_leaves_its_memorial_and_no_ghost() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    lift(&mut camp, &mut m);
    assert!(camp.corpse_released(OWNER, SetDown::Discarded, [0; 3]));
    for _ in 0..3 {
        camp.corpse_pass(&mut m);
    }
    assert!(camp.corpses.is_empty() && bodies(&m).is_empty() && camp.rt.removals.is_empty());
    assert_eq!((camp.memorials.len(), camp.memorials[0].buried), (1, None));
    assert!(!camp.corpse_released(OWNER, SetDown::Discarded, [0; 3]), "nothing left to release");
}

#[test]
fn a_body_taken_out_of_the_world_comes_back_where_it_lay() {
    let mut m = Mock::default();
    let mut camp = body(&mut m);
    lift(&mut camp, &mut m);
    assert!(camp.corpse_released(OWNER, SetDown::OtherDimension, [500, 64, 500]));
    camp.corpse_pass(&mut m);
    assert_eq!(bodies(&m), vec![AT]);
}
