//! VILLAGES V5: infection and cure unit tests (specs/VILLAGES.md section 5).

use super::*;
use crate::core::body::{Damage, Kind, State};
use crate::core::camp::{Camp, decode_all, encode_all};
use crate::core::events::Role;
use crate::core::infected::{self, BITE_WINDOW, Stage};
use crate::core::people::Trait;
use crate::core::{Hit, Work};

fn generic_hit(amount: f32) -> Hit {
    Hit { raw: amount, fin: amount, source: "generic".into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: None, struck_as: None }
}

fn setup_hard_camp() -> (Camp, Mock, ColonistId) {
    let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
    camp.rt.rules.zombie_infection = true;
    let id = camp.enlist(0xA11CE, "Ada", 0);
    let mut w = Mock::default();
    w.difficulty = Some(3);
    w.pos.insert(id, [1.0, 64.0, 1.0]);
    (camp, w, id)
}

fn blow_until_dead(camp: &mut Camp, w: &mut Mock, id: ColonistId, attacker: &str, amount: f32) {
    for step in 0..40 {
        w.time = 100 + step * 5;
        camp.attacked(id, attacker, None, amount, w.time);
        w.hits.entry(id).or_default().push(generic_hit(amount));
        camp.tick(w);
        if !w.killed.is_empty() {
            break;
        }
    }
}

#[test]
fn zombie_hits_until_body_dies_on_hard_turns_with_no_corpse_and_one_kill() {
    let (mut camp, mut w, id) = setup_hard_camp();
    blow_until_dead(&mut camp, &mut w, id, "minecraft:zombie", 6.0);
    assert_eq!(w.killed.len(), 1, "entity killed once");
    assert!(camp.rt.turning.contains(&id), "marked turning on hard");

    assert!(infected::turn(&mut camp, id, "minecraft:overworld", [1.0, 64.0, 1.0], Some(0x99)));
    assert!(camp.corpses.is_empty(), "turning leaves no corpse");
    assert!(camp.index(id).is_none(), "removed from roster");
    assert_eq!(camp.infected.len(), 1);
    assert_eq!(camp.infected[0].stage, Stage::Turning);
    assert_eq!(camp.infected[0].gear_key, Some(0x99));
}

#[test]
fn downed_colonist_finished_by_zombie_counts() {
    let (mut camp, mut w, id) = setup_hard_camp();
    let legs: Vec<usize> = camp.colonists[0]
        .body
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == Kind::Leg)
        .map(|(i, _)| i)
        .collect();
    for idx in legs {
        camp.colonists[0].body.hurt(idx, 100.0, Damage::Cut);
    }
    w.time = 50;
    camp.tick(&mut w);
    assert!(camp.colonist_downed(id), "colonist is downed before the zombie hits");

    blow_until_dead(&mut camp, &mut w, id, "minecraft:zombie", 6.0);
    assert_eq!(w.killed.len(), 1);
    assert!(camp.rt.turning.contains(&id), "downed colonist finished by zombie turns");
}

#[test]
fn bite_cleared_by_other_attacker_kept_on_dodge_and_generic_hit_and_expires_after_a_day() {
    let (mut camp, mut w, id) = setup_hard_camp();

    // Zombie hit sets the bite mark.
    camp.attacked(id, "minecraft:zombie", None, 4.0, 100);
    assert_eq!(camp.colonists[0].bitten, Some(100));

    // Dodge (amount 0) leaves the bite mark alone.
    camp.attacked(id, "minecraft:skeleton", None, 0.0, 110);
    assert_eq!(camp.colonists[0].bitten, Some(100));

    // A generic Hit alone neither clears nor sets the bite mark.
    w.time = 120;
    w.hits.entry(id).or_default().push(generic_hit(1.0));
    camp.tick(&mut w);
    assert_eq!(camp.colonists[0].bitten, Some(100));

    // A damaging hit from another attacker clears the bite mark.
    camp.attacked(id, "minecraft:skeleton", None, 2.0, 130);
    assert_eq!(camp.colonists[0].bitten, None);

    // A generic Hit alone does not set it back.
    w.time = 140;
    w.hits.entry(id).or_default().push(generic_hit(1.0));
    camp.tick(&mut w);
    assert_eq!(camp.colonists[0].bitten, None);

    // Bite older than BITE_WINDOW does not turn on hard.
    camp.attacked(id, "minecraft:zombie", None, 4.0, 200);
    assert!(infected::roll(&mut camp.colonists[0], 3, 200 + BITE_WINDOW));
    assert!(!infected::roll(&mut camp.colonists[0], 3, 200 + BITE_WINDOW + 1));
}

#[test]
fn difficulty_and_prisoner_rules() {
    let (mut camp, mut w, id) = setup_hard_camp();
    camp.attacked(id, "minecraft:zombie", None, 4.0, 100);

    // Peaceful and easy never turn.
    assert!(!infected::roll(&mut camp.colonists[0], 0, 100));
    assert!(!infected::roll(&mut camp.colonists[0], 1, 100));

    // Easy full death path never turns.
    w.difficulty = Some(1);
    blow_until_dead(&mut camp, &mut w, id, "minecraft:zombie", 6.0);
    assert_eq!(w.killed.len(), 1);
    assert!(!camp.rt.turning.contains(&id), "easy never turns");

    // Normal turns by the 50% roll (both outcomes seen over 32 trials).
    let mut turned = 0;
    for k in 0..32u128 {
        let mut c = Camp::new(1, "Oak", [0, 64, 0]);
        let cid = c.enlist(0x1000 + k, "N", 0);
        c.attacked(cid, "minecraft:zombie", None, 4.0, 100);
        if infected::roll(&mut c.colonists[0], 2, 100) {
            turned += 1;
        }
    }
    assert!(turned > 0 && turned < 32, "normal roll should produce both outcomes, got {turned}/32");

    // Prisoner never turns even on hard.
    let (mut pcamp, _, pid) = setup_hard_camp();
    pcamp.colonists[0].prisoner = Some(crate::core::prison::Prisoner {
        id: 1,
        kind: crate::core::prison::Kind::Pillager,
        resistance: 5.0,
        order: crate::core::prison::Order::Release,
        mood: 0,
        food: 1.0,
        cot: [0, 64, 0],
        break_in: 1000.0,
        since_talk: 0,
        faction: None,
        guilty_until: 0,
        was_colonist: false,
        factionless: false,
        was_turned_captive: false,
    });
    pcamp.attacked(pid, "minecraft:zombie", None, 4.0, 100);
    assert!(!infected::roll(&mut pcamp.colonists[0], 3, 100));
    assert!(!infected::turn(&mut pcamp, pid, "minecraft:overworld", [0.0, 64.0, 0.0], None));
}

#[test]
fn zombie_death_yields_one_corpse_with_gear() {
    let (mut camp, _, id) = setup_hard_camp();
    assert!(infected::turn(&mut camp, id, "minecraft:overworld", [4.0, 64.0, 5.0], Some(0xBEEF)));
    assert!(infected::zombie_spawned(&mut camp, 0xA11CE, 0x2000));

    let restored = infected::restore(&mut camp, 0).expect("restores zombie record");
    assert_eq!(restored.id, id);
    assert_eq!(restored.gear_key, Some(0xBEEF));
    assert!(camp.infected.is_empty());
    let body = camp.died(restored.id, "minecraft:zombie_villager", [4, 64, 5], 500);
    assert!(body.is_some());
    assert_eq!(camp.corpses.len(), 1);
}

#[test]
fn cure_restores_identity_and_living_body_and_second_cure_fails_and_hire_consumes_record() {
    let (mut camp, _, id) = setup_hard_camp();
    let c = &mut camp.colonists[0];
    c.xp.0[Work::Smith.index()] = 1200;
    c.traits = vec![Trait::Tough];
    c.bonds.adjust_player(0x777, 25);
    // Destroy a vital organ, remove a limb, and fit a bionic to check revive rules.
    let brain = c.body.parts.iter().position(|p| p.kind == Kind::Brain).unwrap();
    let arm = c.body.parts.iter().position(|p| p.kind == Kind::Arm).unwrap();
    let leg = c.body.parts.iter().position(|p| p.kind == Kind::Leg).unwrap();
    c.body.parts[brain].state = State::Missing;
    c.body.parts[arm].state = State::Missing;
    let bionic = State::Fitted { item: "foundry_settlements:bionic_leg".into(), efficiency: 1.25 };
    c.body.parts[leg].state = bionic.clone();
    c.body.blood = 0.2;
    c.body.slay();
    let expected_bonds = c.bonds.clone();

    assert!(infected::turn(&mut camp, id, "minecraft:overworld", [2.0, 64.0, 3.0], Some(0xCAFE)));
    assert!(infected::zombie_spawned(&mut camp, 0xA11CE, 0x3000));

    assert!(infected::cured(&mut camp, 0x3000, 0x4000, 600));
    assert_eq!(camp.infected.len(), 1);
    assert_eq!(camp.infected[0].stage, Stage::Cured(0x4000));
    assert!(camp.trade.guests.iter().any(|g| g.uuid == 0x4000 && g.role == Role::Cured));

    // A second cure cannot consume the record.
    assert!(!infected::cured(&mut camp, 0x3000, 0x4001, 610));
    assert_eq!(camp.infected.len(), 1);
    assert_eq!(camp.infected[0].stage, Stage::Cured(0x4000));

    // At camp cap, hire returns None and keeps both record and guest.
    let cap = camp.cap();
    for k in 0..cap {
        camp.enlist(0x8000 + k as u128, &format!("Cap{k}"), 620);
    }
    assert_eq!(camp.join_guest(0x4000, 630), None);
    assert_eq!(camp.infected.len(), 1);
    assert!(camp.trade.guests.iter().any(|g| g.uuid == 0x4000));

    // Free one slot and hire: restores id, name, xp, traits, bonds, living body, and queues gear.
    let extra = camp.colonists.last().unwrap().id;
    camp.remove(extra);
    let hired = camp.join_guest(0x4000, 640).expect("hires cured guest");
    assert_eq!(hired, id);
    assert!(camp.infected.is_empty(), "hiring consumes the record");
    assert!(!camp.trade.guests.iter().any(|g| g.uuid == 0x4000));
    assert_eq!(camp.rt.restored_gear, vec![(0x4000, 0xCAFE)]);

    let back = camp.colonists.iter().find(|c| c.id == id).unwrap();
    assert_eq!(back.uuid, 0x4000);
    assert_eq!(back.name, "Ada");
    assert_eq!(back.xp.0[Work::Smith.index()], 1200);
    assert_eq!(back.traits, vec![Trait::Tough]);
    assert_eq!(back.bonds, expected_bonds);
    assert!(back.body.death().is_none(), "living body");
    assert!((back.body.blood - 1.0).abs() < 1e-6);
    assert_eq!(back.body.parts[brain].state, State::Natural, "vital organ restored");
    assert_eq!(back.body.parts[arm].state, State::Missing, "lost limb stays missing");
    assert_eq!(back.body.parts[leg].state, bionic, "bionic stays");
}

#[test]
fn save_round_trip_cured_survives_peaceful_and_cured_guest_death_leaves_corpse() {
    let (mut camp, mut w, id1) = setup_hard_camp();
    let id2 = camp.enlist(0x2222, "Bram", 0);
    let id3 = camp.enlist(0x3333, "Cora", 0);

    assert!(infected::turn(&mut camp, id1, "minecraft:overworld", [1.0, 64.0, 1.0], None));
    assert!(infected::turn(&mut camp, id2, "minecraft:overworld", [2.0, 64.0, 2.0], Some(0x11)));
    assert!(infected::zombie_spawned(&mut camp, 0x2222, 0x5002));
    assert!(infected::turn(&mut camp, id3, "minecraft:overworld", [3.0, 64.0, 3.0], Some(0x22)));
    assert!(infected::zombie_spawned(&mut camp, 0x3333, 0x5003));
    assert!(infected::cured(&mut camp, 0x5003, 0x6003, 200));

    let mut loaded = decode_all(&encode_all(&[camp])).unwrap().remove(0);
    assert_eq!(loaded.infected.len(), 3);
    assert_eq!(loaded.infected[0].stage, Stage::Turning);
    assert_eq!(loaded.infected[1].stage, Stage::Zombie(0x5002));
    assert_eq!(loaded.infected[2].stage, Stage::Cured(0x6003));

    // A Cured record after reload and peaceful tick raises no zombie and is not closed by restore.
    w.peaceful = true;
    w.difficulty = Some(0);
    w.time = 300;
    loaded.tick(&mut w);
    assert!(infected::restore(&mut loaded, 2).is_none(), "restore ignores Cured records");
    assert_eq!(loaded.infected[2].stage, Stage::Cured(0x6003));

    // A dead Cured guest removes the guest and leaves one corpse with the gear.
    let restored = infected::guest_died(&mut loaded, 0x6003).expect("cured guest death restores colonist");
    assert_eq!(restored.id, id3);
    assert_eq!(restored.uuid, 0x6003);
    assert_eq!(restored.gear_key, Some(0x22));
    assert!(!loaded.trade.guests.iter().any(|g| g.uuid == 0x6003));
    assert!(loaded.died(restored.id, "minecraft:skeleton", [3, 64, 3], 310).is_some());
    assert_eq!(loaded.corpses.len(), 1);
}

#[test]
fn zombie_kill_leaves_corpse_and_no_zombie_by_default() {
    let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
    assert!(!camp.rt.rules.zombie_infection, "zombie_infection defaults to off");
    let id = camp.enlist(0xA11CE, "Ada", 0);
    let mut w = Mock::default();
    w.difficulty = Some(3);
    w.pos.insert(id, [1.0, 64.0, 1.0]);

    blow_until_dead(&mut camp, &mut w, id, "minecraft:zombie", 6.0);
    assert_eq!(w.killed.len(), 1, "entity killed once");
    assert!(!camp.rt.turning.contains(&id), "default rule never turns a colonist into a zombie");
    assert!(camp.infected.is_empty(), "no infected zombie record created");

    let corpse_id = camp.died(id, "minecraft:zombie", [1, 64, 1], w.time);
    assert!(corpse_id.is_some(), "zombie kill produces a corpse record");
    assert_eq!(camp.corpses.len(), 1);
    assert!(camp.infected.is_empty());
}

#[test]
fn a_cured_colonist_remembers_the_cure_and_not_coming_as_a_traveller() {
    let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
    let id = camp.enlist(0xA11CE, "Ada", 0);
    assert!(infected::turn(&mut camp, id, "minecraft:overworld", [1.0, 64.0, 1.0], None));
    assert!(infected::zombie_spawned(&mut camp, 0xA11CE, 0x3000));
    assert!(infected::cured(&mut camp, 0x3000, 0x4000, 600));
    assert_eq!(camp.join_guest(0x4000, 630), Some(id));
    let memory = &camp.colonists[0].memory;
    assert_eq!(memory.recent.back().map(|e| e.kind.describe().to_english()).as_deref(), Some("was cured and came back"));
    assert_eq!(memory.count("welcomes"), 0);
}

#[test]
fn turning_forgets_what_ended_the_old_body() {
    let mut camp = Camp::new(1, "Oak", [0, 64, 0]);
    let id = camp.enlist(0xA11CE, "Ada", 0);
    camp.rt.death_causes.insert(id, "blood");
    assert!(infected::turn(&mut camp, id, "minecraft:overworld", [1.0, 64.0, 1.0], None));
    assert!(!camp.rt.death_causes.contains_key(&id));
}
