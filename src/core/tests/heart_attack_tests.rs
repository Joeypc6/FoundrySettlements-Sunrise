use super::{CARDIAC, HeartAttack, WINDOW};
use crate::core::body::{Body, Damage, Death, Kind, Medicine, Rng, Side, TendCtx};
use crate::core::camp::Camp;
use crate::core::captivity::{self, AdvanceCtx};
use crate::core::event_registry::{EventRegistry, SHIPPED_EVENTS, parse_event};
use crate::core::events::PlannedEvent;
use crate::core::factions::FactionKind;
use crate::core::jobs::JobKey;
use crate::core::medical_policy::MedicinePolicy;
use crate::core::traders::{DAY, SCAN};
use crate::core::work::choose_medicine_for;
use crate::core::{
    BlockView, ColonistId, Counts, Face, Line, Pos, Reason, Vec3, World, research_tree,
};
use std::collections::HashSet;
use std::sync::Arc;

const ID: &str = "foundry_settlements:heart_attack";

#[derive(Default)]
struct HeartWorld {
    unloaded: HashSet<ColonistId>,
    killed: Vec<(ColonistId, String)>,
}

impl World for HeartWorld {
    fn time(&self) -> u64 {
        0
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        (!self.unloaded.contains(&c)).then_some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if p[1] < 64 {
            BlockView::Block {
                id: "minecraft:grass_block".into(),
                mature: false,
            }
        } else {
            BlockView::Air
        }
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::default()
    }
    fn take(
        &mut self,
        _c: ColonistId,
        _from: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(
        &mut self,
        _c: ColonistId,
        _to: Pos,
        _face: Face,
        _item: &str,
        _n: u32,
    ) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(
        &mut self,
        _c: ColonistId,
        _pos: Pos,
        _item: &str,
        _yaw: Option<f32>,
        _props: &[(String, String)],
    ) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn guest_spawn(&mut self, _name: &str, _at: Vec3) -> Result<u128, Reason> {
        Ok(9_000)
    }
    fn kill(&mut self, c: ColonistId, cause: &Line) -> Result<(), Reason> {
        self.killed.push((c, cause.to_english()));
        Ok(())
    }
}

/// Colonist `i` joined at tick `i`; random events are off so only the forced one runs.
fn camp(n: usize) -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    for i in 0..n {
        camp.enlist(10 + i as u128, &format!("Col{i}"), i as u64);
    }
    for c in &mut camp.colonists {
        c.traits.clear();
    }
    camp.rt.rules.events_enabled = false;
    camp
}

fn strike(camp: &mut Camp, w: &mut HeartWorld, now: u64) -> usize {
    camp.fire_event_by_id(w, now, ID, None).unwrap();
    camp.colonists
        .iter()
        .position(|c| c.body.heart_attack.is_some())
        .unwrap()
}

/// A pass every `SCAN` ticks after `from`, the last one exactly at `to`.
fn passes(camp: &mut Camp, w: &mut HeartWorld, from: u64, to: u64) {
    for now in (from + SCAN..to).step_by(SCAN as usize) {
        camp.cardiac_pass(w, now);
    }
    camp.cardiac_pass(w, to);
}

fn treat(camp: &mut Camp, w: &mut HeartWorld, i: usize, now: u64) {
    let c = &mut camp.colonists[i];
    let wound = c.body.needing_tend()[0];
    assert_eq!(wound.injury, CARDIAC);
    assert!(
        c.body
            .tend(
                &mut c.body_rng,
                wound.part,
                wound.injury,
                5,
                Medicine::Medicine,
                TendCtx::default()
            )
            .is_some()
    );
    camp.sync_body(i, w, now);
}

#[test]
fn old_body_saves_load_and_an_attack_round_trips() {
    let mut body = Body::new();
    let old = serde_json::to_value(&body).unwrap();
    assert!(old.get("heart_attack").is_none());
    assert_eq!(
        serde_json::from_value::<Body>(old).unwrap().heart_attack,
        None
    );
    body.heart_attack = Some(HeartAttack {
        until: 77,
        failed: false,
        seen: 5,
    });
    let back: Body = serde_json::from_str(&serde_json::to_string(&body).unwrap()).unwrap();
    assert_eq!(back.heart_attack, body.heart_attack);
}

#[test]
fn a_camp_saved_mid_attack_keeps_the_deadline() {
    let (mut saved, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut saved, &mut w, 100);
    let text = serde_json::to_string(&saved).unwrap();

    let mut dies: Camp = serde_json::from_str(&text).unwrap();
    dies.rt.rules.events_enabled = false;
    assert_eq!(
        dies.colonists[i].body.heart_attack,
        Some(HeartAttack {
            until: 100 + WINDOW,
            failed: false,
            seen: 100
        })
    );
    passes(&mut dies, &mut w, 100, 100 + WINDOW - SCAN - 1);
    assert!(w.killed.is_empty());
    dies.events_step(&mut w, 100 + WINDOW - SCAN);
    assert_eq!(w.killed.len(), 1);

    let mut cured: Camp = serde_json::from_str(&text).unwrap();
    cured.rt.rules.events_enabled = false;
    let mut w = HeartWorld::default();
    treat(&mut cured, &mut w, i, 200);
    cured.events_step(&mut w, 100 + 2 * WINDOW);
    assert!(w.killed.is_empty());
}

#[test]
fn treatment_before_the_deadline_cures_and_the_colonist_stands() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    let id = camp.colonists[i].id;
    assert!(camp.colonist_downed(id));
    assert!(!camp.colonists[i].body.is_unhurt());
    assert!(
        camp.rt
            .jail
            .notes
            .iter()
            .any(|n| n.key == "message.foundry_settlements.heart_attack")
    );
    camp.plan(&w);
    assert!(
        camp.rt
            .board
            .iter()
            .any(|j| j.key == (JobKey::Treat { patient: id.0 }) && j.urgent),
        "a doctor is asked for"
    );

    let in_time = 100 + WINDOW - SCAN - 1;
    passes(&mut camp, &mut w, 100, in_time);
    treat(&mut camp, &mut w, i, in_time);
    assert!(!camp.colonist_downed(id));
    assert!(camp.colonists[i].body.is_unhurt());
    assert!(camp.colonists[i].body.capacities().consciousness > 0.9);
    camp.events_step(&mut w, 100 + 2 * WINDOW);
    assert!(w.killed.is_empty());
}

#[test]
fn an_untreated_attack_kills_once_at_the_deadline_despite_regeneration() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let (id, _) = research_tree::EFFECT_KEYS
        .iter()
        .find(|(_, k)| *k == "REGENERATION")
        .unwrap();
    let node = research_tree::tree()
        .nodes
        .iter()
        .find(|n| n.effects.iter().any(|e| e.id == *id && e.level == 5))
        .unwrap();
    camp.research.grant(&node.id);
    let i = strike(&mut camp, &mut w, 100);
    let c = &mut camp.colonists[i];
    c.body
        .tick(&mut c.body_rng, 24.0, crate::core::body::Rest::Hospital);
    passes(&mut camp, &mut w, 100, 100 + WINDOW - SCAN - 1);
    assert!(w.killed.is_empty());
    for step in 0..5 {
        camp.events_step(&mut w, 100 + WINDOW - SCAN + step * SCAN);
    }
    assert_eq!(w.killed.len(), 1);
    assert_eq!(w.killed[0].0, camp.colonists[i].id);
    assert!(w.killed[0].1.contains("heart failure"), "{}", w.killed[0].1);
    assert_eq!(camp.colonists[i].body.death(), Some(Death::Heart));
    assert_eq!(
        camp.rt
            .jail
            .notes
            .iter()
            .filter(|n| n.to_english().contains("heart failure"))
            .count(),
        1
    );

    let mut reloaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    let mut w = HeartWorld::default();
    reloaded.cardiac_pass(&mut w, 100 + WINDOW + 10);
    reloaded.cardiac_pass(&mut w, 100 + WINDOW + 11);
    assert_eq!(
        w.killed.len(),
        1,
        "a death the save did not finish is sent again, once"
    );
}

#[test]
fn an_unloaded_patient_keeps_the_time_left() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    camp.cardiac_pass(&mut w, 100 + SCAN);
    w.unloaded.insert(camp.colonists[i].id);
    camp.cardiac_pass(&mut w, 1_100);
    camp.cardiac_pass(&mut w, 100 + 2 * WINDOW);
    assert!(w.killed.is_empty());

    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    w.unloaded.clear();
    let back = 100 + 3 * WINDOW;
    let left = WINDOW - 2 * SCAN;
    camp.cardiac_pass(&mut w, back);
    assert!(w.killed.is_empty());
    assert_eq!(
        camp.colonists[i].body.heart_attack,
        Some(HeartAttack {
            until: back + left,
            failed: false,
            seen: back
        })
    );
    passes(&mut camp, &mut w, back, back + left - SCAN - 1);
    assert!(w.killed.is_empty());
    camp.cardiac_pass(&mut w, back + left - SCAN);
    assert_eq!(w.killed.len(), 1);
}

#[test]
fn the_first_pass_after_loading_never_fails() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    passes(&mut camp, &mut w, 100, 100 + WINDOW - 2 * SCAN);
    w.unloaded.insert(camp.colonists[i].id);
    camp.cardiac_pass(&mut w, 100 + WINDOW - 1);
    w.unloaded.clear();
    camp.cardiac_pass(&mut w, 2 * WINDOW);
    assert!(w.killed.is_empty());
    camp.cardiac_pass(&mut w, 2 * WINDOW + SCAN);
    assert_eq!(w.killed.len(), 1);
}

#[test]
fn an_unloaded_colonist_is_never_picked() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    w.unloaded.insert(camp.colonists[0].id);
    w.unloaded.insert(camp.colonists[1].id);
    assert_eq!(camp.cardiac_candidates(&w, 10), vec![2]);
    assert_eq!(strike(&mut camp, &mut w, 10), 2);
}

#[test]
fn a_tend_after_the_attack_failed_cures_nothing() {
    let mut body = Body::new();
    body.heart_attack = Some(HeartAttack {
        until: 1,
        failed: true,
        seen: 0,
    });
    let heart = body.find(Kind::Heart, Side::Center).unwrap();
    assert_eq!(
        body.tend(
            &mut Rng::new(1),
            heart,
            CARDIAC,
            10,
            Medicine::Advanced,
            TendCtx::default()
        ),
        None
    );
    assert!(body.heart_attack.is_some_and(|a| a.failed));
    assert_eq!(body.death(), Some(Death::Heart));
}

/// Production order: a pass every `SCAN` ticks, and on a shared tick the doctor's action runs before it.
#[test]
fn a_treatment_at_or_after_the_deadline_never_cures_whatever_the_pass_phase() {
    for phase in 0..SCAN {
        for late in [0, 1, SCAN] {
            let (mut camp, mut w) = (camp(4), HeartWorld::default());
            let i = strike(&mut camp, &mut w, 100);
            let at = 100 + WINDOW + late;
            for now in (100 + phase..at).step_by(SCAN as usize) {
                camp.events_step(&mut w, now);
            }
            let c = &mut camp.colonists[i];
            if let Some(worst) = c.body.needing_tend().first().copied() {
                c.body.tend(
                    &mut c.body_rng,
                    worst.part,
                    worst.injury,
                    10,
                    Medicine::Advanced,
                    TendCtx::default(),
                );
            }
            camp.sync_body(i, &mut w, at);
            camp.events_step(&mut w, at);
            assert_eq!(
                camp.colonists[i].body.death(),
                Some(Death::Heart),
                "phase {phase}, late {late}"
            );
            assert_eq!(w.killed.len(), 1, "phase {phase}, late {late}");
        }
    }
}

#[test]
fn the_window_counts_loaded_time_as_the_passes_sample_it() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    let id = camp.colonists[i].id;
    camp.cardiac_pass(&mut w, 120);
    w.unloaded.insert(id);
    w.unloaded.clear();
    camp.cardiac_pass(&mut w, 140);
    assert_eq!(
        camp.colonists[i].body.heart_attack,
        Some(HeartAttack {
            until: 100 + WINDOW,
            failed: false,
            seen: 140
        }),
        "an unload between two passes is not seen"
    );

    let (unload, load) = (300, 4_100);
    let mut now = 140;
    while w.killed.is_empty() && now < 3 * WINDOW {
        now += SCAN;
        if now == unload {
            w.unloaded.insert(id);
        }
        if now == load {
            w.unloaded.clear();
        }
        camp.cardiac_pass(&mut w, now);
        assert!(w.killed.is_empty() || !w.unloaded.contains(&id));
    }
    assert_eq!(now - 100 - (load - unload), WINDOW - SCAN);
}

#[test]
fn a_cure_in_the_first_interval_after_a_reload_counts() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    passes(&mut camp, &mut w, 100, 100 + WINDOW - 30);
    w.unloaded.insert(camp.colonists[i].id);
    camp.cardiac_pass(&mut w, 100 + WINDOW - SCAN);
    w.unloaded.clear();
    let back = 2 * WINDOW;
    camp.cardiac_pass(&mut w, back);
    assert_eq!(
        camp.colonists[i].body.heart_attack.map(|a| a.until),
        Some(back + SCAN + 1)
    );
    treat(&mut camp, &mut w, i, back + SCAN - 1);
    camp.cardiac_pass(&mut w, back + SCAN);
    assert_eq!(camp.colonists[i].body.heart_attack, None);
    assert!(w.killed.is_empty());
}

#[test]
fn a_kidnapped_patient_keeps_the_time_left_when_brought_home() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    camp.factions.ensure(42, 50);
    let i = strike(&mut camp, &mut w, 100);
    let id = camp.colonists[i].id;
    passes(&mut camp, &mut w, 100, 1_000);
    captivity::take_colonist(&mut camp, &mut w, id, FactionKind::Barbarians.slot(), 1_000).unwrap();
    let back = 3 * WINDOW;
    passes(&mut camp, &mut w, 1_000, back - SCAN);
    assert!(captivity::restore_home(&mut camp, &mut w, 0, back));
    camp.cardiac_pass(&mut w, back);
    let left = 100 + WINDOW - 1_000 - SCAN;
    let i = camp.colonists.iter().position(|c| c.id == id).unwrap();
    assert_eq!(
        camp.colonists[i].body.heart_attack,
        Some(HeartAttack {
            until: back + left,
            failed: false,
            seen: back
        })
    );
    passes(&mut camp, &mut w, back, back + left - SCAN - 1);
    assert!(w.killed.is_empty());
    camp.cardiac_pass(&mut w, back + left - SCAN);
    assert_eq!(w.killed.len(), 1);
}

/// Strikes a wounded colonist, has them kidnapped at tick 1000 and tended by the captors at captive hour 6.
fn tended_in_captivity(camp: &mut Camp, w: &mut HeartWorld) -> ColonistId {
    camp.factions.ensure(42, 50);
    let i = strike(camp, w, 100);
    let id = camp.colonists[i].id;
    let torso = camp.colonists[i]
        .body
        .find(Kind::Torso, Side::Center)
        .unwrap();
    camp.colonists[i].body.hurt(torso, 10.0, Damage::Blunt);
    passes(camp, w, 100, 1_000);
    captivity::take_colonist(camp, w, id, FactionKind::Barbarians.slot(), 1_000).unwrap();
    let mut rules = camp.rt.rules.clone();
    rules.captive_tend_percent = 100;
    let ctx = AdvanceCtx {
        world_seed: 1,
        camp_seed: camp.seed(),
        has_tied_kin: false,
    };
    camp.kidnapped[0].hours = 6;
    captivity::advance(&mut camp.kidnapped[0], &rules, ctx);
    id
}

#[test]
fn captors_tend_the_wounds_but_not_the_attack() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    tended_in_captivity(&mut camp, &mut w);
    let body = &camp.kidnapped[0].colonist.body;
    assert_eq!(
        body.heart_attack,
        Some(HeartAttack {
            until: 100 + WINDOW,
            failed: false,
            seen: 1_000
        })
    );
    let wounds: Vec<_> = body.parts.iter().flat_map(|p| p.injuries.iter()).collect();
    assert_eq!(wounds.len(), 1);
    assert!(wounds[0].tended.is_some());
}

#[test]
fn a_doctor_still_cures_the_attack_after_a_captive_returns() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let id = tended_in_captivity(&mut camp, &mut w);
    let back = 3 * WINDOW;
    assert!(captivity::restore_home(&mut camp, &mut w, 0, back));
    camp.cardiac_pass(&mut w, back);
    let i = camp.colonists.iter().position(|c| c.id == id).unwrap();
    assert_eq!(
        camp.colonists[i].body.heart_attack.map(|a| a.until),
        Some(back + 100 + WINDOW - 1_000 - SCAN)
    );
    treat(&mut camp, &mut w, i, back);
    assert_eq!(camp.colonists[i].body.heart_attack, None);
    assert!(camp.colonists[i].body.needing_tend().is_empty());
    assert!(w.killed.is_empty());
}

#[test]
fn a_camp_of_prisoners_runs_no_pass_and_loses_no_time() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let i = strike(&mut camp, &mut w, 100);
    camp.trade_tick(&mut w, 120);
    for k in 0..camp.colonists.len() {
        assert!(camp.imprison(k, [k as i32, 64, 4], 130));
    }
    for now in (140..2 * WINDOW).step_by(SCAN as usize) {
        camp.trade_tick(&mut w, now);
    }
    assert_eq!(
        camp.colonists[i].body.heart_attack.map(|a| a.seen),
        Some(120),
        "no pass ran"
    );
    camp.colonists[(i + 1) % 4].prisoner = None;
    let freed = 2 * WINDOW;
    camp.trade_tick(&mut w, freed);
    camp.trade_tick(&mut w, freed + SCAN);
    assert!(w.killed.is_empty());
    assert_eq!(
        camp.colonists[i].body.heart_attack.map(|a| a.until),
        Some(freed + WINDOW - 2 * SCAN)
    );
}

#[test]
fn a_save_without_a_last_seen_time_is_neither_extended_nor_killed_on_load() {
    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    let old: HeartAttack = serde_json::from_str(r#"{"until":6100,"failed":false}"#).unwrap();
    assert_eq!(old.seen, 0);
    camp.colonists[0].body.heart_attack = Some(old);
    camp.colonists[1].body.heart_attack = Some(old);
    w.unloaded.insert(camp.colonists[1].id);
    camp.cardiac_pass(&mut w, 5 * WINDOW);
    assert!(w.killed.is_empty());
    assert_eq!(
        camp.colonists[0].body.heart_attack,
        Some(HeartAttack {
            seen: 5 * WINDOW,
            ..old
        })
    );
    assert_eq!(camp.colonists[1].body.heart_attack, Some(old));
}

#[test]
fn the_attack_is_tended_first_and_real_wounds_after() {
    let mut body = Body::new();
    let arm = body.find(Kind::Arm, Side::Left).unwrap();
    let leg = body.find(Kind::Leg, Side::Right).unwrap();
    body.hurt(arm, 3.0, Damage::Cut);
    body.hurt(leg, 3.0, Damage::Stab);
    body.heart_attack = Some(HeartAttack {
        until: WINDOW,
        failed: false,
        seen: 0,
    });
    assert!(choose_medicine_for(&body, MedicinePolicy::Smart, &|_| 1).is_some());

    let wounds = body.needing_tend();
    assert_eq!(wounds.len(), 3);
    assert_eq!(wounds[0].injury, CARDIAC);
    assert!(
        body.parts[wounds[0].part]
            .injuries
            .get(wounds[0].injury)
            .is_none(),
        "the marker is not an index"
    );
    assert!(
        wounds[1..]
            .iter()
            .all(|w| body.parts[w.part].injuries.get(w.injury).is_some())
    );

    let mut rng = Rng::new(1);
    body.tend(
        &mut rng,
        wounds[0].part,
        CARDIAC,
        5,
        Medicine::None,
        TendCtx::default(),
    );
    assert_eq!(body.heart_attack, None);
    assert_eq!(body.needing_tend().len(), 2);
    assert!(
        body.tend_all(&mut rng, 5, Medicine::Medicine, TendCtx::default())
            .is_some()
    );
    assert!(body.needing_tend().is_empty());
}

#[test]
fn a_healthy_body_gets_no_pick() {
    let body = Body::new();
    assert!(body.needing_tend().is_empty());
    assert_eq!(
        choose_medicine_for(&body, MedicinePolicy::Smart, &|_| 1),
        None
    );
}

#[test]
fn revival_clears_the_attack() {
    let mut body = Body::new();
    body.heart_attack = Some(HeartAttack {
        until: 1,
        failed: true,
        seen: 0,
    });
    assert_eq!(body.death(), Some(Death::Heart));
    assert!(body.needing_tend().is_empty());
    let mut serum = body.clone();
    body.revive();
    assert_eq!((body.heart_attack, body.death()), (None, None));
    serum.revive_with_serum(0.0, false, &mut Rng::new(1));
    assert_eq!((serum.heart_attack, serum.death()), (None, None));
}

#[test]
fn only_the_earlier_joined_half_of_the_adults_can_be_struck() {
    let (mut camp, w) = (camp(9), HeartWorld::default());
    camp.colonists[0].child_until = Some(1_000);
    let guilty = crate::core::prison::capture_of(
        1,
        2,
        crate::core::prison::Kind::Raider,
        None,
        true,
        false,
        Some([0, 64, 0]),
    )
    .unwrap();
    camp.colonists[1].prisoner = Some(guilty.prisoner);
    camp.colonists[2].leaving = Some(crate::core::jail::Leave {
        to: [0, 64, 0],
        escape: false,
        armed: false,
        since: 0,
    });
    camp.colonists[3].body.heart_attack = Some(HeartAttack {
        until: 500,
        failed: false,
        seen: 0,
    });
    assert_eq!(camp.cardiac_candidates(&w, 10), vec![4, 5, 6]);
    camp.colonists[8].joined = 0;
    assert_eq!(camp.cardiac_candidates(&w, 10), vec![8, 4, 5]);
    for c in &mut camp.colonists {
        c.joined = 0;
    }
    assert_eq!(
        camp.cardiac_candidates(&w, 10),
        vec![4, 5, 6],
        "legacy saves fall back to id order"
    );
}

#[test]
fn an_event_with_nobody_to_strike_is_spent_and_frees_the_scheduler() {
    let shipped = EventRegistry::shipped();
    let mut reg = EventRegistry::empty();
    reg.insert(shipped.get(ID).unwrap().clone());
    let other =
        r#"{"category":"neutral","effects":[{"type":"temperature_offset","delta_c":-5.0}]}"#;
    reg.insert(parse_event("test:other", other).unwrap());

    let (mut camp, mut w) = (camp(4), HeartWorld::default());
    for c in &mut camp.colonists {
        c.child_until = Some(100 * DAY);
    }
    camp.rt.rules.events_enabled = true;
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    let now = 10 * DAY;
    camp.trade.events.next_at = now;
    camp.trade.events.planned = Some(PlannedEvent {
        id: ID.into(),
        at: now,
        deferred: false,
    });

    camp.events_step(&mut w, now);
    assert!(camp.colonists.iter().all(|c| c.body.heart_attack.is_none()));
    assert!(camp.rt.jail.notes.is_empty());
    assert_eq!(camp.trade.events.last.get(ID), Some(&now));
    assert!(camp.trade.events.next_at > now);
    assert_eq!(
        camp.trade.events.planned.as_ref().map(|p| p.id.as_str()),
        Some("test:other")
    );

    camp.trade.events.next_at = now + SCAN;
    camp.events_step(&mut w, now + SCAN);
    assert_eq!(
        camp.trade.events.last.get("test:other"),
        Some(&(now + SCAN))
    );
}

#[test]
fn the_scheduler_respects_toggles_colonist_count_and_cooldown() {
    let mut reg = EventRegistry::empty();
    let shipped = EventRegistry::shipped();
    reg.insert(shipped.get(ID).unwrap().clone());
    let def = reg.get(ID).unwrap().clone();
    let reg = Arc::new(reg);
    let now = 10 * DAY;
    let scheduled = |n: usize, enabled: bool, threats: bool| {
        let (mut camp, mut w) = (camp(n), HeartWorld::default());
        camp.rt.rules.events_enabled = enabled;
        camp.rt.rules.events_threat_small = threats;
        camp.rt.trade.event_registry = Some(Arc::clone(&reg));
        camp.trade.events.next_at = now;
        camp.events_step(&mut w, now);
        camp
    };
    let struck = |c: &Camp| {
        c.colonists
            .iter()
            .filter(|c| c.body.heart_attack.is_some())
            .count()
    };
    assert_eq!(struck(&scheduled(4, true, true)), 1);
    assert_eq!(struck(&scheduled(4, false, true)), 0);
    assert_eq!(struck(&scheduled(4, true, false)), 0);
    assert_eq!(struck(&scheduled(3, true, true)), 0);

    let fired = scheduled(4, true, true);
    assert!(!fired.event_def_ok(&def, now + 30 * DAY - 1));
    assert!(fired.event_def_ok(&def, now + 30 * DAY));
}

#[test]
fn the_shipped_definition_is_registered_and_takes_no_amount() {
    assert_eq!(SHIPPED_EVENTS.len(), 50);
    let reg = EventRegistry::shipped();
    let def = reg.get("heart_attack").unwrap();
    assert_eq!(
        (def.weight, def.cooldown_days, def.min_colonists),
        (0.5, 30, 4)
    );
    assert!(def.letter.is_none());
    let bad = r#"{"category":"threat_small","effects":[{"type":"health","kind":"heart_attack","amount":1}]}"#;
    assert!(parse_event("test:heart", bad).is_err());
}

#[test]
fn the_message_is_translated() {
    let en: serde_json::Value = serde_json::from_str(include_str!(
        "../../../assets/foundry_settlements/lang/en_us.json"
    ))
    .unwrap();
    let de: serde_json::Value = serde_json::from_str(include_str!(
        "../../../assets/foundry_settlements/lang/de_de.json"
    ))
    .unwrap();
    for lang in [&en, &de] {
        assert!(
            lang["message.foundry_settlements.heart_attack"]
                .as_str()
                .is_some_and(|s| s.contains("%s"))
        );
    }
}

#[test]
fn a_heart_attack_does_not_hit_a_colonys_only_prisoner() {
    let (mut camp, mut w) = (camp(1), HeartWorld::default());
    assert!(camp.imprison(0, [0, 64, 4], 50));
    let _ = camp.fire_event_by_id(&mut w, 100, ID, None);
    camp.trade_tick(&mut w, 100 + SCAN);
    assert_eq!(camp.colonists[0].body.heart_attack, None);
}
