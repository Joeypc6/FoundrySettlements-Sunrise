//! #416: wounded guests are tended under the guest medicine rule.

use super::super::body::{HERBAL_MEDICINE, INDUSTRIAL_MEDICINE};
use super::super::events::{Guest, Rescue, Role};
use super::super::medical_policy::MedicinePolicy;
use super::*;

const GUEST: u128 = 9_000;
const BED: Pos = [3, 64, 3];
const SINCE: u64 = 5_000;

fn resting_guest(m: &mut Mock, policy: MedicinePolicy) -> Camp {
    let mut camp = camp_with(1, m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    camp.rt.stockpiles = vec![STOCK];
    camp.set_default_medicine_policy("guest", policy);
    stock(m, INDUSTRIAL_MEDICINE, 2);
    stock(m, HERBAL_MEDICINE, 2);
    let role = Role::Survivor {
        skill: Work::Farm,
        level: 3,
        rescue: Rescue::Resting {
            since: SINCE,
            bed: BED,
        },
        capture: false,
    };
    camp.trade.guests.push(Guest {
        uuid: GUEST,
        name: "Ivo".into(),
        role,
        leaves: 100_000,
        ..Guest::default()
    });
    m.guests.insert(GUEST, [3.5, 64.0, 3.5]);
    camp
}

fn rested_since(camp: &Camp) -> u64 {
    let Role::Survivor {
        rescue: Rescue::Resting { since, .. },
        ..
    } = camp.trade.guests[0].role
    else {
        panic!("not resting")
    };
    since
}

/// Sends the doctor and runs its tending stages.
fn tend(camp: &mut Camp, m: &mut Mock) {
    for now in 0..1500 {
        camp.send_guest_tenders(m, now);
        let pos = m.colonist_pos(camp.colonists[0].id).unwrap();
        camp.run_stage(0, m, pos, now);
        if camp.trade.guests[0].tended {
            break;
        }
        m.advance();
    }
}

#[test]
fn a_wounded_guest_is_tended_with_the_allowed_medicine() {
    let mut m = Mock::default();
    let mut camp = resting_guest(&mut m, MedicinePolicy::Smart);
    camp.colonists[0].fading.rested.insert(Work::Doctor, 3);
    tend(&mut camp, &mut m);
    assert!(camp.trade.guests[0].tended, "{}", camp.colonists[0].status);
    assert!(camp.colonists[0].fading.is_clear(), "tending a guest is practice");
    assert!(rested_since(&camp) < SINCE, "heals sooner");
    assert_eq!(total(&m, INDUSTRIAL_MEDICINE), 1);
    assert_eq!(total(&m, HERBAL_MEDICINE), 2);
}

#[test]
fn a_guest_gets_the_doctors_pack_before_stock() {
    let mut m = Mock::default();
    let mut camp = resting_guest(&mut m, MedicinePolicy::Smart);
    let doctor = camp.colonists[0].id;
    add(m.cargo.entry(doctor).or_default(), HERBAL_MEDICINE, 1);
    tend(&mut camp, &mut m);
    assert!(camp.trade.guests[0].tended, "{}", camp.colonists[0].status);
    assert_eq!(
        (total(&m, INDUSTRIAL_MEDICINE), total(&m, HERBAL_MEDICINE)),
        (2, 2)
    );
}

#[test]
fn the_guest_rule_caps_the_medicine() {
    let mut m = Mock::default();
    let mut camp = resting_guest(&mut m, MedicinePolicy::Herbal);
    tend(&mut camp, &mut m);
    assert!(camp.trade.guests[0].tended, "{}", camp.colonists[0].status);
    assert_eq!(
        (total(&m, INDUSTRIAL_MEDICINE), total(&m, HERBAL_MEDICINE)),
        (2, 1)
    );
    let mut m = Mock::default();
    let mut camp = resting_guest(&mut m, MedicinePolicy::NoMedicine);
    tend(&mut camp, &mut m);
    assert!(camp.trade.guests[0].tended);
    assert_eq!(
        (total(&m, INDUSTRIAL_MEDICINE), total(&m, HERBAL_MEDICINE)),
        (2, 2)
    );
}

#[test]
fn no_care_leaves_the_guest_alone() {
    let mut m = Mock::default();
    let mut camp = resting_guest(&mut m, MedicinePolicy::NoCare);
    tend(&mut camp, &mut m);
    assert!(!camp.trade.guests[0].tended);
    assert_eq!(rested_since(&camp), SINCE);
    assert_eq!(
        (total(&m, INDUSTRIAL_MEDICINE), total(&m, HERBAL_MEDICINE)),
        (2, 2)
    );
}

#[test]
fn a_guest_saved_before_tending_loads_untended() {
    let mut old = serde_json::to_value(Guest {
        tended: true,
        ..Guest::default()
    })
    .unwrap();
    old.as_object_mut().unwrap().remove("tended");
    assert!(!serde_json::from_value::<Guest>(old).unwrap().tended);
}
