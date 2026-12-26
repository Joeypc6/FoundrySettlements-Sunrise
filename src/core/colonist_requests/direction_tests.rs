use super::book::Outcome;
use super::def::{parse, Registry};
use super::direction::{self, directions};
use super::run::{self, RequestError};
use super::ui::AskClick;
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::event_registry::{
    parse_event, pick_weighted_scaled, EventDifficulty, EventSettings,
};
use crate::core::people::Trait;
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen};
use crate::core::traders::DAY;
use crate::core::ui::paper_tests::{row_of, texts_of, tips_of};
use crate::core::ui::{build, view::Body};
use crate::core::Work;

const OWNER: u128 = 0xA11CE;
const FRIEND: u128 = 0xF41E7D;

fn camp() -> Camp {
    let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
    for (i, name) in ["Ada", "Bram", "Cora", "Dov"].iter().enumerate() {
        camp.recruit(100 + i as u128, name, 0);
    }
    camp.colonists.iter_mut().for_each(|c| c.plain_story());
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp
}

fn lang() -> (serde_json::Value, serde_json::Value) {
    let read = |n: &str| {
        serde_json::from_str(
            &std::fs::read_to_string(format!(
                "{}/assets/foundry_settlements/lang/{n}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap()
    };
    (read("en_us"), read("de_de"))
}

fn ready(camp: &Camp, reg: &Registry, now: u64) -> Vec<String> {
    run::eligible(camp, reg, now)
        .iter()
        .map(|d| d.short_id().to_owned())
        .filter(|id| id.starts_with("direction_"))
        .collect()
}

fn sad(camp: &Camp, now: u64) -> Vec<String> {
    camp.colonists
        .iter()
        .filter(|c| c.thoughts.total(now, &c.traits) < 0)
        .map(|c| c.name.clone())
        .collect()
}

fn make_guard(camp: &mut Camp, at: usize) {
    camp.colonists[at].hired = Some(Work::Guard);
}

#[test]
fn there_are_five_directions_each_with_texts_a_gain_and_a_price() {
    let defs = directions();
    assert_eq!(
        defs.keys().map(String::as_str).collect::<Vec<_>>(),
        ["craft", "defence", "farming", "knowledge", "trade"]
    );
    let (en, de) = lang();
    for (id, def) in defs {
        for key in [&def.name_key, &def.advantage_key, &def.cost_key] {
            assert!(
                en.get(key).is_some() && de.get(key).is_some(),
                "{id} needs lang key {key}"
            );
        }
        assert_eq!(def.days, 6, "the answers' texts say 6 days ({id})");
        let better = def
            .work_pct
            .values()
            .chain(
                def.event_pct
                    .iter()
                    .filter(|(k, _)| k.as_str() == "good")
                    .map(|(_, v)| v),
            )
            .chain([&def.research_pct])
            .any(|p| *p > 100)
            || !def.boost.is_empty();
        let worse = def
            .work_pct
            .values()
            .chain(def.event_pct.values())
            .chain([&def.research_pct])
            .any(|p| *p < 100)
            || def
                .event_pct
                .iter()
                .any(|(k, p)| k.starts_with("threat") && *p > 100);
        assert!(better && worse, "{id} needs one advantage and one cost");
    }
    for thought in direction::THOUGHTS {
        assert!(
            en.get(thought.lang).is_some() && de.get(thought.lang).is_some(),
            "{}",
            thought.lang
        );
        assert!(crate::core::thoughts::find(thought.key).is_some());
    }
}

#[test]
fn a_direction_file_with_unknown_names_or_wild_numbers_is_refused() {
    let ok = r#"{"name_key":"n","advantage_key":"a","cost_key":"c","days":3,"people":["guard"]}"#;
    assert!(direction::parse_direction("t", ok).is_ok());
    assert!(
        direction::parse_direction("t", &ok.replace("guard", "wizard"))
            .unwrap_err()
            .contains("unknown work")
    );
    assert!(direction::parse_direction("t", &ok.replace("\"days\":3", "\"days\":0")).is_err());
    assert!(
        direction::parse_direction("t", &ok.replace('}', ",\"event_pct\":{\"meteors\":150}}"))
            .unwrap_err()
            .contains("event category")
    );
    assert!(
        direction::parse_direction("t", &ok.replace('}', ",\"research_pct\":900}"))
            .unwrap_err()
            .contains("between 10 and 300")
    );
    assert!(direction::parse_direction("t", &ok.replace('}', ",\"cheese\":1}")).is_err());
}

#[test]
fn a_request_file_with_an_unknown_direction_event_trait_or_skill_is_refused() {
    let file = |condition: &str, effect: &str| {
        format!(
            r#"{{"asker":{{}},"condition":{condition},"text_key":"a","reason_key":"b","answers":[
            {{"id":"y","kind":"accept","label_key":"l","outcome_key":"o","effects":[{effect}]}},
            {{"id":"n","kind":"later","label_key":"l","outcome_key":"o"}},{{"id":"x","kind":"never","label_key":"l","outcome_key":"o"}}]}}"#
        )
    };
    let cond = r#"{"type":"seen","event":"raid","within_days":2}"#;
    let eff = r#"{"type":"set_direction","direction":"defence","lost":["farming"]}"#;
    assert!(parse("t:ok", &file(cond, eff)).is_ok());
    assert!(parse(
        "t:a",
        &file(cond, r#"{"type":"set_direction","direction":"anarchy"}"#)
    )
    .unwrap_err()
    .to_string()
    .contains("unknown direction"));
    assert!(parse(
        "t:b",
        &file(cond, r#"{"type":"ignore_way","direction":"anarchy"}"#)
    )
    .is_err());
    assert!(parse(
        "t:c",
        &file(r#"{"type":"seen","event":"eclipse","within_days":2}"#, eff)
    )
    .is_err());
    assert!(parse(
        "t:d",
        &file(r#"{"type":"trait_among","traits":["Cheerful"]}"#, eff)
    )
    .unwrap_err()
    .to_string()
    .contains("unknown trait"));
    assert!(parse(
        "t:e",
        &file(r#"{"type":"skilled","work":"magic","level":2}"#, eff)
    )
    .is_err());
}

#[test]
fn each_question_follows_what_happened_in_the_colony() {
    let reg = Registry::shipped();
    let mut camp = camp();
    assert!(ready(&camp, &reg, 10).is_empty(), "nothing happened yet");

    camp.chronicle_add(What::Raid, "4", 5 * DAY);
    direction::observe(&mut camp, 5 * DAY);
    assert_eq!(ready(&camp, &reg, 5 * DAY + 10), ["direction_raid"]);
    assert!(
        ready(&camp, &reg, 9 * DAY).is_empty(),
        "a raid long ago is no reason"
    );

    camp.colonists[1].hunger = 5.0;
    direction::observe(&mut camp, 10 * DAY);
    assert!(ready(&camp, &reg, 10 * DAY + 10).contains(&"direction_hunger".to_owned()));
    camp.colonists[1].hunger = 100.0;
    assert!(
        !ready(&camp, &reg, 13 * DAY).contains(&"direction_hunger".to_owned()),
        "hunger two days ago is over"
    );

    let id = camp.colonists[3].id;
    camp.died(id, "starved", [0, 64, 0], 20 * DAY);
    direction::observe(&mut camp, 20 * DAY);
    assert!(ready(&camp, &reg, 20 * DAY + 10).contains(&"direction_deaths".to_owned()));

    let mut rich = self::camp();
    assert!(ready(&rich, &reg, 0).is_empty());
    for n in 0..9 {
        rich.recruit(500 + n, &format!("Extra{n}"), 0);
    }
    rich.colonists.iter_mut().for_each(|c| c.plain_story());
    assert_eq!(ready(&rich, &reg, 0), ["direction_wealth"]);
}

#[test]
fn skills_and_traits_of_the_people_start_their_questions() {
    let reg = Registry::shipped();
    let mut camp = camp();
    camp.colonists[2].set_skill(Work::Research, 3);
    assert_eq!(ready(&camp, &reg, 0), ["direction_skill"]);
    camp.colonists[2].set_skill(Work::Research, 2);
    assert!(ready(&camp, &reg, 0).is_empty());
    camp.colonists[0].traits.push(Trait::HardWorker);
    assert_eq!(ready(&camp, &reg, 0), ["direction_hands"]);
    camp.colonists.truncate(2);
    assert!(
        ready(&camp, &reg, 0).is_empty(),
        "too few colonists for a big question"
    );
}

fn start_by_answer(camp: &mut Camp, reg: &Registry, kind: &str, answer: &str, now: u64) {
    let id = run::fire(camp, reg, kind, now).unwrap();
    run::answer(camp, reg, OWNER, id, answer, now).unwrap();
}

#[test]
fn every_way_of_every_question_starts_its_direction_and_never_two_at_once() {
    let reg = Registry::shipped();
    let kinds = reg
        .all()
        .filter(|d| direction::is_direction_kind(d))
        .map(|d| d.short_id().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(kinds.len(), 6);
    let mut reached = std::collections::BTreeSet::new();
    for kind in &kinds {
        let ways: Vec<String> = reg
            .get(kind)
            .unwrap()
            .file
            .answers
            .iter()
            .filter(|a| a.id != "later" && a.id != "never")
            .map(|a| a.id.clone())
            .collect();
        assert!(ways.len() >= 2, "{kind} is a choice between two ways");
        for way in ways {
            let mut camp = camp();
            start_by_answer(&mut camp, &reg, kind, &way, 100);
            let active = camp.asks.direction.clone().expect("a direction runs");
            assert_eq!(active.id, way, "{kind}");
            assert_eq!(active.until, 100 + 6 * DAY);
            reached.insert(way.clone());
            let other = if way == "defence" { "trade" } else { "defence" };
            assert!(
                !direction::start(&mut camp, other, &[], 200),
                "a second direction does not start"
            );
            assert_eq!(camp.asks.direction.as_ref().unwrap().id, way);
        }
    }
    assert_eq!(
        reached.len(),
        5,
        "every direction can be reached: {reached:?}"
    );
}

#[test]
fn the_choice_changes_play_and_the_end_puts_everything_back() {
    let mut camp = camp();
    let neutral = (
        direction::work_speed(&camp, Work::Build),
        direction::research_pct(&camp),
        direction::event_scale(&camp, "threat_big"),
        direction::boost(&camp, Work::Guard, 3),
    );
    assert_eq!(neutral, (1.0, 100, 1.0, 3));
    for (id, def) in directions() {
        let mut camp = camp.clone();
        assert!(direction::start(&mut camp, id, &[], 0));
        for (work, pct) in &def.work_pct {
            assert_eq!(
                direction::work_speed(&camp, Work::parse(work).unwrap()),
                *pct as f32 / 100.0,
                "{id} {work}"
            );
        }
        assert_eq!(
            direction::research_pct(&camp),
            u64::from(def.research_pct),
            "{id}"
        );
        for (category, pct) in &def.event_pct {
            assert_eq!(
                direction::event_scale(&camp, category),
                f64::from(*pct) / 100.0,
                "{id} {category}"
            );
        }
        for work in &def.boost {
            let work = Work::parse(work).unwrap();
            assert_eq!(direction::boost(&camp, work, 3), 2, "{id}: one step up");
            assert_eq!(direction::boost(&camp, work, 1), 1);
        }
        assert_eq!(
            direction::boost(&camp, Work::Fish, 3),
            3,
            "other work keeps its priority"
        );
        run::tick(&mut camp, &Registry::shipped(), 6 * DAY - 1);
        assert!(
            camp.asks.direction.is_some(),
            "{id} still runs on its last day"
        );
        run::tick(&mut camp, &Registry::shipped(), 6 * DAY);
        assert!(camp.asks.direction.is_none(), "{id} ended");
        let after = (
            direction::work_speed(&camp, Work::Build),
            direction::research_pct(&camp),
            direction::event_scale(&camp, "threat_big"),
            direction::boost(&camp, Work::Guard, 3),
        );
        assert_eq!(after, neutral, "{id} leaves nothing behind");
    }
    camp.asks.direction = None;
}

#[test]
fn defence_holds_back_raids_and_trade_brings_visitors() {
    let big = parse_event("t:big", r#"{"category":"threat_big","weight":1.0,"cooldown_days":0,"effects":[{"type":"spawn_mobs","entity":"minecraft:zombie","count":2}]}"#).unwrap();
    let good = parse_event("t:good", r#"{"category":"good","weight":1.0,"cooldown_days":0,"effects":[{"type":"spawn_mobs","entity":"minecraft:cow","count":2}]}"#).unwrap();
    let settings = EventSettings {
        enabled: true,
        difficulty: EventDifficulty::Hard,
        min_gap_days: 0,
        narrator: Default::default(),
    };
    let picks = |way: Option<&str>| {
        let mut camp = camp();
        if let Some(way) = way {
            direction::start(&mut camp, way, &[], 0);
        }
        let candidates = [&big, &good];
        let mut raids = 0;
        for seed in 0..600u64 {
            let pick =
                pick_weighted_scaled(&candidates, 500.0, None, 10 * DAY, settings, seed, |d| {
                    direction::event_scale(&camp, d.category.key())
                })
                .unwrap();
            raids += usize::from(pick.id == "t:big");
        }
        raids
    };
    let (plain, defence, trade) = (picks(None), picks(Some("defence")), picks(Some("trade")));
    assert!(
        defence + 60 < plain,
        "fewer raids under defence: {defence} vs {plain}"
    );
    assert!(
        trade > plain + 20 || trade + 20 < plain,
        "trade moves the odds: {trade} vs {plain}"
    );
}

#[test]
fn what_colonists_ask_next_follows_the_direction() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let wood = reg.get("wood_inside").unwrap();
    let hut = reg.get("haul_hut").unwrap();
    assert_eq!(direction::request_scale(&camp, wood), 1.0);
    direction::start(&mut camp, "craft", &[], 0);
    assert_eq!(direction::request_scale(&camp, wood), 1.5);
    assert_eq!(direction::request_scale(&camp, hut), 1.0);
}

#[test]
fn the_way_that_lost_is_sad_for_a_while_and_louder_each_time() {
    let reg = Registry::shipped();
    let mut camp = camp();
    make_guard(&mut camp, 0);
    camp.colonists[1].hired = Some(Work::Farm);
    start_by_answer(&mut camp, &reg, "direction_raid", "farming", 100);
    assert_eq!(
        sad(&camp, 110),
        ["Ada"],
        "only the guard minds that the farmers' way won"
    );
    assert!(
        camp.colonists[0]
            .thoughts
            .total(100 + 3 * DAY, &camp.colonists[0].traits)
            == 0,
        "it passes"
    );
    let one = camp.colonists[0]
        .thoughts
        .total(110, &camp.colonists[0].traits);

    for round in 1..=3u64 {
        camp.asks.direction = None;
        camp.asks.open.clear();
        start_by_answer(
            &mut camp,
            &reg,
            "direction_raid",
            "farming",
            1_000 * round + 200,
        );
    }
    let loud = camp.colonists[0]
        .thoughts
        .total(3_300, &camp.colonists[0].traits);
    assert!(
        loud < one,
        "{loud} should be worse than {one} after the guard went unheard again and again"
    );
    assert!(
        loud > -20 * crate::core::thoughts::SCALE,
        "never ruinous: {loud}"
    );
    assert_eq!(camp.asks.ignored["defence"], 4);

    camp.asks.direction = None;
    camp.asks.open.clear();
    start_by_answer(&mut camp, &reg, "direction_raid", "defence", 5_000);
    assert!(
        !camp.asks.ignored.contains_key("defence"),
        "once its way is chosen the count starts over"
    );
    assert_eq!(camp.asks.ignored["farming"], 1);
}

#[test]
fn a_refusal_leaves_the_askers_way_unheard_but_costs_little() {
    let reg = Registry::shipped();
    for answer in ["later", "never"] {
        let mut camp = camp();
        make_guard(&mut camp, 0);
        start_by_answer(&mut camp, &reg, "direction_raid", answer, 100);
        assert!(camp.asks.direction.is_none(), "nothing starts");
        assert_eq!(camp.asks.ignored["defence"], 1, "{answer}");
        assert_eq!(
            sad(&camp, 110),
            ["Ada"],
            "{answer}: only the guard's side minds"
        );
        let worst = camp
            .colonists
            .iter()
            .map(|c| c.thoughts.total(110, &c.traits))
            .min()
            .unwrap();
        assert!(
            worst > -8 * crate::core::thoughts::SCALE,
            "{answer}: {worst}"
        );
        assert!(camp.asks.log[0].result == Outcome::Answered);
    }
}

#[test]
fn an_ignored_group_asks_more_often() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let raid = reg.get("direction_raid").unwrap();
    let base = direction::request_scale(&camp, raid);
    camp.asks.ignored.insert("defence".into(), 2);
    assert_eq!(direction::request_scale(&camp, raid), base + 1.0);
    camp.asks.ignored.insert("defence".into(), 40);
    assert_eq!(
        direction::request_scale(&camp, raid),
        base + 2.0,
        "it speaks up, but within a limit"
    );
}

#[test]
fn a_new_question_waits_for_the_rest_after_a_direction() {
    let reg = Registry::shipped();
    let mut camp = camp();
    camp.chronicle_add(What::Raid, "2", 0);
    direction::start(&mut camp, "farming", &[], 0);
    camp.chronicle_add(What::Raid, "2", 3 * DAY);
    run::tick(&mut camp, &reg, 3 * DAY);
    assert!(ready(&camp, &reg, 3 * DAY).is_empty(), "a direction runs");
    run::tick(&mut camp, &reg, 6 * DAY);
    camp.chronicle_add(What::Raid, "2", 7 * DAY);
    direction::observe(&mut camp, 7 * DAY);
    assert!(
        ready(&camp, &reg, 7 * DAY).is_empty(),
        "the colony rests two days"
    );
    assert_eq!(ready(&camp, &reg, 8 * DAY), ["direction_raid"]);
}

#[test]
fn a_direction_question_still_open_is_dropped_when_another_direction_starts() {
    let reg = Registry::shipped();
    let mut camp = camp();
    run::fire(&mut camp, &reg, "direction_raid", 0).unwrap();
    run::fire(&mut camp, &reg, "haul_hut", 0).unwrap();
    direction::start(&mut camp, "trade", &[], 5);
    run::tick(&mut camp, &reg, 10);
    let kinds: Vec<_> = camp.asks.open.iter().map(|r| r.kind.as_str()).collect();
    assert_eq!(kinds, ["foundry_settlements:haul_hut"]);
}

#[test]
fn ending_early_costs_the_people_who_stood_for_it_and_is_for_managers_only() {
    let mut camp = camp();
    make_guard(&mut camp, 0);
    direction::start(&mut camp, "defence", &[], 0);
    assert_eq!(
        direction::end_early(&mut camp, FRIEND, 10),
        Err(RequestError::NotAllowed)
    );
    assert!(camp.asks.direction.is_some());
    assert!(sad(&camp, 10).is_empty());
    direction::end_early(&mut camp, OWNER, 10).unwrap();
    assert!(camp.asks.direction.is_none());
    assert_eq!(sad(&camp, 20), ["Ada"], "the guard minds, nobody else");
    assert_eq!(
        direction::end_early(&mut camp, OWNER, 30),
        Err(RequestError::NothingToChange)
    );
    assert_eq!(direction::work_speed(&camp, Work::Guard), 1.0);
}

#[test]
fn a_direction_answer_cannot_be_taken_back_from_the_log() {
    let reg = Registry::shipped();
    let mut camp = camp();
    start_by_answer(&mut camp, &reg, "direction_raid", "defence", 0);
    assert_eq!(
        run::change(
            &mut camp,
            &reg,
            OWNER,
            "foundry_settlements:direction_raid",
            "farming",
            10
        ),
        Err(RequestError::NothingToChange)
    );
    assert_eq!(camp.asks.direction.as_ref().unwrap().id, "defence");
}

#[test]
fn saving_and_loading_in_the_middle_keeps_the_direction_and_old_saves_load() {
    let mut camp = camp();
    camp.asks.ignored.insert("trade".into(), 2);
    direction::start(&mut camp, "knowledge", &["craft".into()], 500);
    direction::observe(&mut camp, 600);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.asks, camp.asks);
    assert_eq!(
        back.asks
            .direction
            .as_ref()
            .map(|d| (d.id.as_str(), d.until)),
        Some(("knowledge", 500 + 6 * DAY))
    );
    assert_eq!(direction::research_pct(&back), 140);

    let mut old: serde_json::Value = serde_json::to_value(&camp).unwrap();
    old["asks"]
        .as_object_mut()
        .unwrap()
        .retain(|k, _| !["direction", "direction_ended", "seen", "ignored"].contains(&k.as_str()));
    let loaded: Camp = serde_json::from_value(old).unwrap();
    assert!(loaded.asks.direction.is_none() && loaded.asks.seen.is_empty());
}

#[test]
fn the_window_shows_the_direction_and_a_working_end_button() {
    let reg = Registry::shipped();
    let live = Live {
        asks: Some(std::sync::Arc::new(reg.clone())),
        ..Default::default()
    };
    let mut camp = camp();
    camp.rt.last_tick = Some(10);
    let shown = |camp: &Camp, viewer| {
        let (view, targets) = build::view(camp, Screen::Asks, viewer, &live, 0).unwrap();
        let Body::Letter(paper) = &view.body else {
            panic!("a paper window")
        };
        ([texts_of(paper), tips_of(&paper.rows)].concat(), targets)
    };
    let (text, targets) = shown(&camp, OWNER);
    assert!(text.iter().any(|s| s == "No direction runs."));
    assert!(row_of(&targets, &Click::Ask(AskClick::EndDirection)).is_none());

    let id = run::fire(&mut camp, &reg, "direction_raid", 0).unwrap();
    let (text, _) = shown(&camp, OWNER);
    assert!(
        text.iter()
            .any(|s| s.starts_with("Ada: ") && s.contains("train guards")),
        "{text:?}"
    );
    assert!(
        text.iter().any(|s| s.starts_with("Defence: "))
            && text.iter().any(|s| s.starts_with("Farming: ")),
        "both ways are offered: {text:?}"
    );
    run::answer(&mut camp, &reg, OWNER, id, "defence", 10).unwrap();
    let (text, targets) = shown(&camp, OWNER);
    assert!(
        text.iter().any(|s| s.starts_with("Defence: 6 days left")),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|s| s == "Gain: Guards work faster and fewer raids come")
            && text.iter().any(|s| s == "Price: Research is slower")
    );
    assert!(row_of(
        &targets,
        &Click::Ask(AskClick::Change {
            kind: "foundry_settlements:direction_raid".into(),
            answer: "farming".into()
        })
    )
    .is_none());
    assert!(row_of(&targets, &Click::Ask(AskClick::EndDirection)).is_some());
}
