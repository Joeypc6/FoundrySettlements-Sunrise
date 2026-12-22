use super::super::body::{Damage, HERBAL_MEDICINE, Kind, Side};
use super::super::jobs::Action;
use super::*;

fn hurt(m: &mut Mock, n: usize, level: i64) -> (Camp, ColonistId) {
    let mut camp = camp_with(n, m);
    for c in &mut camp.colonists {
        c.priorities = Priorities([0; WORKS]);
    }
    let id = camp.colonists[0].id;
    camp.colonists[0].set_skill(Work::Doctor, level);
    let arm = camp.colonists[0].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[0].body.hurt(arm, 3.0, Damage::Cut);
    m.health.insert(id, (20.0, 20.0));
    add(m.cargo.entry(id).or_default(), HERBAL_MEDICINE, 2);
    (camp, id)
}

fn item_of(camp: &Camp) -> Option<String> {
    camp.colonists[0]
        .task
        .as_ref()?
        .stages
        .iter()
        .find_map(|s| match &s.action {
            Action::Treat { item, .. } => Some(item.clone()),
            _ => None,
        })
}

#[test]
fn a_skilled_colonist_tends_itself_with_pack_medicine() {
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 1, 8);
    assert!(
        run(&mut camp, &mut m, 2000, |c, _| c.colonists[0]
            .body
            .needing_tend()
            .is_empty()),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(total(&m, HERBAL_MEDICINE), 1);
}

#[test]
fn below_the_gate_it_only_bandages() {
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 1, 7);
    assert!(
        run(&mut camp, &mut m, 2000, |c, _| c.colonists[0]
            .body
            .bleed_rate()
            == 0.0),
        "{}",
        camp.colonists[0].status
    );
    assert_eq!(
        camp.colonists[0].body.needing_tend().len(),
        1,
        "still waits for a doctor"
    );
    assert_eq!(total(&m, HERBAL_MEDICINE), 2);
}

#[test]
fn the_gate_is_the_configured_level() {
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 1, 3);
    camp.send_self_tenders(&mut m, 0);
    assert_eq!(item_of(&camp).as_deref(), Some(""));
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 1, 3);
    camp.rt.rules.self_tend_min_skill = 3;
    camp.send_self_tenders(&mut m, 0);
    assert_eq!(item_of(&camp).as_deref(), Some(HERBAL_MEDICINE));
}

#[test]
fn a_free_doctor_is_waited_for() {
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 2, 8);
    camp.colonists[1].priorities.set(Work::Doctor, 1);
    camp.send_self_tenders(&mut m, 0);
    assert!(!camp.tends_self(0));
}

#[test]
fn downed_by_consciousness_does_not_self_tend() {
    let mut m = Mock::default();
    let (mut camp, _) = hurt(&mut m, 1, 8);
    camp.colonists[0].body.blood = 0.05;
    assert!(camp.colonists[0].body.capacities().is_downed());
    camp.send_self_tenders(&mut m, 0);
    assert!(!camp.tends_self(0));
}
