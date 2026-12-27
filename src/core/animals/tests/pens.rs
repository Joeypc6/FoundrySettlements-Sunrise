//! `animals_tests::pens` (specs/ANIMALS.md 5.6, 5.7, H3).

use super::super::corpse::keeps_corpse;
use super::super::data::AnimalDef;
use super::super::pens::{XP_ROPE, XP_SLAUGHTER, pen_of};
use super::super::{AnimalData, HerdAnimal, Marks, MasterRef, Owner, Pen, handle_of};
use crate::core::camp::{Camp, Zone, ZoneKind};
use crate::core::jobs::{Action, JobKey, Stage};
use crate::core::{BlockView, ColonistId, Counts, Creature, Face, Pos, Reason, Vec3, Work, World};
use std::collections::HashMap;

#[derive(Default)]
struct TestWorld {
    time: u64,
    creatures: Vec<Creature>,
    defs: HashMap<String, AnimalDef>,
    leashes: Vec<(ColonistId, u64, bool)>,
    restrictions: Vec<(u64, Option<(Pos, i32)>)>,
    slaughters: Vec<(ColonistId, u64)>,
    animal_data: HashMap<u64, AnimalData>,
    /// Ground below y 64.
    ground: bool,
    walks: Vec<(u64, Pos)>,
    busy: Vec<u64>,
}

impl World for TestWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn ranged_target_uuid(&self, handle: u64) -> Option<u128> {
        Some(u128::from(handle))
    }
    fn is_night(&self) -> bool {
        false
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.ground && p[1] < 64 { BlockView::Block { id: "minecraft:dirt".into(), mature: false } } else { BlockView::Air }
    }
    fn walk_animal(&mut self, handle: u64, to: Pos) {
        self.walks.push((handle, to));
    }
    fn animal_busy(&self, handle: u64) -> bool {
        self.busy.contains(&handle)
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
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
    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let r = radius as f64;
        self.creatures
            .iter()
            .filter(|c| (c.pos[0] - around[0] as f64).abs() <= r && (c.pos[2] - around[2] as f64).abs() <= r)
            .cloned()
            .collect()
    }
    fn animal_def(&self, kind: &str) -> Option<AnimalDef> {
        self.defs.get(kind).cloned()
    }
    fn animal_data(&self, handle: u64) -> Option<AnimalData> {
        self.animal_data.get(&handle).cloned()
    }
    fn leash_animal(&mut self, c: ColonistId, handle: u64, on: bool) -> Result<(), Reason> {
        self.leashes.push((c, handle, on));
        Ok(())
    }
    fn restrict_animal(&mut self, handle: u64, area: Option<(Pos, i32)>) {
        self.restrictions.push((handle, area));
    }
    fn slaughter_animal(&mut self, c: ColonistId, handle: u64) -> Result<(), Reason> {
        self.slaughters.push((c, handle));
        Ok(())
    }
}

fn pasture(id: u32, min: Pos, max: Pos) -> Zone {
    Zone { name: None, id, kind: ZoneKind::Pasture, min, max }
}

fn cow_def() -> AnimalDef {
    AnimalDef { pen: Some(true), herd: Some("cowboy".into()), ..Default::default() }
}

fn wolf_def() -> AnimalDef {
    AnimalDef { pen: Some(false), ..Default::default() }
}

fn creature(uuid: u128, kind: &str, pos: Vec3, tamed: bool, baby: bool) -> Creature {
    Creature {
        handle: handle_of(uuid),
        kind: kind.into(),
        pos,
        tamed,
        baby,
        owner: if tamed { Some(Owner::Colony(1)) } else { None },
        ..Default::default()
    }
}

fn row(uuid: u128, kind: &str, pos: Pos, pen: Option<u32>, bonded: Option<MasterRef>) -> HerdAnimal {
    HerdAnimal {
        uuid,
        kind: kind.into(),
        name: String::new(),
        pos,
        marks: Marks::default(),
        pen,
        data: AnimalData { owner: Some(Owner::Colony(1)), bonded, ..Default::default() },
        ..Default::default()
    }
}

#[test]
fn pen_assignment_kind_filter_and_restrict() {
    let mut camp = Camp::new(1, "PenCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    camp.zones.push(pasture(2, [20, 64, 0], [30, 64, 10]));
    camp.pens.insert(1, Pen { kinds: vec!["minecraft:sheep".into()], max_adults: 0 });
    camp.pens.insert(2, Pen { kinds: vec!["minecraft:cow".into()], max_adults: 0 });

    let mut w = TestWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.defs.insert("minecraft:wolf".into(), wolf_def());

    let cow = 1u128;
    let wolf = 2u128;
    camp.herd.push(row(cow, "minecraft:cow", [25, 64, 5], None, None));
    camp.herd.push(row(wolf, "minecraft:wolf", [25, 64, 5], None, None));
    camp.rt.tamed_animals = vec![
        creature(cow, "minecraft:cow", [25.5, 64.0, 5.5], true, false),
        creature(wolf, "minecraft:wolf", [25.5, 64.0, 5.5], true, false),
    ];

    super::super::pens::tick(&mut camp, &mut w, 100);

    assert_eq!(pen_of(&camp, cow), Some(2), "cow assigned to cow pen, skipping sheep-only pen 1");
    assert_eq!(pen_of(&camp, wolf), None, "non-pen wolf is not auto-assigned");
    assert_eq!(w.restrictions.len(), 1);
    assert_eq!(w.restrictions[0].0, handle_of(cow));
    assert_eq!(w.restrictions[0].1, Some(([25, 64, 5], 5)));
}

#[test]
fn rope_job_planned_staged_and_acted_for_stray_pen_animal() {
    let mut camp = Camp::new(1, "RopeCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);
    camp.zones.push(pasture(3, [0, 64, 0], [8, 64, 8]));

    let mut w = TestWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());

    let stray = 10u128;
    let inside = 11u128;
    camp.herd.push(row(stray, "minecraft:cow", [20, 64, 20], Some(3), None));
    camp.herd.push(row(inside, "minecraft:cow", [4, 64, 4], Some(3), None));
    camp.rt.tamed_animals = vec![
        creature(stray, "minecraft:cow", [20.5, 64.0, 20.5], true, false),
        creature(inside, "minecraft:cow", [4.5, 64.0, 4.5], true, false),
    ];

    let mut board = Vec::new();
    super::super::pens::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1, "only stray outside pen gets Rope job");
    let job = board.pop().unwrap();
    assert_eq!(job.key, JobKey::Rope { target: handle_of(stray), pen: 3 });

    let mut stages: Vec<Stage> = Vec::new();
    let mut reserved = Vec::new();
    super::super::pens::stage(&mut camp, 0, &job, &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert_eq!(stages.len(), 2);
    assert!(matches!(stages[0].action, Action::Leash { target } if target == handle_of(stray)));
    assert!(matches!(stages[1].action, Action::Unleash { target, pen: 3 } if target == handle_of(stray)));

    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    assert!(super::super::pens::act(&mut camp, 0, &mut w, &stages[0].action, 500).unwrap());
    assert!(!super::super::pens::act(&mut camp, 0, &mut w, &stages[1].action, 510).unwrap(), "still outside: not let go");
    assert_eq!(w.leashes.len(), 1);
    camp.rt.tamed_animals[0].pos = [4.5, 64.0, 5.5];
    assert!(super::super::pens::act(&mut camp, 0, &mut w, &stages[1].action, 520).unwrap());
    assert_eq!(w.leashes.len(), 2);
    assert!(w.leashes[0].2);
    assert!(!w.leashes[1].2);
    assert_eq!(w.restrictions.len(), 1);
    assert_eq!(w.restrictions[0].0, handle_of(stray));
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + XP_ROPE);
}

#[test]
fn auto_slaughter_marks_oldest_excess_adults_skipping_babies_bonded_and_already_marked() {
    let mut camp = Camp::new(1, "AutoSlaughterCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    camp.pens.insert(1, Pen { kinds: Vec::new(), max_adults: 2 });

    let mut w = TestWorld::default();
    w.defs.insert("minecraft:cow".into(), cow_def());

    let baby = 20u128;
    let bonded = 21u128;
    let old1 = 22u128;
    let old2 = 23u128;
    let young_adult = 24u128;

    camp.herd.push(row(baby, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.herd.push(row(bonded, "minecraft:cow", [5, 64, 5], Some(1), Some(MasterRef::Colonist(1))));
    camp.herd.push(row(old1, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.herd.push(row(old2, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.herd.push(row(young_adult, "minecraft:cow", [5, 64, 5], Some(1), None));

    camp.rt.tamed_animals = vec![
        creature(baby, "minecraft:cow", [5.0, 64.0, 5.0], true, true),
        creature(bonded, "minecraft:cow", [5.0, 64.0, 5.0], true, false),
        creature(old1, "minecraft:cow", [5.0, 64.0, 5.0], true, false),
        creature(old2, "minecraft:cow", [5.0, 64.0, 5.0], true, false),
        creature(young_adult, "minecraft:cow", [5.0, 64.0, 5.0], true, false),
    ];

    super::super::pens::tick(&mut camp, &mut w, 100);
    // 4 adults total (bonded, old1, old2, young_adult), max_adults = 2 -> excess = 2 -> old1 & old2 marked.
    assert!(!camp.herd[0].marks.slaughter, "baby never marked");
    assert!(!camp.herd[1].marks.slaughter, "bonded never marked");
    assert!(camp.herd[2].marks.slaughter, "oldest non-bonded adult marked");
    assert!(camp.herd[3].marks.slaughter, "second oldest non-bonded adult marked");
    assert!(!camp.herd[4].marks.slaughter, "newest adult kept");

    // Second tick must not mark a 3rd adult while the first 2 are still waiting for slaughter.
    super::super::pens::tick(&mut camp, &mut w, 200);
    assert!(!camp.herd[4].marks.slaughter);
}

#[test]
fn slaughter_job_planned_staged_and_acted() {
    let mut camp = Camp::new(1, "SlaughterCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].passions.set(Work::Ranch, crate::core::passions::Passion::Interested);

    let mut w = TestWorld::default();
    let cow = 30u128;
    let mut r = row(cow, "minecraft:cow", [4, 64, 4], None, None);
    r.marks.slaughter = true;
    camp.herd.push(r);
    camp.rt.tamed_animals = vec![creature(cow, "minecraft:cow", [4.5, 64.0, 4.5], true, false)];

    let mut board = Vec::new();
    super::super::pens::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].key, JobKey::Slaughter { target: handle_of(cow) });

    let mut stages = Vec::new();
    let mut reserved = Vec::new();
    super::super::pens::stage(&mut camp, 0, &board[0], &w, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert_eq!(stages.len(), 1);
    assert!(matches!(stages[0].action, Action::SlaughterAnimal { target } if target == handle_of(cow)));

    let xp_before = camp.colonists[0].xp.0[Work::Ranch.index()];
    assert!(super::super::pens::act(&mut camp, 0, &mut w, &stages[0].action, 900).unwrap());
    assert_eq!(w.slaughters.len(), 1);
    assert_eq!(w.slaughters[0].1, handle_of(cow));
    assert_eq!(camp.colonists[0].xp.0[Work::Ranch.index()], xp_before + XP_SLAUGHTER);
    assert!(!camp.herd[0].marks.slaughter);
}

#[test]
fn hunting_skips_tamed_and_penned_animals_and_corpse_depends_on_butcher_table() {
    let mut camp = Camp::new(1, "HuntCamp", [0, 64, 0]);
    camp.colony_id = 1;
    let w = TestWorld::default();

    let wild_pig = 40u128;
    let stray_penned_cow = 41u128;
    let tamed_pig = 42u128;

    camp.herd.push(row(stray_penned_cow, "minecraft:cow", [15, 64, 0], Some(1), None));
    camp.rt.wild = vec![
        creature(wild_pig, "minecraft:pig", [10.0, 64.0, 0.0], false, false),
        creature(stray_penned_cow, "minecraft:cow", [15.0, 64.0, 0.0], false, false),
        creature(tamed_pig, "minecraft:pig", [12.0, 64.0, 0.0], true, false),
    ];

    let mut board = Vec::new();
    camp.plan_chores(&w, &mut board);
    let hunts: Vec<u64> = board
        .iter()
        .filter_map(|j| match j.key {
            JobKey::Hunt { target } => Some(target),
            _ => None,
        })
        .collect();
    assert_eq!(hunts, vec![handle_of(wild_pig)], "only truly wild non-penned game is hunted");

    assert!(!keeps_corpse(&camp, true), "hunt without butcher table keeps vanilla drops");
    camp.rt.butcher_tables.push([2, 64, 2]);
    assert!(keeps_corpse(&camp, true), "hunt with butcher table leaves corpse for butchering");
}

#[test]
fn wild_list_follows_the_revenge_rule_and_skips_tamed_and_offers_hunt_for_calm_game_only() {
    use super::super::ui_tab::wild_animals;
    let creature = |handle, kind: &str, hostile, tamed| Creature {
        handle,
        kind: kind.into(),
        pos: [1.0, 64.0, 1.0],
        hostile,
        can_breed: false,
        woolly: false,
        tamed,
        downed: false,
        corpse: false,
        baby: false,
        owner: None,
        calm: false,
        mad: false,
        carrying_loot: false,
        prey: None,
    };
    let mut camp = Camp::new(7, "Test", [0, 64, 0]);
    let mut w = TestWorld::default();
    let def = AnimalDef { wildness: Some(0.9), revenge_tame: Some(0.5), ..Default::default() };
    for kind in ["minecraft:cow", "minecraft:zombie"] {
        w.defs.insert(kind.into(), def.clone());
    }
    w.creatures = vec![creature(1, "minecraft:cow", false, false), creature(2, "minecraft:cow", false, true), creature(3, "minecraft:zombie", true, false)];
    camp.rt.animal_rules.tame_revenge_percent = 50;
    let list = wild_animals(&camp, &w);
    assert_eq!(list.iter().map(|a| (a.uuid, a.huntable, a.revenge)).collect::<Vec<_>>(), [(1, true, 0.25), (3, false, 0.25)]);
}

#[test]
fn a_players_slaughter_order_is_a_colony_job_while_the_animal_stays_theirs() {
    use super::super::herd::SlaughterOrder;
    let mut camp = Camp::new(1, "Orders", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp.recruit(100, "Ada", 0).expect("room");
    let cow = 30u128;
    let handle = handle_of(cow);
    let mut w = TestWorld::default();
    w.animal_data.insert(handle, AnimalData { owner: Some(Owner::Player(1)), ..Default::default() });
    camp.rt.tamed_animals = vec![creature(cow, "minecraft:cow", [4.5, 64.0, 4.5], true, false)];

    let mut board = Vec::new();
    super::super::pens::plan(&camp, &w, &mut board);
    assert!(board.is_empty(), "no order, no job");

    camp.player_slaughter.push(SlaughterOrder { uuid: cow, owner: 1 });
    super::super::pens::plan(&camp, &w, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].key, JobKey::Slaughter { target: handle });
    super::super::pens::tick(&mut camp, &mut w, 100);
    assert_eq!(camp.player_slaughter.len(), 1);
    assert!(camp.herd.is_empty(), "a player's animal never joins the herd");

    let action = Action::SlaughterAnimal { target: handle };
    super::super::pens::act(&mut camp, 0, &mut w, &action, 100).unwrap();
    assert_eq!(w.slaughters.len(), 1);
    assert!(camp.player_slaughter.is_empty());
    assert!(super::super::pens::act(&mut camp, 0, &mut w, &action, 101).is_err(), "no order left");
    assert_eq!(w.slaughters.len(), 1);
}

#[test]
fn a_slaughter_order_lapses_when_the_owner_changes_or_the_animal_dies() {
    use super::super::herd::SlaughterOrder;
    let mut camp = Camp::new(1, "Orders", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp.recruit(100, "Ada", 0).expect("room");
    let (given, dead, away) = (30u128, 31u128, 32u128);
    camp.player_slaughter = [given, dead, away].map(|uuid| SlaughterOrder { uuid, owner: 1 }).to_vec();
    let mut w = TestWorld::default();
    w.animal_data.insert(handle_of(given), AnimalData { owner: Some(Owner::Colony(1)), ..Default::default() });
    camp.rt.tamed_animals = vec![creature(given, "minecraft:cow", [4.5, 64.0, 4.5], true, false)];
    camp.rt.dead_animals = vec![creature(dead, "minecraft:cow", [5.5, 64.0, 4.5], true, false)];

    let mut board = Vec::new();
    super::super::pens::plan(&camp, &w, &mut board);
    assert!(board.is_empty());
    let action = Action::SlaughterAnimal { target: handle_of(given) };
    assert!(super::super::pens::act(&mut camp, 0, &mut w, &action, 100).is_err());
    assert!(w.slaughters.is_empty());
    super::super::pens::tick(&mut camp, &mut w, 100);
    assert_eq!(camp.player_slaughter, vec![SlaughterOrder { uuid: away, owner: 1 }], "an unloaded animal keeps its order");
}

#[test]
fn slaughter_orders_save_and_old_saves_load_without_them() {
    use super::super::herd::SlaughterOrder;
    let mut camp = Camp::new(1, "Save", [0, 64, 0]);
    let old = serde_json::to_value(&camp).unwrap();
    assert!(old.get("player_slaughter").is_none());
    assert!(serde_json::from_value::<Camp>(old).unwrap().player_slaughter.is_empty());
    camp.player_slaughter.push(SlaughterOrder { uuid: 5, owner: 1 });
    let back: Camp = serde_json::from_value(serde_json::to_value(&camp).unwrap()).unwrap();
    assert_eq!(back.player_slaughter, camp.player_slaughter);
}

#[test]
fn a_fairy_is_never_slaughtered_by_saved_marks_auto_marks_or_orders() {
    use super::super::data::OwnTaming;
    use super::super::herd::SlaughterOrder;
    let fairy_def = AnimalDef { own_taming: Some(OwnTaming::default()), corpse: Some(false), ..Default::default() };
    let mut camp = Camp::new(1, "Fairies", [0, 64, 0]);
    camp.colony_id = 1;
    camp.rt.animal_rules.animals = true;
    camp.recruit(100, "Ada", 0).expect("room");
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    camp.pens.insert(1, Pen { kinds: Vec::new(), max_adults: 1 });
    let mut w = TestWorld::default();
    w.defs.insert("fairies:fairy".into(), fairy_def);
    w.defs.insert("minecraft:cow".into(), cow_def());

    // A saved mark without the saved flag, one with it, and a player's order on a third.
    let (old, flagged, ordered, cow) = (50u128, 51u128, 52u128, 53u128);
    for uuid in [old, flagged] {
        let mut marked = row(uuid, "fairies:fairy", [5, 64, 5], Some(1), None);
        marked.marks.slaughter = true;
        marked.data.never_butcher = uuid == flagged;
        camp.herd.push(marked);
    }
    camp.herd.push(row(cow, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.player_slaughter.push(SlaughterOrder { uuid: ordered, owner: 1 });
    w.animal_data.insert(handle_of(ordered), AnimalData { owner: Some(Owner::Player(1)), ..Default::default() });
    camp.rt.tamed_animals = [old, flagged, ordered]
        .map(|uuid| creature(uuid, "fairies:fairy", [5.0, 64.0, 5.0], true, false))
        .into_iter()
        .chain([creature(cow, "minecraft:cow", [5.0, 64.0, 5.0], true, false)])
        .collect();

    let mut board = Vec::new();
    super::super::pens::plan(&camp, &w, &mut board);
    assert!(!board.iter().any(|j| matches!(j.key, JobKey::Slaughter { .. })), "{board:?}");
    for uuid in [old, flagged, ordered] {
        let action = Action::SlaughterAnimal { target: handle_of(uuid) };
        assert!(super::super::pens::act(&mut camp, 0, &mut w, &action, 100).is_err(), "{uuid}");
    }
    assert!(w.slaughters.is_empty());

    super::super::pens::tick(&mut camp, &mut w, 100);
    assert!(!camp.herd[0].marks.slaughter && !camp.herd[1].marks.slaughter, "saved marks are taken back");
    assert!(camp.herd[2].marks.slaughter, "control: the auto-mark passes over the older fairies and takes the cow");
    assert!(camp.player_slaughter.is_empty(), "the order on a fairy is dropped");
    let action = Action::SlaughterAnimal { target: handle_of(cow) };
    super::super::pens::act(&mut camp, 0, &mut w, &action, 120).unwrap();
    assert_eq!(w.slaughters.len(), 1);
}

#[test]
fn grass_columns_count_each_grazeable_column_once() {
    let z = pasture(1, [0, 64, 0], [3, 65, 0]);
    let foliage = |p: Pos| p == [0, 64, 0] || p == [0, 65, 0] || p == [3, 63, 0];
    let ground = |p: Pos| p == [0, 63, 0] || p == [1, 63, 0];
    assert_eq!(super::super::pens::grass_columns(&z, foliage, ground), 2);
}

#[test]
fn an_animal_keeps_to_its_allowed_area_unless_busy_ordered_or_starving() {
    use crate::core::areas::Target;
    let mut camp = Camp::new(1, "AreaCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    let mut w = TestWorld { ground: true, ..Default::default() };
    w.defs.insert("minecraft:cow".into(), cow_def());
    w.defs.insert("minecraft:wolf".into(), AnimalDef { hunger: Some(1.0), ..wolf_def() });
    let (cow, wolf) = (1u128, 2u128);
    camp.herd.push(row(cow, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.herd.push(row(wolf, "minecraft:wolf", [25, 64, 25], None, None));
    camp.rt.tamed_animals = vec![
        creature(cow, "minecraft:cow", [5.5, 64.0, 5.5], true, false),
        creature(wolf, "minecraft:wolf", [25.5, 64.0, 25.5], true, false),
    ];
    let area = camp.area_add(Some("Paddock")).unwrap();
    assert!(camp.area_assign_animal(wolf, Some(area)).is_err(), "nothing painted yet");
    camp.area_paint(Target::Area(area), [20, 60, 20], [30, 70, 30], false).unwrap();
    for uuid in [cow, wolf] {
        camp.area_assign_animal(uuid, Some(area)).unwrap();
    }
    assert!(camp.area_assign_animal(99, Some(area)).is_err());

    super::super::pens::tick(&mut camp, &mut w, 100);
    assert_eq!(pen_of(&camp, cow), None, "the area takes the pen's place");
    let (_, to) = *w.walks.iter().find(|(h, _)| *h == handle_of(cow)).expect("the stray walks back in");
    assert!(camp.areas.get(area).unwrap().contains(to));
    let (_, held) = *w.restrictions.iter().find(|(h, _)| *h == handle_of(wolf)).unwrap();
    let (centre, radius) = held.expect("held inside");
    assert!(centre[0] - radius >= 20 && centre[0] + radius <= 30 && centre[2] - radius >= 20 && centre[2] + radius <= 30);
    assert!(!super::super::pens::may_feed(std::slice::from_ref(&camp), Some(wolf), [25, 64, 25], [5, 64, 5]));

    (w.walks, w.restrictions, w.busy) = (Vec::new(), Vec::new(), vec![handle_of(cow)]);
    super::super::pens::tick(&mut camp, &mut w, 200);
    assert!(w.walks.is_empty(), "one on a lead is left alone");

    // Starving with nothing to eat inside: it may leave.
    w.busy.clear();
    w.animal_data.insert(handle_of(wolf), AnimalData { owner: Some(Owner::Colony(1)), food: 0.0, ..Default::default() });
    w.restrictions.clear();
    super::super::pens::tick(&mut camp, &mut w, 300);
    w.restrictions.retain(|(h, _)| *h == handle_of(wolf));
    assert_eq!(w.restrictions, vec![(handle_of(wolf), None)]);
    assert!(super::super::pens::area_of(&camp, wolf).is_none() && camp.herd[1].area == Some(area));

    // Freed of the area, it is let go once.
    w.animal_data.clear();
    super::super::pens::tick(&mut camp, &mut w, 400);
    camp.area_assign_animal(wolf, None).unwrap();
    for (now, want) in [(500, vec![(handle_of(wolf), None)]), (600, vec![])] {
        w.restrictions.clear();
        super::super::pens::tick(&mut camp, &mut w, now);
        w.restrictions.retain(|(h, _)| *h == handle_of(wolf));
        assert_eq!(w.restrictions, want);
    }
    camp.herd[0].data.order = super::super::Order::Follow;
    assert!(super::super::pens::area_of(&camp, cow).is_none(), "an order goes first");
}

#[test]
fn a_stray_is_sent_far_enough_into_its_area_to_end_up_inside() {
    use crate::core::areas::Target;
    let mut camp = Camp::new(1, "AreaCamp", [0, 64, 0]);
    camp.colony_id = 1;
    let mut w = TestWorld { ground: true, ..Default::default() };
    w.defs.insert("minecraft:cow".into(), cow_def());
    let cow = 1u128;
    let area = camp.area_add(Some("Paddock")).unwrap();
    camp.area_paint(Target::Area(area), [20, 60, 20], [30, 70, 30], false).unwrap();
    camp.herd.push(row(cow, "minecraft:cow", [25, 64, 19], None, None));
    camp.area_assign_animal(cow, Some(area)).unwrap();
    // The walk ends one block short of its goal, on the side the animal comes from.
    for (at, side) in [([25, 64, 19], [0, -1]), ([25, 64, 5], [0, -1]), ([31, 64, 25], [1, 0]), ([19, 64, 19], [-1, 0]), ([19, 64, 19], [0, -1])] {
        w.walks.clear();
        camp.rt.tamed_animals = vec![creature(cow, "minecraft:cow", at.map(|v| f64::from(v) + 0.5), true, false)];
        super::super::pens::tick(&mut camp, &mut w, 100);
        let [(_, to)] = w.walks[..] else { panic!("one walk from {at:?}: {:?}", w.walks) };
        let stop = [to[0] + side[0], to[1], to[2] + side[1]];
        assert!(camp.areas.get(area).unwrap().contains(stop), "from {at:?} to {to:?} it stops at {stop:?}, outside");
    }

    // One block wide: the nearest cell is the best there is.
    let lane = camp.area_add(Some("Lane")).unwrap();
    camp.area_paint(Target::Area(lane), [50, 60, 50], [50, 70, 60], false).unwrap();
    camp.area_assign_animal(cow, Some(lane)).unwrap();
    camp.rt.tamed_animals = vec![creature(cow, "minecraft:cow", [45.5, 64.0, 55.5], true, false)];
    w.walks.clear();
    super::super::pens::tick(&mut camp, &mut w, 200);
    assert!(matches!(w.walks[..], [(_, to)] if camp.areas.get(lane).unwrap().contains(to)));
}

#[test]
fn an_area_without_blocks_leaves_the_animal_its_pen() {
    let mut camp = Camp::new(1, "AreaCamp", [0, 64, 0]);
    camp.colony_id = 1;
    camp.zones.push(pasture(1, [0, 64, 0], [10, 64, 10]));
    let mut w = TestWorld { ground: true, ..Default::default() };
    w.defs.insert("minecraft:cow".into(), cow_def());
    let cow = 1u128;
    camp.herd.push(row(cow, "minecraft:cow", [5, 64, 5], Some(1), None));
    camp.rt.tamed_animals = vec![creature(cow, "minecraft:cow", [5.5, 64.0, 5.5], true, false)];
    camp.herd[0].area = Some(camp.area_add(None).unwrap());
    super::super::pens::tick(&mut camp, &mut w, 100);
    assert_eq!(pen_of(&camp, cow), Some(1));
    assert!(matches!(w.restrictions[..], [(h, Some(_))] if h == handle_of(cow)));
}
