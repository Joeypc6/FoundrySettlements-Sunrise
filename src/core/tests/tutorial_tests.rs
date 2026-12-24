//! The tutorial (#667): chapter loading, every condition, progress, the tab and the shipped chapters.

use super::*;
use crate::core::Face;
use crate::core::blueprint::Blueprint;
use crate::core::camp::{BuildOrder, Machine, Workplace};
use crate::core::construction::Kind;
use crate::core::screens::{Click, Live};
use crate::core::ui::registry;
use crate::core::ui::tutorial::{self as tab, Pressed, TutorialLive};
use crate::core::world_file::WorldFile;
use std::sync::Arc;

fn chapter(order: u32, requires: Option<&str>, steps: &str) -> String {
    let requires = requires.map_or(String::new(), |m| format!(r#""requires_mod":"{m}","#));
    format!(r#"{{"order":{order},"title_key":"t",{requires}"steps":[{steps}]}}"#)
}

fn step(id: &str, done_when: &str) -> String {
    format!(
        r#"{{"id":"{id}","title_key":"{id}.title","text_key":"{id}.text","done_when":{done_when}}}"#
    )
}

fn book(files: &[(&str, String)]) -> Book {
    let (book, errors) = Book::load(
        files
            .iter()
            .map(|(id, json)| ((*id).to_owned(), json.clone()))
            .collect(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    book
}

fn two_chapters() -> Book {
    let first = [
        step("hall", r#"{"type":"town_hall"}"#),
        step("ok", r#"{"type":"confirmed"}"#),
    ]
    .join(",");
    let second = step("people", r#"{"type":"colonists","n":1}"#);
    book(&[
        ("a:second", chapter(20, None, &second)),
        ("a:first", chapter(10, None, &first)),
    ])
}

#[test]
fn chapters_load_in_reading_order() {
    let book = two_chapters();
    let ids: Vec<&str> = book.chapters.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["a:first", "a:second"]);
    let keys: Vec<String> = book
        .steps(&Mods::new())
        .iter()
        .map(|e| e.key.clone())
        .collect();
    assert_eq!(keys, ["a:first/hall", "a:first/ok", "a:second/people"]);
}

#[test]
fn a_bad_file_is_reported_and_the_rest_load() {
    let good = chapter(1, None, &step("a", r#"{"type":"town_hall"}"#));
    let bad = [
        ("json", "{".to_owned()),
        (
            "condition",
            chapter(2, None, &step("a", r#"{"type":"flying"}"#)),
        ),
        (
            "field",
            chapter(2, None, &step("a", r#"{"type":"colonists","n":1,"m":2}"#)),
        ),
        (
            "work",
            chapter(
                2,
                None,
                &step("a", r#"{"type":"workers","work":"juggler","n":1}"#),
            ),
        ),
        (
            "zone",
            chapter(
                2,
                None,
                &step("a", r#"{"type":"zones","kind":"moon","n":1}"#),
            ),
        ),
        (
            "order",
            chapter(
                2,
                None,
                &step("a", r#"{"type":"orders","kind":"paint","n":1}"#),
            ),
        ),
        (
            "topic",
            chapter(2, None, &step("a", r#"{"type":"topic","id":"none/such"}"#)),
        ),
        (
            "tab",
            chapter(
                2,
                None,
                &step("a", r#"{"type":"opened","tab":"foundry:none"}"#),
            ),
        ),
        (
            "stock",
            chapter(2, None, &step("a", r#"{"type":"stock","items":[],"n":1}"#)),
        ),
        (
            "any",
            chapter(2, None, &step("a", r#"{"type":"any","of":[]}"#)),
        ),
        (
            "twice",
            chapter(
                2,
                None,
                &[
                    step("a", r#"{"type":"town_hall"}"#),
                    step("a", r#"{"type":"town_hall"}"#),
                ]
                .join(","),
            ),
        ),
        ("empty", chapter(2, None, "")),
    ];
    for (name, json) in bad {
        let (book, errors) = Book::load(vec![
            ("good".to_owned(), good.clone()),
            (name.to_owned(), json),
        ]);
        assert_eq!(book.chapters.len(), 1, "{name}");
        assert_eq!(errors.len(), 1, "{name}: {errors:?}");
        assert!(errors[0].starts_with(name), "{errors:?}");
    }
}

#[test]
fn a_missing_mod_hides_its_chapter_and_step() {
    let gated = step("jade", r#"{"type":"confirmed"}"#)
        .replace(r#""done_when""#, r#""requires_mod":"jade","done_when""#);
    let open = [step("plain", r#"{"type":"confirmed"}"#), gated].join(",");
    let book = book(&[
        (
            "a:mods",
            chapter(
                1,
                Some("carryon"),
                &step("carry", r#"{"type":"confirmed"}"#),
            ),
        ),
        ("a:open", chapter(2, None, &open)),
    ]);
    assert_eq!(
        book.required_mods().into_iter().collect::<Vec<_>>(),
        ["carryon", "jade"]
    );
    let keys = |mods: &Mods| {
        book.steps(mods)
            .iter()
            .map(|e| e.key.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&Mods::new()), ["a:open/plain"]);
    assert_eq!(book.visible(&Mods::new()).len(), 1);
    let both: Mods = ["carryon".to_owned(), "jade".to_owned()].into();
    assert_eq!(keys(&both), ["a:mods/carry", "a:open/plain", "a:open/jade"]);
}

fn colony() -> Camp {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(10, "Ann", 0).unwrap();
    camp.recruit(11, "Bo", 0).unwrap();
    camp
}

fn holds(facts: &Facts, json: &str) -> bool {
    let condition: Condition = serde_json::from_str(json).unwrap();
    facts.met(&condition, "c/s", &Progress::default())
}

fn check(camp: &Camp, json: &str) -> bool {
    holds(
        &Facts {
            camp: Some(camp),
            ..Default::default()
        },
        json,
    )
}

/// The condition is false for `before` and true once `change` happened.
fn turns_true(json: &str, change: impl FnOnce(&mut Camp)) {
    let mut camp = colony();
    assert!(!check(&camp, json), "true too early: {json}");
    change(&mut camp);
    assert!(check(&camp, json), "still false: {json}");
}

fn hut(work: Work, tier: u8) -> Workplace {
    Workplace {
        id: 1,
        work,
        tier,
        origin: [4, 64, 4],
        rot: 0,
        station: [4, 64, 4],
        upgrading: None,
        style: None,
        building: String::new(),
    }
}

#[test]
fn colony_conditions_follow_the_colony() {
    turns_true(r#"{"type":"town_hall"}"#, |c| c.hall = Some([0, 64, 0]));
    turns_true(r#"{"type":"colonists","n":3}"#, |c| {
        c.recruit(12, "Cy", 0).unwrap();
    });
    turns_true(r#"{"type":"buildings","building":"cook","n":1}"#, |c| {
        c.workplaces.push(hut(Work::Cook, 1))
    });
    turns_true(r#"{"type":"building_level","level":2}"#, |c| {
        c.workplaces.push(hut(Work::Farm, 2))
    });
    turns_true(
        r#"{"type":"building_level","building":"farm","level":2}"#,
        |c| c.workplaces.push(hut(Work::Farm, 2)),
    );
    turns_true(r#"{"type":"workers","n":1}"#, |c| {
        c.colonists[0].hired = Some(Work::Cook)
    });
    turns_true(r#"{"type":"workers","work":"cook","n":1}"#, |c| {
        c.colonists[0].hired = Some(Work::Cook)
    });
    turns_true(r#"{"type":"beds","n":2}"#, |c| {
        c.rt.home_beds = vec![[1, 64, 0], [2, 64, 0]]
    });
    turns_true(r#"{"type":"zones","kind":"stockpile","n":1}"#, |c| {
        c.add_zone(ZoneKind::Stockpile, [0, 64, 0], [1, 64, 1])
            .unwrap();
    });
    turns_true(r#"{"type":"drafted","n":1}"#, |c| {
        c.colonists[1].drafted = true
    });
    turns_true(r#"{"type":"mood","at_least":60}"#, |c| {
        c.colonists.iter_mut().for_each(|c| c.mood = 60)
    });
    turns_true(r#"{"type":"power_generation","eu":32}"#, |c| {
        c.rt.power.generation_eu = 32
    });
    turns_true(r#"{"type":"power_demand","eu":8}"#, |c| {
        c.rt.power.demand_eu = 8
    });
    turns_true(r#"{"type":"raids","n":1}"#, |c| {
        c.raids.history.push(Default::default())
    });
    turns_true(r#"{"type":"animals","n":1}"#, |c| {
        c.herd.push(Default::default())
    });
    turns_true(r#"{"type":"prisoners","n":1}"#, |c| {
        c.colonists[0].prisoner = Some(crate::core::prison::Prisoner {
            id: 1,
            kind: crate::core::prison::Kind::Raider,
            resistance: 1.0,
            order: crate::core::prison::Order::ReduceResistance,
            mood: 0,
            food: 1.0,
            cot: [0, 64, 0],
            break_in: 100.0,
            since_talk: 0,
            faction: None,
            guilty_until: 0,
            was_colonist: false,
            factionless: false,
            was_turned_captive: false,
        });
    });
    turns_true(r#"{"type":"machines","n":1}"#, |c| {
        c.machines.push(Machine {
            id: 1,
            at: [3, 64, 3],
            input: "minecraft:iron_ore".into(),
            input_face: Face::Up,
            output: "minecraft:iron_ingot".into(),
            output_face: Face::Down,
            tool: None,
            authorized: true,
        });
    });
    turns_true(r#"{"type":"orders","kind":"repair","n":1}"#, |c| {
        c.orders.push(BuildOrder {
            id: 1,
            blueprint: Blueprint {
                name: "test".into(),
                parts: Vec::new(),
                style: None,
                graves: Vec::new(),
                volume: None,
            },
            origin: [0, 64, 0],
            rot: 0,
            staging: None,
            urgent: false,
            done: false,
            clear: false,
            builders: Vec::new(),
            reserve: None,
            stage: Default::default(),
            kind: Kind::Repair,
            priority: 0,
            claimed_by: None,
            claimed_hut: None,
            ghosts: false,
            clear_total: 0,
            fill_total: 0,
        });
    });
    let topic = crate::core::research_tree::tree().nodes[0].id.clone();
    let id = topic.clone();
    turns_true(&format!(r#"{{"type":"topic","id":"{id}"}}"#), move |c| {
        c.research.done.insert(topic);
    });
    turns_true(r#"{"type":"researched","n":1}"#, |c| {
        c.research.done.insert("x".into());
    });
    turns_true(r#"{"type":"researching"}"#, |c| {
        c.research.queue.push("x".into())
    });
    turns_true(
        r#"{"type":"any","of":[{"type":"town_hall"},{"type":"raids","n":1}]}"#,
        |c| c.hall = Some([0, 64, 0]),
    );
}

#[test]
fn all_needs_every_part() {
    let json = r#"{"type":"all","of":[{"type":"town_hall"},{"type":"drafted","n":1}]}"#;
    let mut camp = colony();
    camp.hall = Some([0, 64, 0]);
    assert!(!check(&camp, json));
    camp.colonists[0].drafted = true;
    assert!(check(&camp, json));
}

#[test]
fn stock_and_gear_come_from_the_facts() {
    let camp = colony();
    let stock: Counts = [
        ("minecraft:bread".to_owned(), 3),
        ("minecraft:apple".to_owned(), 2),
        ("minecraft:stone".to_owned(), 9),
    ]
    .into_iter()
    .collect();
    let facts = Facts {
        camp: Some(&camp),
        stock,
        armed: 1,
        armoured: 2,
    };
    assert!(holds(
        &facts,
        r#"{"type":"stock","items":["minecraft:bread","minecraft:apple"],"n":5}"#
    ));
    assert!(!holds(
        &facts,
        r#"{"type":"stock","items":["minecraft:bread"],"n":4}"#
    ));
    assert!(holds(&facts, r#"{"type":"meals","n":5}"#));
    assert!(
        !holds(&facts, r#"{"type":"meals","n":6}"#),
        "stone is no meal"
    );
    assert!(holds(&facts, r#"{"type":"armed","n":1}"#));
    assert!(!holds(&facts, r#"{"type":"armed","n":2}"#));
    assert!(holds(&facts, r#"{"type":"armoured","n":2}"#));
    assert!(!holds(&facts, r#"{"type":"armoured","n":3}"#));
}

#[test]
fn what_a_player_did_ticks_without_a_colony() {
    let facts = Facts::default();
    let mut progress = Progress::default();
    let conditions = [
        (
            r#"{"type":"did","action":"open_build"}"#,
            Deed::Did(Action::OpenBuild),
        ),
        (
            r#"{"type":"opened","tab":"foundry:colony/tutorial"}"#,
            Deed::Tab(tab::ID),
        ),
        (
            r#"{"type":"read_guide","page":"food"}"#,
            Deed::Guide("food"),
        ),
    ];
    for (json, deed) in conditions {
        let condition: Condition = serde_json::from_str(json).unwrap();
        assert!(!facts.met(&condition, "c/s", &progress), "{json}");
        assert!(progress.note(deed));
        assert!(!progress.note(deed), "noted twice");
        assert!(facts.met(&condition, "c/s", &progress), "{json}");
    }
    assert!(
        !holds(&facts, r#"{"type":"town_hall"}"#),
        "no colony, nothing about it holds"
    );
}

#[test]
fn steps_already_true_tick_at_once() {
    let book = two_chapters();
    let steps = book.steps(&Mods::new());
    let mut camp = colony();
    camp.hall = Some([0, 64, 0]);
    let facts = Facts {
        camp: Some(&camp),
        ..Default::default()
    };
    let mut progress = Progress::default();
    assert!(progress.evaluate(&steps, &facts));
    assert_eq!(
        progress.done.iter().map(String::as_str).collect::<Vec<_>>(),
        ["a:first/hall", "a:second/people"]
    );
    assert_eq!(progress.shown(&steps), Some(1), "the open step is next");
    assert!(
        !progress.evaluate(&steps, &facts),
        "nothing new the second time"
    );
}

#[test]
fn done_button_ticks_only_a_confirmation_step() {
    let book = two_chapters();
    let steps = book.steps(&Mods::new());
    let facts = Facts::default();
    let mut progress = Progress::default();
    progress.confirm(&steps);
    assert!(
        !progress.evaluate(&steps, &facts),
        "the first step is not a confirmation"
    );
    progress.skip(&steps);
    progress.confirm(&steps);
    assert!(progress.evaluate(&steps, &facts));
    assert!(progress.done.contains("a:first/ok"));
}

#[test]
fn skip_back_and_resume() {
    let book = two_chapters();
    let steps = book.steps(&Mods::new());
    let mut progress = Progress::default();
    progress.skip(&steps);
    assert_eq!(progress.shown(&steps), Some(1));
    assert!(progress.skipped.contains("a:first/hall"));
    progress.back(&steps);
    assert_eq!(
        progress.shown(&steps),
        Some(0),
        "a skipped step can be turned back to"
    );
    progress.skip_chapter(&steps);
    assert_eq!(progress.shown(&steps), Some(2));
    progress.open_chapter(&steps, "a:first");
    assert_eq!(progress.shown(&steps), Some(0));
    progress.stopped = true;
    let mut camp = colony();
    camp.hall = Some([0, 64, 0]);
    let facts = Facts {
        camp: Some(&camp),
        ..Default::default()
    };
    assert!(
        !progress.evaluate(&steps, &facts),
        "a stopped tutorial checks nothing"
    );
    progress.resume();
    assert!(
        progress.evaluate(&steps, &facts),
        "a skipped step that holds is still ticked"
    );
    assert!(progress.done.contains("a:first/hall") && !progress.skipped.contains("a:first/hall"));
    progress.restart();
    assert!(progress.done.is_empty() && progress.skipped.is_empty() && progress.following);
}

#[test]
fn two_players_keep_their_own_place() {
    let book = two_chapters();
    let mods = Mods::new();
    let (mut ann, mut bo) = (Progress::default(), Progress::default());
    assert_eq!(
        tab::press(&mut ann, &book, &mods, tab::SKIP, 0),
        Pressed::Changed
    );
    assert_eq!(
        tab::press(&mut bo, &book, &mods, tab::STOP, 0),
        Pressed::Changed
    );
    assert!(ann.skipped.contains("a:first/hall") && !ann.stopped);
    assert!(bo.skipped.is_empty() && bo.stopped);
}

#[test]
fn a_press_on_an_old_window_changes_nothing() {
    let book = two_chapters();
    let mods = Mods::new();
    let mut progress = Progress::default();
    assert_eq!(
        tab::press(&mut progress, &book, &mods, tab::SKIP, 1),
        Pressed::Nothing
    );
    assert_eq!(
        tab::press(&mut progress, &book, &mods, tab::CHAPTER, 9),
        Pressed::Nothing
    );
    assert_eq!(
        tab::press(&mut progress, &book, &mods, 200, 0),
        Pressed::Nothing
    );
    assert_eq!(progress, Progress::default());
    assert_eq!(
        tab::press(&mut progress, &book, &mods, tab::STOP, 0),
        Pressed::Changed
    );
    assert_eq!(
        tab::press(&mut progress, &book, &mods, tab::SKIP, 0),
        Pressed::Nothing,
        "stopped"
    );
    assert_eq!(
        tab::press(&mut progress, &book, &mods, tab::RESUME, 0),
        Pressed::Changed
    );
    assert!(!progress.stopped);
}

#[test]
fn progress_is_saved_and_an_old_world_file_loads() {
    let old: WorldFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(old.tutorial.is_empty());
    let mut progress = Progress::default();
    progress.note(Deed::Guide("food"));
    progress.done.insert("a:first/hall".into());
    progress.skipped.insert("a:first/ok".into());
    progress.focus = Some("a:first/ok".into());
    progress.following = true;
    let mut file = WorldFile::default();
    file.tutorial
        .insert("00000000000000000000000000000001".into(), progress.clone());
    let back: WorldFile = serde_json::from_str(&serde_json::to_string(&file).unwrap()).unwrap();
    assert_eq!(back.tutorial.values().next(), Some(&progress));
}

#[test]
fn a_player_without_a_colony_sees_only_the_tutorial_tab_with_its_buttons() {
    let book = Arc::new(two_chapters());
    let live = Live {
        tutorial: Some(TutorialLive {
            book,
            mods: Mods::new(),
            progress: Progress::default(),
        }),
        ..Default::default()
    };
    let (view, targets) = tab::campless_view(5, &live, 0).unwrap();
    assert_eq!(view.hidden_tabs, !(1u32 << registry::slot(&tab::TAB)));
    let codes: Vec<(u16, u32)> = targets
        .rows
        .iter()
        .filter_map(|c| {
            if let Click::Custom { code, arg, .. } = c {
                Some((*code, *arg))
            } else {
                None
            }
        })
        .collect();
    assert!(codes.contains(&(tab::SKIP, 0)), "{codes:?}");
    assert!(codes.contains(&(tab::STOP, 0)), "{codes:?}");
    assert!(codes.contains(&(tab::CHAPTER, 1)), "{codes:?}");
    assert!(
        !codes.iter().any(|c| c.0 == tab::DONE || c.0 == tab::BACK),
        "{codes:?}"
    );
}

pub(crate) const SHIPPED: [(&str, &str); 10] = [
    (
        "foundry_settlements:first_steps",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/first_steps.json"),
    ),
    (
        "foundry_settlements:food_beds_stock",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/food_beds_stock.json"),
    ),
    (
        "foundry_settlements:jobs",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/jobs.json"),
    ),
    (
        "foundry_settlements:building",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/building.json"),
    ),
    (
        "foundry_settlements:research",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/research.json"),
    ),
    (
        "foundry_settlements:health_mood",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/health_mood.json"),
    ),
    (
        "foundry_settlements:defence",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/defence.json"),
    ),
    (
        "foundry_settlements:materials_power",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/materials_power.json"),
    ),
    (
        "foundry_settlements:wider_world",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/wider_world.json"),
    ),
    (
        "foundry_settlements:other_mods",
        include_str!("../../../data/foundry_settlements/foundry_tutorial/other_mods.json"),
    ),
];

#[test]
fn shipped_chapters_load_and_have_text_in_every_language() {
    let (book, errors) = Book::load(
        SHIPPED
            .iter()
            .map(|(id, json)| ((*id).to_owned(), (*json).to_owned()))
            .collect(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(book.chapters[0].id, "foundry_settlements:first_steps");
    let languages = [
        include_str!("../../../assets/foundry_settlements/lang/en_us.json"),
        include_str!("../../../assets/foundry_settlements/lang/de_de.json"),
        include_str!("../../../assets/foundry_settlements/lang/ar_sa.json"),
        include_str!("../../../assets/foundry_settlements/lang/tr_tr.json"),
    ];
    for text in languages {
        let map: serde_json::Value = serde_json::from_str(text).unwrap();
        for chapter in &book.chapters {
            let steps = chapter
                .steps
                .iter()
                .flat_map(|s| [&s.title_key, &s.text_key]);
            for key in std::iter::once(&chapter.title_key).chain(steps) {
                assert!(map[key].is_string(), "{key}");
            }
        }
    }
}
