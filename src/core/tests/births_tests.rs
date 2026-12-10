//! KIDNAP K4 unit tests: births and children (`specs/KIDNAP.md` section 10).

use super::*;
use crate::core::births;
use crate::core::captivity;
use crate::core::kinship::{self, Relation, Tie, TieKind};
use crate::core::raids;
use crate::core::thoughts::DAY;

fn setup_camp_with_couple() -> (Camp, Mock, ColonistId, ColonistId) {
    let mut camp = Camp::new(1, "Oakvale", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    camp.rt.rules.children_enabled = true;
    camp.rt.rules.birth_days = 3;
    camp.rt.rules.birth_percent = 100;
    camp.rt.rules.child_days = 3;

    // Ada (female) and Bram (male), lovers with their own beds + a free home bed nearby.
    let ada = camp.enlist(0x1001, "Ada", 100);
    let bram = camp.enlist(0x1002, "Bram", 100);
    camp.colonists[0].bed = Some([2, 64, 0]);
    camp.colonists[1].bed = Some([4, 64, 0]);
    camp.rt.beds = vec![[2, 64, 0], [4, 64, 0], [6, 64, 0]];
    camp.rt.home_beds = camp.rt.beds.clone();
    camp.kin.push(Tie { a: ada, b: bram, kind: TieKind::Lover });

    let mut mock = Mock::default();
    mock.online.push(1);
    mock.raid.on = true;
    mock.blocks.insert([0, 64, 0], BlockView::Air);
    mock.blocks.insert([2, 64, 0], BlockView::Air);
    mock.blocks.insert([4, 64, 0], BlockView::Air);
    mock.blocks.insert([6, 64, 0], BlockView::Air);
    mock.pos.insert(ada, [2.5, 64.0, 0.5]);
    mock.pos.insert(bram, [4.5, 64.0, 0.5]);
    (camp, mock, ada, bram)
}

#[test]
fn birth_needs_couple_bed_cap() {
    // 1. Disabled rule blocks births.
    let (mut camp, mut mock, ada, bram) = setup_camp_with_couple();
    camp.rt.rules.children_enabled = false;
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 2, "disabled children_enabled must not birth");
    assert!(births::force_birth(&mut camp, &mut mock, 3 * DAY).is_err());

    // 2. Same-sex lover couple cannot have a child.
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    camp.colonists[1].name = "Cora".to_owned(); // Ada and Cora are both female.
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 2, "same-sex couple must not birth");
    assert!(births::force_birth(&mut camp, &mut mock, 3 * DAY).is_err());

    // 3. Free bed must be within 50 blocks of their home (not hospital, not >50 blocks away).
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    camp.rt.beds = vec![[2, 64, 0], [4, 64, 0], [80, 64, 0]]; // >50 blocks away
    camp.rt.home_beds = camp.rt.beds.clone();
    mock.blocks.insert([80, 64, 0], BlockView::Air);
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 2, "free bed beyond 50 blocks must not qualify");

    // 4. Hospital bed does not count as a home bed.
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    camp.rt.doctor_beds = vec![[6, 64, 0]];
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 2, "hospital bed must not count as a free home bed");

    // 5. Population cap blocks births.
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    let cap = camp.cap();
    for k in camp.colonists.len()..cap {
        camp.enlist(0x2000 + k as u128, "Extra", 100);
    }
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), cap, "camp at cap must not birth");
    assert!(births::force_birth(&mut camp, &mut mock, 3 * DAY).is_err());

    // 6. Non-lovers (even man & woman with a free bed) cannot birth.
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    camp.kin.clear();
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 2, "unpaired adults must not birth");

    // 7. Before birth_days elapses, scheduled birth does not fire; at birth_days it does.
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    births::pass(&mut camp, &mut mock, 2 * DAY);
    assert_eq!(camp.colonists.len(), 2, "too early before birth_days");
    births::pass(&mut camp, &mut mock, 3 * DAY);
    assert_eq!(camp.colonists.len(), 3, "qualifying couple with free bed and cap room must birth");
    let child = &camp.colonists[2];
    assert!(child.is_child(3 * DAY));
    assert_eq!(child.bed, Some([6, 64, 0]));
    assert_eq!(mock.child_scales.get(&child.id), Some(&true));
    assert_eq!(kinship::relation(&camp.kin, ada, child.id), Some(Relation::Child));
    assert_eq!(kinship::relation(&camp.kin, bram, child.id), Some(Relation::Child));
}

#[test]
fn siblings_and_parents_recorded() {
    let (mut camp, mut mock, ada, bram) = setup_camp_with_couple();
    // Give parents known skills so we can also verify +/-2 skill averaging.
    for w in Work::ALL {
        camp.colonists[0].set_skill(w, 6);
        camp.colonists[1].set_skill(w, 8);
    }
    // Two free home beds for two children.
    camp.rt.beds.push([8, 64, 0]);
    camp.rt.home_beds.push([8, 64, 0]);
    mock.blocks.insert([8, 64, 0], BlockView::Air);

    assert!(births::force_birth(&mut camp, &mut mock, 1000).is_ok());
    let first = camp.colonists[2].id;
    assert!(births::force_birth(&mut camp, &mut mock, 2000).is_ok());
    let second = camp.colonists[3].id;

    // Both children have ParentOf from Ada and Bram.
    for child in [first, second] {
        assert_eq!(kinship::relation(&camp.kin, ada, child), Some(Relation::Child));
        assert_eq!(kinship::relation(&camp.kin, bram, child), Some(Relation::Child));
        assert_eq!(kinship::relation(&camp.kin, child, ada), Some(Relation::Parent));
        assert_eq!(kinship::relation(&camp.kin, child, bram), Some(Relation::Parent));
    }
    // Children are recorded as Sibling to each other.
    assert_eq!(kinship::relation(&camp.kin, first, second), Some(Relation::Sibling));
    assert_eq!(kinship::relation(&camp.kin, second, first), Some(Relation::Sibling));

    // Skills average parents' (6 and 8 -> avg 7) within +/-2 (i.e. 5..=9).
    let c1 = camp.colonists.iter().find(|c| c.id == first).unwrap();
    for w in Work::ALL {
        let s = c1.skill(w);
        assert!((5..=9).contains(&s), "expected skill in 5..=9 for {w:?}, got {s}");
    }
}

#[test]
fn child_takes_no_job() {
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    assert!(births::force_birth(&mut camp, &mut mock, 1000).is_ok());
    let child_id = camp.colonists[2].id;
    mock.pos.insert(child_id, [6.5, 64.0, 0.5]);

    // Add a workplace and try to hire the child -> refused.
    let wp = 1;
    camp.workplaces.push(Workplace {
        id: wp,
        work: Work::Build,
        tier: 1,
        origin: [10, 64, 0],
        rot: 0,
        station: [10, 64, 0],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    assert!(camp.hire(child_id, Work::Build).is_err(), "child must not be hireable by work");
    assert!(camp.hire_at(child_id, wp).is_err(), "child must not be hireable into a workplace");

    // Child is excluded from raid level and never counts as a guard.
    let child = camp.colonists.iter().find(|c| c.id == child_id).unwrap();
    assert!(!child.guards());
    let lvl_with_child = raids::colony_level(&camp, 3);
    let mut camp_no_child = camp.clone();
    camp_no_child.colonists.retain(|c| c.id != child_id);
    let lvl_without_child = raids::colony_level(&camp_no_child, 3);
    assert_eq!(lvl_with_child, lvl_without_child, "child must not contribute to raid level");

    // Put a tree/job in reach and tick the camp: child takes no work task.
    camp.add_zone(ZoneKind::Forest, [8, 63, -2], [12, 66, 2]).unwrap();
    mock.blocks.insert([10, 64, 0], BlockView::Block { id: "minecraft:oak_log".into(), mature: false });
    mock.blocks.insert([10, 63, 0], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
    mock.time = 1200;
    camp.tick(&mut mock);
    let child = camp.colonists.iter().find(|c| c.id == child_id).unwrap();
    assert!(child.task.is_none(), "child must not be dispatched to work tasks, got {:?}", child.task);

    // Child never becomes a lover even via debug kin command.
    let ada_name = camp.colonists[0].name.clone();
    let child_name = child.name.clone();
    assert!(kinship::set_tie_by_name(&mut camp, &ada_name, &child_name, "lover").is_err());
}

#[test]
fn grows_up() {
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    camp.rt.rules.child_days = 3;
    let born_at = 1000;
    assert!(births::force_birth(&mut camp, &mut mock, born_at).is_ok());
    let child_id = camp.colonists[2].id;
    assert!(camp.colonists[2].is_child(born_at));
    assert_eq!(mock.child_scales.get(&child_id), Some(&true));

    // After 2 days, still a child.
    births::pass(&mut camp, &mut mock, born_at + 2 * DAY);
    assert!(camp.colonists[2].is_child(born_at + 2 * DAY));
    assert_eq!(mock.child_scales.get(&child_id), Some(&true));

    // Lowering child_days to 1 makes the child grow up on the next pass after 1 day.
    camp.rt.rules.child_days = 1;
    births::pass(&mut camp, &mut mock, born_at + 2 * DAY);
    assert!(camp.colonists[2].child_until.is_none(), "child must grow up once child_days has elapsed");
    assert!(!camp.colonists[2].is_child(born_at + 2 * DAY));
    assert_eq!(mock.child_scales.get(&child_id), Some(&false), "adult scale must be restored");

    // Now that they are grown up, they can be hired.
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Build,
        tier: 1,
        origin: [10, 64, 0],
        rot: 0,
        station: [10, 64, 0],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    assert!(camp.hire(child_id, Work::Build).is_ok());

    // Save/reload preserves `last_birth_day` and `child_until`.
    let json = serde_json::to_string(&camp).unwrap();
    let reloaded: Camp = serde_json::from_str(&json).unwrap();
    assert_eq!(reloaded.last_birth_day, camp.last_birth_day);
}

#[test]
fn child_never_kidnapped() {
    let (mut camp, mut mock, _, _) = setup_camp_with_couple();
    assert!(births::force_birth(&mut camp, &mut mock, 1000).is_ok());
    let child_id = camp.colonists[2].id;
    mock.pos.insert(child_id, [6.5, 64.0, 0.5]);

    // Direct captive take refuses a child.
    let res = captivity::take_colonist(&mut camp, &mut mock, child_id, 3, 1000);
    assert!(res.is_err(), "captivity::take_colonist must refuse children");
    assert!(camp.kidnapped.is_empty());

    // Even when downed during an active raid with no defenders nearby, raiders do not pick up a child.
    camp.workplaces.push(Workplace {
        id: 1,
        work: Work::Build,
        tier: 1,
        origin: [0, 64, 0],
        rot: 0,
        station: [0, 64, 0],
        upgrading: None,
        style: None,
        building: String::new(),
    });
    camp.raids.beds = 3;
    mock.raid.on = true;
    mock.time = 1000;
    mock.pos.insert(camp.colonists[0].id, [-40.0, 64.0, 0.5]);
    mock.pos.insert(camp.colonists[1].id, [-45.0, 64.0, 0.5]);
    assert_eq!(
        raids::start(&mut camp, &mut mock, true, Some(raids::Culture::Barbarian), Some(1)),
        raids::Start::Started
    );
    if let Some(raid) = camp.raids.active.as_mut() {
        raid.phase = raids::Phase::Raiding;
    }
    for r in mock.raid.raiders.values_mut() {
        r.1 = [7.0, 64.0, 0.5];
    }
    camp.rt.downed.push(child_id);
    mock.time = 1100;
    crate::core::raid_fate::tick(&mut camp, &mut mock);
    crate::core::kidnap::tick(&mut camp, &mut mock);
    assert!(camp.rt.kidnap.carrying.is_empty(), "raiders must never pick up a downed child");
    assert!(camp.kidnapped.is_empty());
}
