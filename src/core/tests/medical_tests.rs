//! RC4: hospital rooms, per-wound doctoring and the medicine policy.

use super::*;
use crate::core::body::{Body, Damage, Kind, Medicine, Rng, Side, TendCtx};
use crate::core::jobs::{Action, Detail};
use crate::core::work::choose_medicine;

fn wound(c: &mut Colonist, kind: Kind, side: Side, hp: f32, how: Damage) {
    let i = c.body.find(kind, side).expect("part");
    c.body.hurt(i, hp, how);
}

fn stocked(item: &'static str, n: u32) -> impl Fn(&str) -> u32 {
    move |m| if m == item { n } else { 0 }
}

#[test]
fn doctor_tends_all_wounds_one_medicine() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    m.health.insert(camp.colonists[0].id, (20.0, 20.0));
    m.health.insert(patient, (14.0, 20.0));
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 4.0, Damage::Cut);
    wound(&mut camp.colonists[1], Kind::Arm, Side::Left, 3.0, Damage::Cut);
    wound(&mut camp.colonists[1], Kind::Leg, Side::Right, 3.0, Damage::Stab);
    assert_eq!(camp.colonists[1].body.needing_tend().len(), 3);
    stock(&mut m, "minecraft:glistering_melon_slice", 3);
    let done = run(&mut camp, &mut m, 3000, |c, _| c.colonists[1].body.needing_tend().is_empty());
    assert!(done, "{}", camp.colonists[0].status);
    assert_eq!(total(&m, "minecraft:glistering_melon_slice"), 2, "one medicine for the whole visit");
    let wounds: Vec<_> = camp.colonists[1].body.parts.iter().flat_map(|p| p.injuries.iter()).collect();
    assert_eq!(wounds.len(), 3);
    assert!(wounds.iter().all(|i| i.tended.is_some()));
}

#[test]
fn plan_doctoring_skips_tended() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    m.health.insert(patient, (20.0, 20.0));
    stock(&mut m, "minecraft:glistering_melon_slice", 1);
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 4.0, Damage::Cut);
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: patient.0 }));
    let (mut rng, ctx) = (Rng::new(1), TendCtx::default());
    camp.colonists[1].body.tend_all(&mut rng, 5, Medicine::Medicine, ctx);
    camp.plan(&m);
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Treat { .. })));
}

#[test]
fn plan_doctoring_targets_untended_below_full_health() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    // 95% health: the old "under 70%" rule would have ignored it; a small untended wound counts now.
    m.health.insert(patient, (19.0, 20.0));
    wound(&mut camp.colonists[1], Kind::Arm, Side::Left, 1.0, Damage::Blunt);
    stock(&mut m, "minecraft:glow_berries", 1);
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| j.key == (JobKey::Treat { patient: patient.0 })).expect("a treat job");
    assert_eq!(job.detail, Detail::Treat { medicine: "minecraft:glow_berries".into() });
}

#[test]
fn hospital_beds_only_in_hospital_room() {
    use crate::core::rooms::{Hint, Role};
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let bed = [3, 64, 3];
    camp.rt.beds = vec![bed];
    let mut room = |role: Role, hospital: bool| crate::core::rooms::Room {
        building: 1,
        role,
        cells: Default::default(),
        floor: 9,
        doors: vec![],
        beds: vec![bed, [3, 64, 4]],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Default::default(),
        t_c: None,
        thermal: Default::default(),
        hint: Hint { hospital, prison: false },
        min: [0; 3],
        max: [0; 3],
    };
    camp.rt.rooms.rooms = vec![room(Role::Bedroom, false)];
    assert!(camp.hospital_beds().is_empty(), "a bedroom's bed is not a hospital bed");
    camp.rt.rooms.rooms = vec![room(Role::Hospital, true)];
    assert_eq!(camp.hospital_beds(), vec![bed]);
    // A cot makes it no hospital (the room scorer's rule): then the role is not Hospital.
    camp.rt.rooms.rooms = vec![room(Role::Barracks, true)];
    assert!(camp.hospital_beds().is_empty());
}

#[test]
fn choose_medicine_table() {
    let all = |_: &str| 1u32;
    let none = |_: &str| 0u32;
    // Nothing to tend.
    assert_eq!(choose_medicine(&Body::new(), &all), None);
    // Minor, no bleeding (a bruise of 2 hp): herbal if there is any, else bare hands.
    let mut minor = Body::new();
    minor.hurt(minor.find(Kind::Arm, Side::Left).unwrap(), 2.0, Damage::Blunt);
    assert_eq!(choose_medicine(&minor, &stocked("minecraft:glow_berries", 2)).unwrap().medicine, Medicine::Herbal);
    assert_eq!(choose_medicine(&minor, &none).unwrap().item, None);
    // Not even a good medicine for a bruise although stocked.
    assert_eq!(choose_medicine(&minor, &stocked("minecraft:glistering_melon_slice", 2)).unwrap().medicine, Medicine::None);
    // Bleeding: medicine, falling back to herbal.
    let mut cut = Body::new();
    cut.hurt(cut.find(Kind::Arm, Side::Left).unwrap(), 2.0, Damage::Cut);
    assert_eq!(choose_medicine(&cut, &all).unwrap().medicine, Medicine::Medicine);
    assert_eq!(choose_medicine(&cut, &stocked("minecraft:honey_bottle", 1)).unwrap().medicine, Medicine::Herbal);
    // Blood 0.3: the best, advanced medicine too.
    let mut bled = Body::new();
    bled.blood = 0.3;
    bled.hurt(bled.find(Kind::Arm, Side::Left).unwrap(), 2.0, Damage::Cut);
    let pick = choose_medicine(&bled, &all).unwrap();
    assert_eq!((pick.medicine, pick.item), (Medicine::Advanced, Some(crate::core::body::ADVANCED_MEDICINE)));
    assert_eq!(choose_medicine(&bled, &stocked("minecraft:golden_apple", 1)).unwrap().item, Some("minecraft:golden_apple"));
    assert_eq!(choose_medicine(&bled, &stocked("minecraft:glistering_melon_slice", 1)).unwrap().medicine, Medicine::Medicine);
}

#[test]
fn self_tend_is_0_7_and_hospital_bed_adds_0_1() {
    // Same seed: the roll is identical, so the factor is exact.
    let quality = |ctx: TendCtx| {
        let mut b = Body::new();
        b.hurt(b.find(Kind::Torso, Side::Center).unwrap(), 4.0, Damage::Cut);
        b.tend_all(&mut Rng::new(9), 4, Medicine::Medicine, ctx).unwrap()
    };
    let base = quality(TendCtx::default());
    let own = quality(TendCtx { self_tend: true, ..Default::default() });
    let bed = quality(TendCtx { bed_bonus: 0.1, ..Default::default() });
    assert!((own - base * 0.7).abs() < 1e-5, "{own} vs {base}");
    assert!((bed - (base + 0.1).min(1.0)).abs() < 1e-5, "{bed} vs {base}");
    assert!(base < 0.85, "room under the cap so the bonus shows: {base}");
}

#[test]
fn medicine_research_adds_0_1() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    assert_eq!(camp.tend_ctx(0, 1).bed_bonus, 0.0);
    camp.research.unlocked.push("Medicine".into());
    assert!((camp.tend_ctx(0, 1).bed_bonus - 0.1).abs() < 1e-6);
    assert!(camp.tend_ctx(0, 0).self_tend);
    // In a hospital bed too: 0.2.
    let bed = [5, 64, 5];
    camp.rt.beds = vec![bed];
    camp.colonists[1].sickbed = Some(bed);
    camp.rt.rooms.rooms.clear();
    assert!((camp.tend_ctx(0, 1).bed_bonus - 0.1).abs() < 1e-6, "no hospital room, no bed bonus");
}

#[test]
fn colonist_page_lines_count_untended_wounds() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    assert!(crate::core::body_sheet::wound_lines(&camp, &camp.colonists[0]).is_empty());
    wound(&mut camp.colonists[0], Kind::Torso, Side::Center, 4.0, Damage::Cut);
    let l = crate::core::body_sheet::wound_lines(&camp, &camp.colonists[0]);
    assert_eq!(l.len(), 2);
    assert!(l[0].to_english().contains("Untended wounds: 1"));
    camp.colonists[0].body.tend_all(&mut Rng::new(1), 5, Medicine::Medicine, TendCtx::default());
    let l = crate::core::body_sheet::wound_lines(&camp, &camp.colonists[0]);
    assert_eq!(l.len(), 1);
    assert!(l[0].to_english().contains("Untended wounds: 0"));
}

fn stone() -> BlockView {
    BlockView::Block { id: "minecraft:stone".into(), mature: false }
}

#[test]
fn the_doctor_walks_to_a_free_cell_beside_the_bed_not_into_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    // The patient lies in a bed (a block nobody can stand in) boxed in on every side but the south.
    let bed = [5, 64, 5];
    m.pos.insert(patient, [5.5, 64.0, 5.5]);
    m.blocks.insert(bed, BlockView::Block { id: "minecraft:white_bed".into(), mature: false });
    for (dx, dz) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1), (1, 0), (1, 1)] {
        m.blocks.insert([5 + dx, 64, 5 + dz], stone());
    }
    m.health.insert(camp.colonists[0].id, (20.0, 20.0));
    m.health.insert(patient, (14.0, 20.0));
    wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 4.0, Damage::Cut);
    stock(&mut m, "minecraft:glistering_melon_slice", 2);
    let stage_at = |c: &Camp| c.colonists[0].task.as_ref().and_then(|t| t.stages.iter().find(|s| matches!(s.action, Action::Treat { .. })).map(|s| s.at));
    let mut seen = None;
    for _ in 0..600 {
        camp.tick(&mut m);
        seen = seen.or_else(|| stage_at(&camp));
        m.advance();
    }
    assert_eq!(seen, Some([5, 64, 6]), "the doctor's stage is the one free cell beside the bed");
}

#[test]
fn two_doctors_treat_two_patients() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    for k in 0..2 {
        // Doctors C0 and C1 do nothing but doctoring; C2 and C3 lie hurt.
        camp.colonists[k].priorities = Priorities([0; WORKS]);
        camp.colonists[k].priorities.0[Work::Doctor.index()] = 1;
        m.health.insert(camp.colonists[k].id, (20.0, 20.0));
        camp.colonists[k + 2].priorities = Priorities([0; WORKS]);
        m.health.insert(camp.colonists[k + 2].id, (14.0, 20.0));
        wound(&mut camp.colonists[k + 2], Kind::Torso, Side::Center, 4.0, Damage::Cut);
    }
    // Each patient lies in a bed boxed in on three sides, the doctors start far away.
    for (k, x) in [(2usize, 5), (3, 15)] {
        let id = camp.colonists[k].id;
        m.pos.insert(id, [x as f64 + 0.5, 64.0, 5.5]);
        m.blocks.insert([x, 64, 5], BlockView::Block { id: "minecraft:white_bed".into(), mature: false });
        for (dx, dz) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1), (1, 0), (1, 1)] {
            m.blocks.insert([x + dx, 64, 5 + dz], stone());
        }
    }
    stock(&mut m, "minecraft:glistering_melon_slice", 4);
    let done = run(&mut camp, &mut m, 4000, |c, _| c.colonists[2].body.needing_tend().is_empty() && c.colonists[3].body.needing_tend().is_empty());
    assert!(done, "both patients are tended: {} / {}", camp.colonists[0].status, camp.colonists[1].status);
}

#[test]
fn doctor_cures_a_heart_attack_through_the_treat_action() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    camp.colonists[1].priorities = Priorities([0; WORKS]);
    camp.colonists[0].joined = 1;
    m.health.insert(camp.colonists[0].id, (20.0, 20.0));
    m.health.insert(patient, (20.0, 20.0));
    stock(&mut m, "minecraft:glistering_melon_slice", 1);
    camp.fire_event_by_id(&mut m, 0, "heart_attack", None).unwrap();
    assert!(camp.colonists[1].body.heart_attack.is_some() && camp.colonist_downed(patient));
    let done = run(&mut camp, &mut m, crate::core::heart_attack::WINDOW / 2, |c, _| c.colonists[1].body.heart_attack.is_none());
    assert!(done, "{}", camp.colonists[0].status);
    assert!(!camp.colonist_downed(patient));
    assert!(m.killed.is_empty());
    assert_eq!(total(&m, "minecraft:glistering_melon_slice"), 0);
}

#[test]
fn an_outbreak_strikes_one_to_three_and_a_doctor_tends_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(5, &mut m);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    camp.fire_event_by_id(&mut m, 0, "disease_outbreak", None).unwrap();
    let ill: Vec<_> = camp.colonists.iter().filter_map(|c| c.body.disease).collect();
    assert!((1..=3).contains(&ill.len()));
    assert!(ill.iter().all(|d| d.kind == ill[0].kind));
    let done = run(&mut camp, &mut m, 6000, |c, _| c.colonists.iter().any(|c| c.body.disease.is_some_and(|d| d.tended_q.is_some())));
    assert!(done);
}

#[test]
fn a_patient_in_the_dark_is_tended_worse_than_one_in_the_light() {
    use crate::core::lights::DARK_TEND_PENALTY;
    let quality = |level: u8| {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        camp.colonists[0].priorities = Priorities([0; WORKS]);
        camp.colonists[0].priorities.0[Work::Doctor.index()] = 1;
        camp.colonists[0].set_skill(Work::Doctor, 8);
        camp.colonists[1].priorities = Priorities([0; WORKS]);
        m.health.insert(camp.colonists[0].id, (20.0, 20.0));
        m.health.insert(camp.colonists[1].id, (14.0, 20.0));
        wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 4.0, Damage::Cut);
        m.pos.insert(camp.colonists[1].id, [5.5, 64.0, 5.5]);
        m.blocks.insert([5, 64, 5], BlockView::Block { id: "minecraft:white_bed".into(), mature: false });
        for (dx, dz) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1), (1, 0), (1, 1)] {
            m.blocks.insert([5 + dx, 64, 5 + dz], stone());
        }
        // Only the patient's cell has a known light, so the doctor works at the same speed both times,
        // and the patient is kept there.
        m.light.insert([5, 64, 5], level);
        stock(&mut m, crate::core::body::HERBAL_MEDICINE, 2);
        let patient = camp.colonists[1].id;
        assert!((0..4000).any(|_| {
            m.pos.insert(patient, [5.5, 64.0, 5.5]);
            run(&mut camp, &mut m, 1, |c, _| c.colonists[1].body.needing_tend().is_empty())
        }), "{}", camp.colonists[0].status);
        camp.colonists[1].body.parts.iter().flat_map(|p| p.injuries.iter()).find_map(|i| i.tended).expect("tended")
    };
    let (lit, dark) = (quality(15), quality(0));
    assert!((lit - dark - DARK_TEND_PENALTY).abs() < 1e-4, "{lit} vs {dark}");
}

#[test]
fn the_light_term_is_zero_when_lit_or_unknown_and_smaller_when_only_dim() {
    use crate::core::lights::{DARK_TEND_PENALTY, DIM_TEND_PENALTY};
    let mut m = Mock::default();
    let camp = camp_with(1, &mut m);
    assert_eq!(camp.tend_light(&m, 0), 0.0, "unknown light");
    for (level, want) in [(0, -DARK_TEND_PENALTY), (5, -DIM_TEND_PENALTY), (12, 0.0)] {
        m.light.insert([0, 64, 0], level);
        assert_eq!(camp.tend_light(&m, 0), want, "light {level}");
    }
}

#[test]
fn a_patient_in_a_dirty_room_is_tended_worse_and_in_a_sterile_one_better() {
    use crate::core::rooms::{Hint, Role, Room, Stats};
    let quality = |cleanliness: Option<f32>| {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        camp.colonists[0].priorities = Priorities([0; WORKS]);
        camp.colonists[0].priorities.0[Work::Doctor.index()] = 1;
        camp.colonists[0].set_skill(Work::Doctor, 8);
        camp.colonists[1].priorities = Priorities([0; WORKS]);
        m.health.insert(camp.colonists[0].id, (20.0, 20.0));
        m.health.insert(camp.colonists[1].id, (14.0, 20.0));
        wound(&mut camp.colonists[1], Kind::Torso, Side::Center, 4.0, Damage::Cut);
        m.blocks.insert([5, 64, 5], BlockView::Block { id: "minecraft:white_bed".into(), mature: false });
        for (dx, dz) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1), (1, 0), (1, 1)] {
            m.blocks.insert([5 + dx, 64, 5 + dz], stone());
        }
        if let Some(cleanliness) = cleanliness {
            // A known, scanned building: the room stays while its blocks do not change.
            camp.rt.rooms.extra.push(crate::core::rooms::Building { id: 1, bounds: ([4, 64, 4], [6, 65, 6]), hint: Hint::default() });
            camp.rescan_rooms(&m);
            camp.rt.rooms.rooms.clear();
            camp.rt.rooms.rooms.push(Room {
                building: 1,
                role: Role::Bedroom,
                cells: [[5, 64, 5], [5, 65, 5]].into_iter().collect(),
                floor: 1,
                doors: Vec::new(),
                beds: vec![[5, 64, 5]],
                cots: Vec::new(),
                tables: Vec::new(),
                chairs: Vec::new(),
                rec: Vec::new(),
                cooking: Vec::new(),
                work: Vec::new(),
                shelves: Vec::new(),
                filth: 0,
                stats: Stats { cleanliness, ..Default::default() },
                hint: Hint::default(),
                min: [5, 64, 5],
                max: [5, 65, 5],
                t_c: None,
                thermal: Default::default(),
            });
        }
        stock(&mut m, crate::core::body::HERBAL_MEDICINE, 2);
        let patient = camp.colonists[1].id;
        assert!((0..4000).any(|_| {
            m.pos.insert(patient, [5.5, 64.0, 5.5]);
            run(&mut camp, &mut m, 1, |c, _| c.colonists[1].body.needing_tend().is_empty())
        }), "{}", camp.colonists[0].status);
        camp.colonists[1].body.parts.iter().flat_map(|p| p.injuries.iter()).find_map(|i| i.tended).expect("tended")
    };
    let outdoors = quality(None);
    for (cleanliness, term) in [(0.0, 0.0), (-1.0, -0.1), (-5.0, -0.2), (0.6, 0.06)] {
        let q = quality(Some(cleanliness));
        assert!((q - outdoors - term).abs() < 1e-4, "{cleanliness}: {q} vs {outdoors}");
    }
}
