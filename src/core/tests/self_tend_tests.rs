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

fn party_with_a_wounded_best_doctor(best: i64) -> (Camp, Mock, crate::core::caravan::CaravanId) {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].set_skill(Work::Doctor, best);
    camp.colonists[1].set_skill(Work::Doctor, 1);
    camp.rt.rules.caravan_ambush_chance_percent = 0;
    let draft = crate::core::caravan::CaravanDraft {
        destination: [20_000, 64, 0],
        members: camp.colonists.iter().map(|c| c.id).collect(),
        ..Default::default()
    };
    let id = camp.form_caravan(None, draft, 0).unwrap();
    camp.depart_caravan(id, None, 0).unwrap();
    let arm = camp.colonists[0].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[0].body.hurt(arm, 3.0, Damage::Cut);
    camp.caravan_mut(id).unwrap().cargo.insert(HERBAL_MEDICINE.to_owned(), 2);
    (camp, m, id)
}

#[test]
fn a_caravans_wounded_best_doctor_only_bandages_below_the_gate() {
    let (mut camp, m, id) = party_with_a_wounded_best_doctor(7);
    // Nobody else is on their feet to tend it.
    camp.caravan_mut(id).unwrap().members.truncate(1);
    crate::core::caravan_travel::tick(&mut camp, &m, crate::core::caravan_travel::HOUR);
    assert_eq!(camp.colonists[0].body.bleed_rate(), 0.0);
    assert_eq!(camp.colonists[0].body.needing_tend().len(), 1);
    assert_eq!(camp.caravan(id).unwrap().cargo.get(HERBAL_MEDICINE), Some(&2));
}

#[test]
fn a_caravans_wounded_best_doctor_tends_itself_at_the_gate() {
    let (mut camp, m, id) = party_with_a_wounded_best_doctor(8);
    crate::core::caravan_travel::tick(&mut camp, &m, crate::core::caravan_travel::HOUR);
    assert!(camp.colonists[0].body.needing_tend().is_empty());
    assert_eq!(camp.caravan(id).unwrap().cargo.get(HERBAL_MEDICINE), Some(&1));
}

#[test]
fn a_caravans_lesser_doctor_tends_a_best_doctor_below_the_gate() {
    let (mut camp, m, id) = party_with_a_wounded_best_doctor(7);
    crate::core::caravan_travel::tick(&mut camp, &m, crate::core::caravan_travel::HOUR);
    assert!(camp.colonists[0].body.needing_tend().is_empty());
    assert_eq!(camp.caravan(id).unwrap().cargo.get(HERBAL_MEDICINE), Some(&1));
}
