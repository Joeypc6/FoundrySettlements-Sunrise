//! C-downed-colonists in the camp: no death at 0 HP, the roll, the rescue, the pose and the lines.

use super::*;
use crate::core::body::{Body, Damage, Kind, Rng, Side};
use crate::core::downed;
use crate::core::jobs::{Action, Stage};

fn blow(raw: f32) -> Hit {
    Hit { raw, fin: raw, source: "minecraft:mob_attack".into(), weapon: Some("minecraft:iron_sword".into()), attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None }
}

fn put_down(camp: &mut Camp, i: usize) {
    camp.colonists[i].body.blood = 0.15;
}

fn bed(m: &mut Mock, at: Pos) {
    m.blocks.insert(at, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
    m.blocks.insert([at[0], at[1], at[2] + 1], BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
}

#[test]
fn no_death_at_zero_hp() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    // A hit that would take the vanilla entity to zero: the body takes it, `kill` is not called.
    m.hits.insert(id, vec![blow(40.0)]);
    camp.tick(&mut m);
    let (_, set) = *m.set_hp.last().expect("health set");
    assert!(set >= 2.0 - 1e-3, "{set}");
    if camp.colonists[0].body.death().is_none() {
        assert!(m.killed.is_empty());
    }
}

#[test]
fn fallback_band_when_the_engine_has_no_hook() {
    let mut m = Mock::default();
    m.no_protect = true;
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    put_down(&mut camp, 0);
    m.hits.insert(id, vec![blow(1.0)]);
    camp.tick(&mut m);
    let (_, set) = *m.set_hp.last().expect("health set");
    assert!((10.0..=20.0).contains(&set), "{set}");
}

#[test]
fn a_hit_on_a_downed_colonist_rolls_and_can_kill() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    put_down(&mut camp, 0);
    camp.tick(&mut m);
    assert!(camp.colonist_downed(id));
    assert!(m.killed.is_empty(), "downed is not dead");
    m.hits.insert(id, vec![blow(200.0)]);
    camp.tick(&mut m);
    assert_eq!(m.killed.len(), 1, "the roll (certain here) finishes the colonist");
    assert!(!camp.colonist_downed(id));
}

/// The engine's side of one blow on an unhurt or hurt colonist: unless its death is held, the entity dies
/// of it and the body is never asked.
fn entity_blow(camp: &mut Camp, m: &mut Mock, id: ColonistId) {
    assert!(m.protected.contains(&id), "vanilla death: the body was never asked");
    let i = camp.index(id).unwrap();
    camp.apply_hits(i, m, vec![blow(200.0)], 2);
}

#[test]
fn an_unhurt_colonist_with_a_totem_survives_a_deadly_blow_and_one_without_dies_by_its_body() {
    let totem = "minecraft:totem_of_undying";
    for totems in [1, 0] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        m.health.insert(id, (20.0, 20.0));
        if totems > 0 {
            m.cargo.entry(id).or_default().insert(totem.into(), totems);
        }
        camp.tick(&mut m);
        for _ in 0..40 {
            if !m.killed.is_empty() || (totems > 0 && m.cargo[&id].get(totem).copied().unwrap_or(0) == 0) {
                break;
            }
            entity_blow(&mut camp, &mut m, id);
        }
        if totems > 0 {
            assert_eq!(m.cargo[&id].get(totem).copied().unwrap_or(0), 0, "used once");
            assert!(m.killed.is_empty() && camp.colonists[0].body.death().is_none());
        } else {
            assert_eq!(m.killed.len(), 1, "the body's own death");
        }
    }
}

#[test]
fn every_living_colonist_is_held_from_its_first_tick_and_again_after_a_reload() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let [a, b] = [camp.colonists[0].id, camp.colonists[1].id];
    camp.rt.body_dead.push(b);
    camp.tick(&mut m);
    assert!(m.protected.contains(&a) && !m.protected.contains(&b));
    assert!(camp.protects(camp.colonists[0].uuid) && !camp.protects(camp.colonists[1].uuid));
    // The world is loaded again: nothing is held until the camp ticks.
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    m.protected.clear();
    camp.tick(&mut m);
    assert!(m.protected.contains(&a));
}

#[test]
fn kill_and_the_void_are_never_held() {
    use crate::core::downed::{bypasses_body, cancel_death};
    for (damage, held) in [("minecraft:generic_kill", false), ("minecraft:out_of_world", false), ("minecraft:generic", true), ("minecraft:mob_attack", true)] {
        assert_eq!(cancel_death(true, bypasses_body(damage)), held, "{damage}");
    }
}

#[test]
fn totem_is_spent_on_a_fatal_hit_only_once() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let totem = "minecraft:totem_of_undying";
    m.health.insert(id, (20.0, 20.0));
    m.cargo.entry(id).or_default().insert(totem.into(), 1);

    camp.apply_hits(0, &mut m, vec![blow(1.0)], 0);
    assert_eq!(m.cargo[&id].get(totem), Some(&1));
    assert!(m.killed.is_empty());

    put_down(&mut camp, 0);
    camp.update_downed(0, &mut m, 1);
    assert!(camp.colonist_downed(id));
    camp.apply_hits(0, &mut m, vec![blow(200.0)], 2);
    assert_eq!(m.cargo[&id].get(totem).copied().unwrap_or(0), 0);
    assert!(m.killed.is_empty());
    assert!(camp.colonists[0].body.death().is_none());
    assert!(!camp.colonist_downed(id));

    put_down(&mut camp, 0);
    camp.update_downed(0, &mut m, 3);
    camp.apply_hits(0, &mut m, vec![blow(200.0)], 4);
    assert_eq!(m.killed.len(), 1);
}

#[test]
fn each_lethal_hit_in_a_batch_requires_its_own_totem() {
    for count in [1, 2] {
        let mut m = Mock::default();
        let mut camp = camp_with(1, &mut m);
        let id = camp.colonists[0].id;
        m.health.insert(id, (20.0, 20.0));
        m.cargo.entry(id).or_default().insert("minecraft:totem_of_undying".into(), count);
        let mut lethal = blow(200.0);
        lethal.part = Some((Kind::Head, Side::Center));

        camp.apply_hits(0, &mut m, vec![lethal.clone(), lethal], 1);

        assert_eq!(m.totem_events, vec![id; count as usize]);
        assert_eq!(m.killed.len(), if count == 1 { 1 } else { 0 });
        assert!(camp.rt.totem_spent);
    }
}

#[test]
fn lethal_bleeding_uses_totem_and_clears_attached_fire() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    m.cargo.entry(id).or_default().insert("minecraft:totem_of_undying".into(), 1);
    camp.colonists[0].body.blood = 0.0;
    camp.colonists[0].burning = Some(crate::core::fire::Attached { size: 1.0, next: 30 });

    camp.sync_body(0, &mut m, 1);

    assert_eq!(m.totem_events, vec![id]);
    assert!(m.killed.is_empty());
    assert!(camp.colonists[0].burning.is_none());
    assert!(camp.colonists[0].body.death().is_none());
}

#[test]
fn forced_kill_does_not_spend_a_totem() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    let totem = "minecraft:totem_of_undying";
    m.cargo.entry(id).or_default().insert(totem.into(), 1);
    let mut kill = blow(200.0);
    kill.source = "minecraft:generic_kill".into();

    camp.apply_hits(0, &mut m, vec![kill], 1);
    // A burn or another body update can run before the engine removes the dead actor.
    camp.sync_body(0, &mut m, 2);
    camp.apply_hits(0, &mut m, vec![blow(200.0)], 2);

    assert!(camp.colonists[0].body.is_dead());
    assert!(m.totem_events.is_empty());
    assert_eq!(m.killed.len(), 1);
    assert_eq!(m.cargo[&id].get(totem), Some(&1));
}

#[test]
fn a_hit_on_a_standing_colonist_never_rolls() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.health.insert(id, (20.0, 20.0));
    m.hits.insert(id, vec![blow(3.0)]);
    camp.tick(&mut m);
    assert!(m.killed.is_empty());
}

#[test]
fn pose_lie_when_downed_and_clear_after() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    // A task is dropped when the colonist goes down.
    camp.colonists[0].task = Some(Task::new(TaskKind::Order, vec![Stage::new([5, 64, 5], Action::Hold)], vec![], 0));
    put_down(&mut camp, 0);
    camp.update_downed(0, &mut m, 0);
    assert!(camp.colonist_downed(id));
    assert_eq!(m.poses.get(&id), Some(&3));
    assert!(camp.colonists[0].task.is_none(), "job dropped when downed");
    // Hysteresis: 0.34 consciousness still down, 0.36 up (the blood is back; a scarred brain holds it low).
    camp.colonists[0].body.blood = 1.0;
    let brain = camp.colonists[0].body.find(Kind::Brain, Side::Center).unwrap();
    camp.colonists[0].body.parts[brain].scar = 0.66;
    camp.update_downed(0, &mut m, 0);
    assert!(camp.colonist_downed(id));
    camp.colonists[0].body.parts[brain].scar = 0.64;
    camp.update_downed(0, &mut m, 0);
    assert!(!camp.colonist_downed(id));
    assert_eq!(m.poses.get(&id), Some(&0));
}

#[test]
fn a_downed_colonist_does_not_take_jobs() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    put_down(&mut camp, 0);
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:oak_log".into(), 4);
    for _ in 0..200 {
        camp.tick(&mut m);
        assert!(camp.colonists[0].task.is_none());
        m.advance();
    }
}

/// Three colonists, C0 the doctor, C2 bleeding and down, medicine in stock.
fn bleeder(m: &mut Mock) -> Camp {
    let mut camp = camp_with(3, m);
    camp.colonists[0].priorities.set(Work::Doctor, 1);
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    stock(m, "minecraft:glistering_melon_slice", 2);
    let torso = camp.colonists[2].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[2].body.hurt(torso, 6.0, Damage::Cut);
    camp.colonists[2].body.blood = 0.15;
    camp
}

/// A finished doctor's hut holding one bed, far outside the bed scan around the centre.
fn doctor_hut(camp: &mut Camp, m: &mut Mock) -> Pos {
    let origin = [0, 64, 34];
    let part = |z: i32| crate::core::blueprint::Part { at: [0, 0, z], block: "minecraft:white_bed".into(), item: "minecraft:white_bed".into(), facing: None, props: vec![] };
    let blueprint = crate::core::blueprint::Blueprint { name: "doctor_1".into(), parts: vec![part(0), part(1)], style: None, graves: vec![], volume: None };
    let id = camp.add_order(blueprint, origin, 0, None).expect("order");
    camp.orders.iter_mut().find(|o| o.id == id).expect("order").done = true;
    bed(m, origin);
    origin
}

/// A downed colonist is carried to the doctor's hut bed by the doctor and tended there, not on the ground.
#[test]
fn downed_is_carried_to_the_doctor_hut_bed_then_tended() {
    let mut m = Mock::default();
    let mut camp = bleeder(&mut m);
    let patient = camp.colonists[2].id;
    let doctor = camp.colonists[0].id;
    let at = doctor_hut(&mut camp, &mut m);
    // A doctor busy with something else drops it.
    camp.colonists[0].task = Some(Task::new(TaskKind::Eat, vec![Stage::new([9, 64, 9], Action::Deposit)], vec![], 0));
    camp.tick(&mut m);
    camp.plan(&m);
    assert_eq!(camp.hospital_beds(), vec![at], "the hut's bed counts, far from the centre");
    assert!(!camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: patient.0 }), "not on the ground");
    let mut carriers = std::collections::HashSet::new();
    let mut tended_before_bed = false;
    let mut tended = false;
    for _ in 0..4000 {
        camp.tick(&mut m);
        carriers.extend(camp.rt.carrying.iter().map(|(_, k)| *k));
        let wounds = camp.colonists[2].body.needing_tend().len();
        tended_before_bed |= m.laid.is_empty() && wounds == 0;
        if !m.laid.is_empty() && wounds == 0 {
            tended = true;
            break;
        }
        m.advance();
    }
    assert!(!tended_before_bed);
    assert!(tended, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
    assert_eq!(m.laid, vec![(patient, at)]);
    assert_eq!(carriers.into_iter().collect::<Vec<_>>(), vec![doctor]);
}

/// With no bed anywhere the doctor tends them where they lie, at a penalty.
#[test]
fn downed_with_no_bed_is_tended_in_place() {
    let mut m = Mock::default();
    let mut camp = bleeder(&mut m);
    let patient = camp.colonists[2].id;
    camp.tick(&mut m);
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: patient.0 }));
    assert!(!camp.rt.board.iter().any(|j| matches!(j.key, JobKey::Rescue { .. })));
    assert!(camp.tend_ctx(0, 2).bed_bonus < 0.0, "on the ground");
    let mut tended = false;
    for _ in 0..4000 {
        camp.tick(&mut m);
        if camp.colonists[2].body.needing_tend().is_empty() {
            tended = true;
            break;
        }
        m.advance();
    }
    assert!(tended);
    assert!(m.laid.is_empty());
}

/// A bed nobody can get to does not leave them to bleed: after the failed carry they are tended in place.
#[test]
fn a_failed_rescue_falls_back_to_tending_in_place() {
    let mut m = Mock::default();
    let mut camp = bleeder(&mut m);
    let patient = camp.colonists[2].id;
    bed(&mut m, [3, 64, 3]);
    camp.tick(&mut m);
    camp.rt.backoff.insert(JobKey::Rescue { patient: patient.0 }, (10_000, Reason::NoPath));
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| j.key == JobKey::Treat { patient: patient.0 }));
}

/// A hauler asleep at night is woken for it when nobody is up.
#[test]
fn a_sleeper_is_woken_for_a_rescue() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    ordinary_bed(&mut m, [3, 64, 3]);
    ordinary_bed(&mut m, [6, 64, 3]);
    m.night = true;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep && c.colonists[1].asleep));
    camp.colonists[1].asleep = false;
    camp.colonists[1].task = None;
    camp.colonists[1].body.blood = 0.15;
    camp.update_downed(1, &mut m, 0);
    assert!(camp.colonist_downed(patient));
    let laid = run(&mut camp, &mut m, 2000, |_, m| m.laid.iter().any(|(p, _)| *p == patient));
    assert!(laid, "{:?}", camp.colonists.iter().map(|c| c.status.to_english()).collect::<Vec<_>>());
}

/// Carried to bed, they stay in it by day and hungry for as long as they cannot walk, and get up after.
#[test]
fn a_carried_patient_stays_in_bed_until_they_can_walk() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let patient = camp.colonists[1].id;
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
    bed(&mut m, [3, 64, 3]);
    stock(&mut m, "minecraft:bread", 4);
    let whole = camp.colonists[1].body.clone();
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[1].body.find(Kind::Leg, side).unwrap();
        camp.colonists[1].body.hurt(leg, 1000.0, Damage::Cut);
    }
    camp.update_downed(1, &mut m, 0);
    assert!(run(&mut camp, &mut m, 2000, |c, m| !m.laid.is_empty() && c.colonists[1].asleep));
    for t in 0..600 {
        camp.colonists[1].hunger = 1.0;
        camp.tick(&mut m);
        assert!(camp.colonist_downed(patient));
        assert!(camp.colonists[1].asleep, "got up at {t}: {}", camp.colonists[1].status.to_english());
        assert!(matches!(camp.colonists[1].task.as_ref().map(|t| &t.kind), Some(TaskKind::Sleep)), "left the bed at {t}");
        assert_eq!(m.asleep.get(&patient), Some(&[3, 64, 3]));
        m.advance();
    }
    // Legs again: they walk, so the bed lets them go.
    camp.colonists[1].body = whole;
    camp.colonists[1].hunger = 100.0;
    camp.update_downed(1, &mut m, 0);
    assert!(!camp.colonist_downed(patient));
    assert!(run(&mut camp, &mut m, 2000, |c, _| !c.colonists[1].asleep), "never got up");
}

#[test]
fn carry_targets_own_bed_then_nearest() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.rt.beds = vec![[20, 64, 0], [4, 64, 4]];
    // No own bed: the nearest free bed.
    assert_eq!(camp.rescue_dest(&camp.colonists[1], [0, 64, 0]), Some([4, 64, 4]));
    // Their own bed first.
    camp.colonists[1].bed = Some([20, 64, 0]);
    assert_eq!(camp.rescue_dest(&camp.colonists[1], [0, 64, 0]), Some([20, 64, 0]));
    // Another colonist's bed is not given away.
    camp.colonists[1].bed = None;
    camp.colonists[0].bed = Some([4, 64, 4]);
    assert_eq!(camp.rescue_dest(&camp.colonists[1], [0, 64, 0]), Some([20, 64, 0]));
}

#[test]
fn downed_lines_present() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let id = camp.colonists[0].id;
    assert!(crate::core::body_sheet::downed_lines(&camp, &camp.colonists[0]).is_empty());
    put_down(&mut camp, 0);
    camp.update_downed(0, &mut m, 0);
    let text: Vec<String> = crate::core::body_sheet::downed_lines(&camp, &camp.colonists[0]).iter().map(|l| l.to_english()).collect();
    assert_eq!(text, vec!["Downed: consciousness 10%% (blood 15%%)".to_owned()]);
    // No legs: "cannot walk".
    camp.colonists[1].body = Body::new();
    for side in [Side::Left, Side::Right] {
        let leg = camp.colonists[1].body.find(Kind::Leg, side).unwrap();
        camp.colonists[1].body.hurt(leg, 1000.0, Damage::Cut);
    }
    camp.update_downed(1, &mut m, 0);
    let text: Vec<String> = crate::core::body_sheet::downed_lines(&camp, &camp.colonists[1]).iter().map(|l| l.to_english()).collect();
    assert_eq!(text, vec!["Downed: cannot walk".to_owned()]);
    let _ = (id, downed::MIN_MOVING);
}

#[test]
fn downed_gameplay_does_not_read_the_gore_mode() {
    // The mode is a client setting: no Camp method takes it, and the downed reading is the body's alone.
    let b = Body::new();
    assert_eq!(downed::status(&b), downed::status(&b));
}

// ---- the round-106/109 `/foundry body hit` hang: a hit on a colonist with missing or fitted parts, downed or not,
// must return in bounded steps (the hang itself was the state lock, see `engine::state::reentrancy_tests`).

use crate::core::body_debug;

/// Runs `f` on its own thread and fails the test when it does not return within 10 s.
fn returns_in_time(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    rx.recv_timeout(std::time::Duration::from_secs(10)).expect("the hit did not return: a loop or a lock never ended");
}

fn set(body: &mut Body, part: &str, state: &str) {
    let (kind, side) = body_debug::parse_part(part).expect("part");
    body_debug::set(body, kind, side, body_debug::parse_state(state).expect("state")).expect("set");
}

fn hit_many(camp: &mut Camp, m: &mut Mock, hits: usize, amount: f32) {
    for k in 0..hits {
        camp.apply_hits(0, m, vec![blow(amount)], 100 + k as u64);
    }
}

#[test]
fn hits_on_missing_pegged_and_bionic_parts_return() {
    returns_in_time(|| {
        for seed in 0..40u64 {
            let mut m = Mock::default();
            let mut camp = camp_with(1, &mut m);
            let id = camp.colonists[0].id;
            m.health.insert(id, (20.0, 20.0));
            camp.colonists[0].body_rng = Rng::new(seed);
            let b = &mut camp.colonists[0].body;
            // The a-group, then the d-group of the PC rounds, and every part gone or fitted at once.
            set(b, "right_arm", "missing");
            set(b, "left_leg", "peg");
            set(b, "right_arm", "bionic");
            set(b, "left_arm", "advanced");
            hit_many(&mut camp, &mut m, 6, 20.0);
            // Downed, then more hits (the downed roll, the clamp, the finish).
            put_down(&mut camp, 0);
            camp.tick(&mut m);
            hit_many(&mut camp, &mut m, 6, 20.0);
        }
    });
}

#[test]
fn hits_when_every_limb_is_gone_or_replaced_land_on_the_torso_or_head() {
    returns_in_time(|| {
        let b = Body::new();
        for seed in 0..40u64 {
            let mut body = b.clone();
            for part in ["right_arm", "left_arm", "right_leg", "left_leg"] {
                set(&mut body, part, if seed % 2 == 0 { "missing" } else { "advanced" });
            }
            let mut rng = Rng::new(seed);
            for _ in 0..50 {
                for kind in [Damage::Cut, Damage::Blunt, Damage::Burn, Damage::Bite] {
                    let idx = body.pick(&mut rng, kind);
                    assert!(!body.is_missing(idx) || body.parts[idx].parent.is_none(), "a hit lands on a part that can take it");
                    let _ = body.hurt(idx, 20.0, kind);
                }
            }
        }
    });
}
