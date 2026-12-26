//! `animals_tests::butcher` (specs/ANIMALS.md 3.3, 5.4).

use super::super::butcher::{self, BUTCHER_TICKS, BUTCHER_XP, CARRY_LIFT_TICKS, efficiency, is_axe_id, yield_for};
use super::super::corpse::{self, Stage as CorpseStage};
use super::super::{AnimalData, BUTCHER_TABLE, CorpseState};
use crate::core::camp::{Camp, Task, TaskKind};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct ButcherWorld {
    time: u64,
    blocks: HashMap<Pos, String>,
    colonists: HashMap<ColonistId, Vec3>,
    animal_data: HashMap<u64, AnimalData>,
    containers: HashMap<Pos, Counts>,
    carries: Vec<(ColonistId, u64, Option<Pos>)>,
    butchered: Vec<(ColonistId, u64, Pos, f32)>,
}

impl World for ButcherWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        self.colonists.get(&c).copied()
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None => BlockView::Air,
        }
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.get(&p).cloned()
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::new()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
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
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn carry_animal(&mut self, c: ColonistId, handle: u64, to: Option<Pos>) -> Result<(), Reason> {
        self.carries.push((c, handle, to));
        Ok(())
    }
    fn butcher_animal(&mut self, c: ColonistId, handle: u64, table: Pos, factor: f32) -> Result<(), Reason> {
        self.butchered.push((c, handle, table, factor));
        Ok(())
    }
}

fn dead_creature(handle: u64, kind: &str, pos: Vec3) -> Creature {
    Creature {
        handle,
        kind: kind.to_owned(),
        pos,
        hostile: false,
        can_breed: false,
        woolly: false,
        tamed: false,
        downed: false,
        corpse: true,
        baby: false,
        owner: None,
        calm: false,
        mad: false,
        carrying_loot: false,
        prey: None,
    }
}

fn camp_with_cook(level: i64) -> (Camp, ColonistId) {
    let mut camp = Camp::new(1, "TestCamp", [0, 64, 0]);
    camp.enlist(1, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Cook, crate::core::passions::Passion::Interested);
    camp.colonists[0].set_skill(Work::Cook, level);
    let id = camp.colonists[0].id;
    (camp, id)
}

#[test]
fn efficiency_matches_spec_formula_and_stage_yield() {
    assert!((efficiency(0) - 0.75).abs() < 1e-6);
    assert!((efficiency(5) - 1.00).abs() < 1e-6);
    assert!((efficiency(10) - 1.25).abs() < 1e-6);

    assert!((yield_for(5, CorpseStage::Fresh) - 1.00).abs() < 1e-6);
    assert!((yield_for(5, CorpseStage::Rotting) - 0.50).abs() < 1e-6);
    assert_eq!(yield_for(5, CorpseStage::Dessicated), 0.0);
    assert_eq!(yield_for(5, CorpseStage::Gone), 0.0);
    assert!((corpse::yield_factor(CorpseStage::Fresh) - 1.0).abs() < 1e-6);
}

#[test]
fn axe_id_helper_matches_vanilla_and_modded_axes() {
    assert!(is_axe_id("minecraft:iron_axe"));
    assert!(is_axe_id("minecraft:netherite_axe"));
    assert!(is_axe_id("othermod:bronze_axe"));
    assert!(is_axe_id("othermod:axe"));
    assert!(!is_axe_id("minecraft:iron_pickaxe"));
    assert!(!is_axe_id("minecraft:iron_sword"));
}

#[test]
fn plan_queues_fresh_and_rotting_corpses_to_nearest_table_and_skips_dessicated() {
    let (mut camp, _) = camp_with_cook(5);
    let near_table = [2, 64, 0];
    let far_table = [12, 64, 0];
    camp.rt.butcher_tables = vec![far_table, near_table];
    camp.rt.dead_animals = vec![
        dead_creature(10, "minecraft:pig", [1.0, 64.0, 0.0]),
        dead_creature(11, "minecraft:cow", [3.0, 64.0, 0.0]),
        dead_creature(12, "minecraft:sheep", [4.0, 64.0, 0.0]),
    ];

    let mut w = ButcherWorld::default();
    w.animal_data.insert(10, AnimalData { corpse: Some(CorpseState { died: 0, rot: 0.2, last: 0, burnt: false, ..CorpseState::default() }), ..Default::default() });
    w.animal_data.insert(11, AnimalData { corpse: Some(CorpseState { died: 0, rot: 1.5, last: 0, burnt: false, ..CorpseState::default() }), ..Default::default() });
    w.animal_data.insert(12, AnimalData { corpse: Some(CorpseState { died: 0, rot: 2.3, last: 0, burnt: false, ..CorpseState::default() }), ..Default::default() });

    let mut board = Vec::new();
    butcher::plan(&camp, &w, &mut board);

    assert_eq!(board.len(), 2, "dessicated corpse must not be queued");
    assert!(matches!(board[0].key, JobKey::Butcher { target: 10, table } if table == near_table));
    assert!(matches!(board[1].key, JobKey::Butcher { target: 11, table } if table == near_table));
    assert_eq!(board[0].key.work(), Work::Cook);
}

#[test]
fn plan_emits_nothing_without_table_or_when_disabled() {
    let (mut camp, _) = camp_with_cook(5);
    camp.rt.dead_animals = vec![dead_creature(10, "minecraft:pig", [1.0, 64.0, 0.0])];
    let w = ButcherWorld::default();

    let mut board = Vec::new();
    butcher::plan(&camp, &w, &mut board);
    assert!(board.is_empty(), "no butcher table -> no butcher job");

    camp.rt.butcher_tables = vec![[2, 64, 0]];
    camp.rt.animal_rules.corpses = false;
    butcher::plan(&camp, &w, &mut board);
    assert!(board.is_empty(), "animal_corpses off -> no butcher job");
}

#[test]
fn stage_and_act_carry_then_butcher_at_table_and_award_cook_xp() {
    let (mut camp, cook) = camp_with_cook(5);
    let table = [4, 64, 0];
    let body_pos = [1, 64, 0];
    camp.rt.butcher_tables = vec![table];
    camp.rt.dead_animals = vec![dead_creature(42, "minecraft:cow", [1.5, 64.0, 0.5])];

    let mut w = ButcherWorld::default();
    w.blocks.insert(table, BUTCHER_TABLE.to_owned());
    w.blocks.insert([3, 63, 0], "minecraft:stone".to_owned());
    w.colonists.insert(cook, [3.5, 64.0, 0.5]);

    let job = Job {
        key: JobKey::Butcher { target: 42, table },
        at: body_pos,
        urgent: false,
        detail: Detail::Butcher { kind: "minecraft:cow".into(), table },
    };

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    butcher::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).expect("stage");
    assert_eq!(stages.len(), 3);
    assert_eq!(stages[0].at, body_pos);
    assert_eq!(stages[0].dwell, CARRY_LIFT_TICKS);
    assert_eq!(stages[1].at, table);
    assert_eq!(stages[2].at, table);
    assert_eq!(stages[2].dwell, BUTCHER_TICKS);

    // Stage 1: lift corpse.
    assert_eq!(butcher::act(&mut camp, 0, &mut w, &stages[0].action, 100), Ok(true));
    assert_eq!(camp.rt.carried_animal.get(&42), Some(&cook));
    assert_eq!(w.carries.last(), Some(&(cook, 42, None)));

    // Stage 2: set down at table.
    assert_eq!(butcher::act(&mut camp, 0, &mut w, &stages[1].action, 120), Ok(true));
    assert!(!camp.rt.carried_animal.contains_key(&42));
    assert_eq!(w.carries.last(), Some(&(cook, 42, Some(table))));

    // Stage 3: butcher at table -> efficiency(5) = 1.0, Cook XP gained.
    let xp_before = camp.colonists[0].xp.0[Work::Cook.index()];
    assert_eq!(butcher::act(&mut camp, 0, &mut w, &stages[2].action, 300), Ok(true));
    assert_eq!(w.butchered, vec![(cook, 42, table, 1.0)]);
    assert_eq!(camp.colonists[0].xp.0[Work::Cook.index()], xp_before + BUTCHER_XP);
}

#[test]
fn carry_follow_tracks_active_carrier_and_sets_down_on_abort() {
    let (mut camp, cook) = camp_with_cook(3);
    let table = [6, 64, 0];
    let mut w = ButcherWorld::default();
    w.colonists.insert(cook, [2.5, 64.0, 0.5]);

    camp.rt.carried_animal.insert(77, cook);
    camp.colonists[0].task = Some(Task::new(
        TaskKind::Job(JobKey::Butcher { target: 77, table }),
        vec![
            Stage::new(table, Action::CarryAnimal { target: 77, to: table }),
            Stage::timed(table, Action::ButcherAnimal { target: 77, table }, BUTCHER_TICKS),
        ],
        Vec::new(),
        10,
    ));

    // Active carry ticks teleport the animal with the carrier.
    butcher::carry_follow(&mut camp, &mut w);
    assert_eq!(camp.rt.carried_animal.get(&77), Some(&cook));
    assert_eq!(w.carries, vec![(cook, 77, None)]);

    // Dropping the job sets the animal down at the carrier's current cell and clears carried_animal.
    camp.abort(0);
    butcher::carry_follow(&mut camp, &mut w);
    assert!(!camp.rt.carried_animal.contains_key(&77));
    assert_eq!(w.carries.last(), Some(&(cook, 77, Some([2, 64, 0]))));
}

#[test]
fn stage_refuses_missing_table_or_body_carried_by_another() {
    let (mut camp, _cook0) = camp_with_cook(2);
    camp.enlist(2, "Bram", 0);
    let cook1 = camp.colonists[1].id;
    let table = [4, 64, 0];
    let w = ButcherWorld::default();

    let job = Job {
        key: JobKey::Butcher { target: 99, table },
        at: [1, 64, 0],
        urgent: false,
        detail: Detail::Butcher { kind: "minecraft:pig".into(), table },
    };

    // Missing table -> NoStation.
    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    assert_eq!(butcher::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved), Err(Reason::NoStation));

    // Table present, but corpse carried by another colonist -> Refused.
    camp.rt.butcher_tables = vec![table];
    camp.rt.carried_animal.insert(99, cook1);
    assert!(matches!(
        butcher::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved),
        Err(Reason::Refused(_))
    ));
}

#[test]
fn bills_allow_by_switch_and_meat_limit() {
    let mut bills = butcher::Bills::default();
    assert!(bills.allows(10_000), "no limit butchers everything");
    bills.meat_limit = 64;
    assert!(bills.allows(63));
    assert!(!bills.allows(64), "at the limit corpses wait");
    bills.on = false;
    assert!(!bills.allows(0), "a switched-off bill butchers nothing");
}

#[test]
fn the_limit_steps_clamp_and_zero_means_no_limit() {
    let mut bills = butcher::Bills::default();
    bills.step_limit(false);
    assert_eq!(bills.meat_limit, 0);
    bills.step_limit(true);
    assert_eq!(bills.meat_limit, butcher::MEAT_STEP);
    for _ in 0..100 {
        bills.step_limit(true);
    }
    assert_eq!(bills.meat_limit, butcher::MAX_MEAT_LIMIT);
    for _ in 0..100 {
        bills.step_limit(false);
    }
    assert_eq!(bills.meat_limit, 0);
}

#[test]
fn plan_queues_nothing_while_the_bill_is_off() {
    let (mut camp, _) = camp_with_cook(5);
    camp.rt.butcher_tables = vec![[2, 64, 0]];
    camp.rt.dead_animals = vec![dead_creature(10, "minecraft:pig", [1.0, 64.0, 0.0])];
    let w = ButcherWorld::default();
    let mut board = Vec::new();
    butcher::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    camp.butcher_bills.on = false;
    board.clear();
    butcher::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
}

#[test]
fn the_window_clicks_toggle_and_step_the_bills_and_the_bills_save() {
    use crate::core::screens::{self, Click, Live, Screen};
    use crate::core::ui::{build, view::Body};
    let (mut camp, _) = camp_with_cook(5);
    let owner = camp.owner;
    let (view, targets) = build::view(&camp, Screen::Butcher([2, 64, 0]), owner, &Live::default(), 0).unwrap();
    assert!(matches!(view.body, Body::Bench(_)));
    assert!(targets.offers(&Click::ButcherBill { limit: false }));
    assert!(targets.offers(&Click::ButcherBill { limit: true }));
    assert_eq!(screens::apply(&mut camp, Screen::Butcher([2, 64, 0]), &Click::ButcherBill { limit: false }, false), Some(Screen::Butcher([2, 64, 0])));
    assert!(!camp.butcher_bills.on);
    screens::apply(&mut camp, Screen::Butcher([2, 64, 0]), &Click::ButcherBill { limit: true }, false);
    assert_eq!(camp.butcher_bills.meat_limit, butcher::MEAT_STEP);
    screens::apply(&mut camp, Screen::Butcher([2, 64, 0]), &Click::ButcherBill { limit: true }, true);
    assert_eq!(camp.butcher_bills.meat_limit, 0);
    camp.butcher_bills.meat_limit = 96;
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.butcher_bills, camp.butcher_bills);
}


#[test]
fn stock_bills_work_independently_and_old_saves_load() {
    let mut bills: butcher::Bills = serde_json::from_str(r#"{"on":false,"meat_limit":0}"#).unwrap();
    assert!(!bills.needs(0, 0, 0));
    bills.hides_on = true;
    assert!(bills.needs(0, 31, 32));
    assert!(!bills.needs(0, 32, 32));
    bills.bones_on = true;
    assert!(bills.needs(0, 32, 31));
    assert!(!bills.needs(0, 32, 32));
}

#[test]
fn a_table_shows_only_its_own_corpses_and_workers() {
    let (mut camp, _) = camp_with_cook(5);
    camp.enlist(2, "Bram", 0);
    let (near, far) = ([2, 64, 0], [20, 64, 0]);
    camp.rt.butcher_tables = vec![near, far];
    camp.rt.dead_animals = vec![
        dead_creature(10, "minecraft:pig", [1.0, 64.0, 0.0]),
        dead_creature(11, "minecraft:cow", [3.0, 64.0, 0.0]),
        dead_creature(12, "minecraft:sheep", [19.0, 64.0, 0.0]),
    ];
    assert_eq!((butcher::corpses_at(&camp, near), butcher::corpses_at(&camp, far)), (2, 1));
    assert_eq!(butcher::workers_at(&camp, near).count(), 0);

    // A claimed corpse follows its job's table wherever it lies.
    camp.colonists[1].task = Some(Task::new(TaskKind::Job(JobKey::Butcher { target: 11, table: far }), Vec::new(), Vec::new(), 0));
    assert_eq!((butcher::corpses_at(&camp, near), butcher::corpses_at(&camp, far)), (1, 2));
    assert_eq!(butcher::workers_at(&camp, near).count(), 0);
    assert_eq!(butcher::workers_at(&camp, far).map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Bram"]);
}

#[test]
fn a_table_not_yet_scanned_still_counts_its_nearest_corpses() {
    let (mut camp, _) = camp_with_cook(5);
    camp.rt.butcher_tables = vec![[20, 64, 0]];
    camp.rt.dead_animals = vec![dead_creature(10, "minecraft:pig", [1.0, 64.0, 0.0])];
    assert_eq!(butcher::corpses_at(&camp, [2, 64, 0]), 1);
}

#[test]
fn the_table_asks_for_a_butcher_only_when_nobody_has_cooking_work_on() {
    use crate::core::screens::{Live, Screen};
    use crate::core::ui::{build, paper::{Row, Tone}, view::{Body, Txt}};
    let (mut camp, _) = camp_with_cook(5);
    camp.colonists[0].hired = None;
    let owner = camp.owner;
    let rows = |camp: &Camp| {
        let (view, _) = build::view(camp, Screen::Butcher([2, 64, 0]), owner, &Live::default(), 0).unwrap();
        let Body::Bench(page) = view.body else { panic!("a paper page") };
        page.rows
    };
    let idle = Row::text(Txt::key("ui.foundry_settlements.butcher_idle"), Tone::Muted);
    let nobody = |rows: &[Row]| rows.iter().any(|r| matches!(r, Row::Choice { title, tone: Tone::Bad, .. } if *title == Txt::key("ui.foundry_settlements.butcher_hint_worker")));
    let seen = rows(&camp);
    assert!(seen.contains(&idle) && !nobody(&seen), "anyone with cooking work on butchers");
    for c in &mut camp.colonists {
        c.priorities.set(Work::Cook, 0);
    }
    let seen = rows(&camp);
    assert!(nobody(&seen) && !seen.contains(&idle));
}

#[test]
fn the_window_lists_the_stock_near_the_table_and_the_idle_butcher() {
    use crate::core::screens::{Live, Screen};
    use crate::core::ui::{build, paper::Row, paper_tests::en, view::{Body, Txt}};
    let (mut camp, _) = camp_with_cook(5);
    let table = [2, 64, 0];
    let mut w = ButcherWorld::default();
    camp.rt.stockpiles = vec![[4, 64, 0], [60, 64, 0]];
    w.containers.insert([4, 64, 0], Counts::from([("minecraft:beef".into(), 3), ("minecraft:leather".into(), 2), ("minecraft:dirt".into(), 9)]));
    w.containers.insert([60, 64, 0], Counts::from([("minecraft:porkchop".into(), 5)]));
    let nearby = crate::core::ui::butcher::nearby_stock(&camp, &w, table);
    assert_eq!(nearby, Counts::from([("minecraft:beef".into(), 3), ("minecraft:leather".into(), 2)]), "far chests and other items are left out");

    let live = Live { nearby_stock: nearby, ..Default::default() };
    let (view, _) = build::view(&camp, Screen::Butcher(table), camp.owner, &live, 0).unwrap();
    let Body::Bench(page) = view.body else { panic!("a paper page") };
    let Some(Row::Tiles(stock)) = page.rows.last() else { panic!("{:?}", page.rows) };
    let stock: Vec<_> = stock.iter().map(|t| (t.icon.as_str(), t.value.clone())).collect();
    assert_eq!(stock, [("minecraft:beef", Txt::lit("3")), ("minecraft:leather", Txt::lit("2"))]);
    let c = &camp.colonists[0];
    let skill = format!("skill {}", c.skill(Work::Cook));
    let idle = |r: &Row| matches!(r, Row::Choice { title, sub, .. } if *title == Txt::lit(c.name.clone()) && en(sub).starts_with("Cook - ") && en(sub).ends_with(&skill));
    assert!(page.rows.iter().any(idle), "the assigned cook shows while idle: {:?}", page.rows);
}

#[test]
fn a_changed_limit_is_there_when_the_window_is_opened_again() {
    use crate::core::screens::{self, Click, Live, Screen};
    use crate::core::ui::{build, view::Body};
    let (mut camp, _) = camp_with_cook(5);
    let table = [2, 64, 0];
    let rows = |camp: &Camp| {
        let (view, _) = build::view(camp, Screen::Butcher(table), camp.owner, &Live::default(), 0).unwrap();
        let Body::Bench(page) = view.body else { panic!("a paper page") };
        page.rows
    };
    let before = rows(&camp);
    screens::apply(&mut camp, Screen::Butcher(table), &Click::ButcherBill { limit: true }, false);
    let after = rows(&camp);
    assert_ne!(before, after);
    let reopened: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(reopened.butcher_bills.meat_limit, butcher::MEAT_STEP);
    assert_eq!(
        crate::core::ui::butcher::bills_report(&reopened),
        crate::line!("message.foundry_settlements.debug_bills", "Butcher bills: meat %s limit %s, hides %s target %s, bones %s target %s.", 1, 32, 0, 32, 0, 32)
    );
    assert_eq!(rows(&camp), after, "closing changes nothing");
}

#[test]
fn a_player_without_hut_rights_cannot_change_a_bill() {
    use crate::core::permissions::Rank;
    use crate::core::screens::{Click, Screen};
    use crate::engine::{screens::run_click, state::State};
    const FRIEND: u128 = 77;
    let (mut camp, _) = camp_with_cook(5);
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    let key = (camp.owner, camp.name.clone());
    let (screen, owner) = (Screen::Butcher(camp.center), camp.owner);
    let mut state = State::default();
    state.camps.push(camp);
    for click in [Click::ButcherBill { limit: true }, Click::ButcherStockBill { bones: false, limit: false }] {
        let before = state.camps[0].butcher_bills.clone();
        run_click(&mut state, FRIEND, &key, screen, &click, false, &|_: &str, _: &str, _: u8| None);
        assert_eq!(state.camps[0].butcher_bills, before, "a Friend looks, but does not manage");
        run_click(&mut state, owner, &key, screen, &click, false, &|_: &str, _: &str, _: u8| None);
        assert_ne!(state.camps[0].butcher_bills, before);
    }
}
