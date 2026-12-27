use super::activity::{compass_key, hut_at, stuck_secs};
use super::build;
use super::ids::{Act, Id};
use super::paper::{Row, Tone};
use super::paper_tests::{english, id_of_click};
use super::registry::{self, Window};
use super::view::{Body, View};
use crate::core::camp::{Camp, DirectOrder, Task, TaskKind};
use crate::core::jobs::{Action, JobKey, Stage};
use crate::core::prison;
use crate::core::screens::{Click, Live, Screen};
use crate::core::{Line, Work, blueprint};
use crate::line;

fn german() -> impl Fn(&str) -> Option<String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/foundry_settlements/lang/de_de.json");
    let map: std::collections::HashMap<String, String> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    move |k| map.get(k).cloned()
}

fn fixture() -> (Camp, Live) {
    let mut camp = Camp::new(1, "Oakridge", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    camp.rt.last_tick = Some(1000);
    let order = camp.place_order(blueprint::hut(Work::Farm, 1), [20, 64, 20], 0, None, &[], None).unwrap();
    camp.finish_order(order, 1);
    let farm_station = camp.workplaces[0].station;

    let mut add = |uuid: u128, name: &str| camp.recruit(uuid, name, 0).unwrap();
    let zed = add(10, "Zed");
    let ada = add(11, "Ada");
    let bram = add(12, "Bram");
    let cora = add(13, "Cora");
    let dave = add(14, "Dave");
    let eve = add(15, "Eve");
    let finn = add(16, "Finn");
    let gina = add(17, "Gina");
    let _captive = camp.add_prisoner(99, "Prisoner Pete", prison::Kind::Raider, [5, 64, 5], 0);

    fn set(camp: &mut Camp, id: crate::core::ColonistId) -> &mut crate::core::camp::Colonist {
        camp.colonists.iter_mut().find(|c| c.id == id).unwrap()
    }
    set(&mut camp, ada).status = line!("job.foundry_settlements.harvest", "Harvest");
    set(&mut camp, bram).asleep = true;
    set(&mut camp, bram).status = line!("status.foundry_settlements.sleeping", "Sleeping");
    set(&mut camp, cora).status = line!("job.foundry_settlements.dig", "Dig %s", "10 64 -40");
    set(&mut camp, cora).task = Some(Task::new(
        TaskKind::Job(JobKey::Dig { pos: [10, 64, -40] }),
        vec![Stage { at: [10, 64, -40], action: Action::Break { pos: [10, 64, -40], tool: None }, dwell: 0, colony_chest: false, optional: false }],
        Vec::new(),
        760,
    ));
    set(&mut camp, dave).status = line!("status.foundry_settlements.eating", "Eating");
    set(&mut camp, eve).status = line!("status.foundry_settlements.fleeing", "Fleeing the %s", "zombie");
    set(&mut camp, finn).status = Line::default();
    camp.rt.downed.push(finn);
    set(&mut camp, gina).status = Line::default();
    set(&mut camp, gina).order = Some(DirectOrder::MoveTo([30, 64, 0]));
    set(&mut camp, zed).status = line!("status.foundry_settlements.idle", "Idle");

    let live = Live {
        viewer_pos: Some([0, 64, 0]),
        positions: vec![
            (ada, [40, 64, 0]),
            (bram, farm_station),
            (cora, [0, 64, -30]),
            (dave, [0, 64, 0]),
            (eve, [-20, 64, 20]),
            (finn, [-30, 64, 0]),
            (gina, [30, 64, 30]),
        ],
        ..Default::default()
    };
    (camp, live)
}

#[test]
fn activity_tab_lists_colonists_in_order_with_activity_where_stuck_and_click() {
    let (camp, live) = fixture();
    let tr = english();
    let (view, targets) = build::view(&camp, Screen::Activity, camp.owner, &live, 0).expect("activity window");
    let encoded = view.encode();
    assert_eq!(View::decode(&encoded).as_ref(), Some(&view));
    let Body::Activity(page) = &view.body else { panic!("expected Body::Activity") };

    assert_eq!(page.title.render(&tr), "Oakridge - Activity");
    assert_eq!(page.sub.render(&tr), "8 colonists, 5 active, 1 stuck");
    // A card per colonist, two to a row; the place is in the tooltip.
    assert_eq!(page.rows.len(), 4);
    let rendered: Vec<(String, String, Tone)> = page
        .rows
        .iter()
        .flat_map(|r| if let Row::Tiles(tiles) = r { tiles.iter() } else { panic!("unexpected row {r:?}") })
        .map(|t| {
            assert!(t.act);
            let (name, doing, tip) = (t.label.render(&tr), t.value.render(&tr), t.tip.as_ref().expect("where").render(&tr));
            let place = tip.strip_prefix(&format!("{doing}\n")).unwrap_or_else(|| panic!("{tip}")).to_owned();
            // Who works is in ink, who rests is muted.
            (format!("{name}: {doing}"), place, if t.tone == Tone::Ink { Tone::Muted } else { t.tone })
        })
        .collect();
    assert_eq!(rendered.len(), 8, "prisoners are excluded");

    assert_eq!(rendered[0], ("Ada: Harvest".into(), "at 40, 64, 0 (E)".into(), Tone::Muted));
    assert_eq!(rendered[1], ("Bram: Sleeping".into(), "in Farmer hut".into(), Tone::Muted));
    assert_eq!(rendered[2], ("Cora: Dig 10 64 -40".into(), "at 0, 64, -30 (N) (stuck 12 s)".into(), Tone::Bad));
    assert_eq!(rendered[3], ("Dave: Eating".into(), "in Town Hall".into(), Tone::Muted));
    assert_eq!(rendered[4], ("Eve: Fleeing the zombie".into(), "at -20, 64, 20 (SW)".into(), Tone::Bad));
    assert_eq!(rendered[5], ("Finn: Downed".into(), "at -30, 64, 0 (W)".into(), Tone::Bad));
    assert_eq!(rendered[6], ("Gina: Drafted".into(), "at 30, 64, 30 (SE)".into(), Tone::Muted));
    assert_eq!(rendered[7], ("Zed: Idle".into(), "unloaded".into(), Tone::Off));

    let ada_id = camp.colonists.iter().find(|c| c.name == "Ada").unwrap().id;
    let zed_id = camp.colonists.iter().find(|c| c.name == "Zed").unwrap().id;
    for (who, row, cell) in [(ada_id, 0, 0), (zed_id, 3, 1)] {
        let click = Click::Open(Screen::Colonist(who));
        let id = id_of_click(&targets, Act::SheetRow, &click).unwrap();
        assert_eq!(id, Id::new(Act::Cell, row * super::paper::MAX_OPTIONS as u16 + cell));
        assert_eq!(build::resolve(&targets, id), Some(click));
    }
    assert_eq!(build::resolve(&targets, Id::new(Act::Back, 0)), Some(Click::Open(Screen::Camp)));
}

#[test]
fn activity_tab_keys_exist_in_english_and_german() {
    let (camp, live) = fixture();
    let (view, _) = build::view(&camp, Screen::Activity, camp.owner, &live, 0).expect("activity window");
    let Body::Activity(page) = &view.body else { panic!("expected Body::Activity") };
    let mut keys = Vec::new();
    page.title.keys(&mut keys);
    page.sub.keys(&mut keys);
    for row in &page.rows {
        row.keys(&mut keys);
    }
    let en = english();
    let de = german();
    for k in &keys {
        assert!(en(k).is_some(), "missing en_us key {k}");
        assert!(de(k).is_some(), "missing de_de key {k}");
    }
    assert_eq!(de("ui.foundry_settlements.tab_activity").as_deref(), Some("Aktivität"));
    assert_eq!(en("ui.foundry_settlements.tab_activity").as_deref(), Some("Activity"));
}

#[test]
fn activity_tab_is_registered_on_colony_strip() {
    assert!(registry::tabs(Window::Colony).iter().any(|t| t.id == "foundry:colony/activity"));
}

#[test]
fn compass_covers_all_eight_directions_and_same_spot() {
    let o = [0, 64, 0];
    assert_eq!(compass_key(o, [0, 64, 0]), None);
    assert_eq!(compass_key(o, [0, 64, -10]), Some("ui.foundry_settlements.dir_n"));
    assert_eq!(compass_key(o, [10, 64, -10]), Some("ui.foundry_settlements.dir_ne"));
    assert_eq!(compass_key(o, [10, 64, 0]), Some("ui.foundry_settlements.dir_e"));
    assert_eq!(compass_key(o, [10, 64, 10]), Some("ui.foundry_settlements.dir_se"));
    assert_eq!(compass_key(o, [0, 64, 10]), Some("ui.foundry_settlements.dir_s"));
    assert_eq!(compass_key(o, [-10, 64, 10]), Some("ui.foundry_settlements.dir_sw"));
    assert_eq!(compass_key(o, [-10, 64, 0]), Some("ui.foundry_settlements.dir_w"));
    assert_eq!(compass_key(o, [-10, 64, -10]), Some("ui.foundry_settlements.dir_nw"));
}

#[test]
fn empty_colony_shows_empty_row_and_hut_and_stuck_helpers_behave() {
    let camp = Camp::new(1, "Quiet", [0, 64, 0]);
    let (view, _) = build::view(&camp, Screen::Activity, camp.owner, &Live::default(), 0).expect("activity window");
    let Body::Activity(page) = &view.body else { panic!("expected Body::Activity") };
    let tr = english();
    assert_eq!(page.rows.len(), 1);
    match &page.rows[0] {
        Row::Empty { title, hint, .. } => {
            assert_eq!(title.render(&tr), "No colonists yet");
            assert_eq!(hint.render(&tr), "Colonists you take in are listed here.");
        }
        other => panic!("expected an empty state, got {other:?}"),
    }
    assert!(hut_at(&camp, [50, 64, 50]).is_none());
    let mut c = crate::core::camp::Camp::new(1, "T", [0, 64, 0]);
    c.rt.last_tick = Some(200);
    let id = c.recruit(1, "Bob", 0).unwrap();
    assert_eq!(stuck_secs(&c, &c.colonists[0]), None);
    let _ = id;
}

#[test]
fn activity_tab_shows_only_recorded_completions_and_old_saves_load() {
    use crate::core::chronicle::{Made, Recent, Visit};
    let (mut camp, live) = fixture();
    let mut old = serde_json::to_value(&camp).unwrap();
    assert!(old.get("recent").is_none());
    old.as_object_mut().unwrap().remove("recent");
    assert!(serde_json::from_value::<Camp>(old).unwrap().recent.is_empty());

    camp.recent = Recent {
        made: Some(Made { by: "Ada".into(), item: "minecraft:iron_pickaxe".into(), pos: [40, 64, 0], station: Some("minecraft:smithing_table".into()) }),
        visit: None,
        ..Default::default()
    };
    let loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(loaded.recent, camp.recent);
    let tr = english();
    // What stands below the colonists' cards.
    let rows = |camp: &Camp| {
        let (view, _) = build::view(camp, Screen::Activity, camp.owner, &live, 0).expect("activity window");
        let Body::Activity(page) = view.body else { panic!("expected Body::Activity") };
        page.rows
            .iter()
            .filter_map(|r| match r {
                Row::Tiles(_) => None,
                Row::Header(t) => Some(t.render(&tr)),
                Row::Choice { title, sub, options, .. } if options.is_empty() => Some(format!("{} | {}", title.render(&tr), sub.render(&tr))),
                other => panic!("unexpected row {other:?}"),
            })
            .collect::<Vec<_>>()
    };
    let shown = rows(&camp);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0], "Last completed");
    assert!(shown[1].starts_with("Ada made ") && shown[1].ends_with("at 40, 64, 0 (E)"), "{}", shown[1]);

    camp.recent.visit = Some(Visit { doctor: "Bram".into(), patient: "Cora".into(), pos: [0, 64, 0] });
    assert_eq!(rows(&camp)[2], "Bram treated Cora | in Town Hall");

    camp.recent.switched = Some(crate::core::benefits::Switch { by: "Dave".into(), work: Work::Farm, item: "minecraft:glass".into(), pos: [0, 64, 0] });
    let shown = rows(&camp);
    assert!(shown[3].starts_with("Dave ") && shown[3].contains("Farmer") && shown[3].ends_with("in Town Hall"), "{}", shown[3]);
    let loaded: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(loaded.recent, camp.recent);
    let mut older = serde_json::to_value(&camp).unwrap();
    older["recent"].as_object_mut().unwrap().remove("switched");
    assert!(serde_json::from_value::<Camp>(older).unwrap().recent.switched.is_none());
}
