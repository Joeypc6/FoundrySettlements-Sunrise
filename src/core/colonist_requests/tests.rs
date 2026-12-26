use super::book::{Outcome, GAP, MAX_OPEN};
use super::def::{parse, LoadError, Registry};
use super::run::{self, RequestError, REFUSED, SIGNAL_TTL};
use super::ui::AskClick;
use crate::core::camp::Camp;
use crate::core::permissions::Rank;
use crate::core::screens::{Click, Live, Screen};
use crate::core::traders::DAY;
use crate::core::ui::paper::Row;
use crate::core::ui::paper_tests::{control, en, id_of_click, row_of};
use crate::core::ui::{build, view::Body};
use crate::core::wood_permission::{Answer as WoodAnswer, Scope};
use crate::core::Work;

const OWNER: u128 = 0xA11CE;
const FRIEND: u128 = 0xF41E7D;
const STRANGER: u128 = 0x57A4;

fn camp() -> Camp {
    let mut camp = Camp::new(OWNER, "Test", [0, 64, 0]);
    for (i, name) in ["Ada", "Bram", "Cora", "Dov"].iter().enumerate() {
        camp.recruit(100 + i as u128, name, 0);
    }
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    camp
}

fn small() -> Camp {
    let mut camp = camp();
    camp.colonists.truncate(3);
    camp
}

fn lang_keys() -> (serde_json::Value, serde_json::Value) {
    let read = |n: &str| serde_json::from_str(&std::fs::read_to_string(format!("{}/assets/foundry_settlements/lang/{n}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
    (read("en_us"), read("de_de"))
}

fn first_open(camp: &Camp, kind: &str) -> u32 {
    camp.asks.open.iter().find(|r| r.kind.ends_with(kind)).expect("open request").id
}

#[test]
fn every_shipped_file_parses_and_its_texts_exist_in_both_languages() {
    let reg = Registry::shipped();
    assert_eq!(reg.len(), super::def::SHIPPED.len() + super::direction::REQUESTS.len());
    let (en, de) = lang_keys();
    for def in reg.all() {
        let mut keys = vec![def.file.text_key.clone(), def.file.reason_key.clone()];
        for a in &def.file.answers {
            keys.extend([a.label_key.clone(), a.outcome_key.clone()]);
            keys.extend(a.promise.iter().map(|p| p.text_key.clone()));
        }
        for key in keys {
            assert!(en.get(&key).is_some() && de.get(&key).is_some(), "{} needs lang key {key}", def.id);
        }
    }
    for key in ["message.foundry_settlements.mine_cobblestone", "message.foundry_settlements.mine_stone", "message.foundry_settlements.mine_ore"] {
        assert!(en.get(key).is_some() && de.get(key).is_some(), "{key}");
    }
}

#[test]
fn unknown_conditions_effects_and_goals_give_a_clear_error() {
    let base = |condition: &str, effect: &str, goal: &str| {
        format!(
            r#"{{"asker":{{}},"condition":{condition},"text_key":"a","reason_key":"b","answers":[
            {{"id":"y","kind":"accept","label_key":"l","outcome_key":"o","effects":[{effect}],"promise":{{"goal":{goal},"days":1,"text_key":"t"}}}},
            {{"id":"n","kind":"later","label_key":"l","outcome_key":"o"}},{{"id":"x","kind":"never","label_key":"l","outcome_key":"o"}}]}}"#
        )
    };
    let ok_condition = r#"{"type":"signal","name":"s"}"#;
    let ok_effect = r#"{"type":"mine_spot"}"#;
    let ok_goal = r#"{"type":"colonists_at_least","n":2}"#;
    assert!(parse("t:ok", &base(ok_condition, ok_effect, ok_goal)).is_ok());
    let err = parse("t:c", &base(r#"{"type":"moon_phase"}"#, ok_effect, ok_goal)).unwrap_err();
    assert!(matches!(err, LoadError::UnknownCondition { ref name, .. } if name == "moon_phase"), "{err}");
    assert!(err.to_string().contains("known: signal"));
    let err = parse("t:e", &base(ok_condition, r#"{"type":"explode"}"#, ok_goal)).unwrap_err();
    assert!(matches!(err, LoadError::UnknownEffect { ref name, .. } if name == "explode"), "{err}");
    let err = parse("t:g", &base(ok_condition, ok_effect, r#"{"type":"win"}"#)).unwrap_err();
    assert!(matches!(err, LoadError::UnknownGoal { ref name, .. } if name == "win"), "{err}");
    let err = parse("t:m", &base(ok_condition, r#"{"type":"mood","thought":"nope"}"#, ok_goal)).unwrap_err();
    assert!(err.to_string().contains("unknown thought 'nope'"), "{err}");
    assert!(parse("t:j", "{").is_err());
}

#[test]
fn a_kind_needs_all_three_answers_and_a_promise_only_on_accept() {
    let json = |answers: &str| format!(r#"{{"asker":{{}},"condition":{{"type":"colonists_at_least","n":1}},"text_key":"a","reason_key":"b","answers":[{answers}]}}"#);
    let yes = r#"{"id":"y","kind":"accept","label_key":"l","outcome_key":"o"}"#;
    let no = r#"{"id":"n","kind":"later","label_key":"l","outcome_key":"o"}"#;
    assert!(parse("t:a", &json(&format!("{yes},{no}"))).unwrap_err().to_string().contains("Never"));
    let bad = r#"{"id":"n","kind":"later","label_key":"l","outcome_key":"o","promise":{"goal":{"type":"colonists_at_least","n":2},"days":1,"text_key":"t"}}"#;
    assert!(parse("t:b", &json(&format!("{yes},{bad}"))).unwrap_err().to_string().contains("only an accept"));
}

#[test]
fn conditions_follow_the_colony_and_signals_expire() {
    let mut camp = camp();
    let reg = Registry::shipped();
    let kinds = |camp: &Camp, now| run::eligible(camp, &reg, now).iter().map(|d| d.short_id().to_owned()).collect::<Vec<_>>();
    assert_eq!(kinds(&camp, 0), vec!["haul_hut"], "four adults and no hauling hut");
    run::raise_signal(&mut camp, "wood_inside", None, "", 0);
    assert!(kinds(&camp, 10).contains(&"wood_inside".to_owned()));
    assert!(!kinds(&camp, SIGNAL_TTL + 1).contains(&"wood_inside".to_owned()), "an old signal is no reason");
    camp.colonists.truncate(3);
    assert!(!kinds(&camp, 0).contains(&"haul_hut".to_owned()), "too few colonists for the hut request");
}

#[test]
fn the_asker_fits_the_topic_and_falls_back_to_anyone() {
    let mut camp = camp();
    let reg = Registry::shipped();
    let ask = &reg.get("wood_inside").unwrap().file.asker;
    assert_eq!(run::pick_asker(&camp, ask, None).unwrap().1, "Ada", "nobody is a woodcutter yet");
    camp.colonists[2].hired = Some(Work::Lumber);
    assert_eq!(run::pick_asker(&camp, ask, None).unwrap().1, "Cora");
    let strict = super::def::Asker { works: vec!["smith".into()], fallback_any: false };
    assert!(run::pick_asker(&camp, &strict, None).is_none());
}

#[test]
fn a_new_request_waits_for_its_cooldown_the_gap_and_the_limit() {
    let mut camp = small();
    let reg = Registry::shipped();
    run::raise_signal(&mut camp, "wood_inside", None, "", 0);
    run::raise_signal(&mut camp, "wood_outside", None, "", 0);
    run::tick(&mut camp, &reg, 1_000);
    assert_eq!(camp.asks.open.len(), 1);
    run::tick(&mut camp, &reg, 1_000 + GAP - 400);
    assert_eq!(camp.asks.open.len(), 1, "the pause between two requests");
    run::raise_signal(&mut camp, "wood_outside", None, "", 1_000 + GAP);
    run::raise_signal(&mut camp, "wood_inside", None, "", 1_000 + GAP);
    run::tick(&mut camp, &reg, 1_000 + GAP);
    assert_eq!(camp.asks.open.len(), 2);
    camp.asks.last_any = None;
    run::raise_signal(&mut camp, "mine", None, "message.foundry_settlements.mine_ore", 2 * GAP);
    run::tick(&mut camp, &reg, 2 * GAP + 400);
    assert_eq!(camp.asks.open.len(), MAX_OPEN, "never more than two open");
    let id = first_open(&camp, "wood_inside");
    run::answer(&mut camp, &reg, OWNER, id, "later", 3 * GAP).unwrap();
    camp.asks.last_any = None;
    run::raise_signal(&mut camp, "wood_inside", None, "", 3 * GAP);
    camp.rt.asks.next_check = 0;
    run::tick(&mut camp, &reg, 3 * GAP + 1);
    assert!(!camp.asks.is_open("foundry_settlements:wood_inside"), "its own cooldown of a day still runs");
    run::raise_signal(&mut camp, "wood_inside", None, "", 3 * GAP + DAY);
    camp.rt.asks.next_check = 0;
    run::tick(&mut camp, &reg, 3 * GAP + DAY);
    assert!(camp.asks.is_open("foundry_settlements:wood_inside"), "asked again after the cooldown");
}

#[test]
fn nothing_is_asked_during_a_raid_or_a_fire() {
    let reg = Registry::shipped();
    let mut raided = camp();
    raided.raids.active = Some(Default::default());
    run::tick(&mut raided, &reg, 5_000);
    assert!(raided.asks.open.is_empty());
    raided.raids.active = None;
    run::tick(&mut raided, &reg, 5_000 + 400);
    assert_eq!(raided.asks.open.len(), 1, "the same colony asks once the raid is over");

    let mut burning = camp();
    let fire = crate::core::fire::Fire { at: [0, 64, 0], block: "minecraft:oak_planks".into(), size: 1.0, hp: 10.0, flam: 1.0, cause: Default::default(), next: 0, visual: None, incident: 0 };
    burning.fires.fires.push(fire);
    run::tick(&mut burning, &reg, 5_000);
    assert!(burning.asks.open.is_empty());
}

#[test]
fn each_answer_does_what_its_outcome_says() {
    let reg = Registry::shipped();
    for (answer, wood, never, mood) in [("allow", WoodAnswer::Allowed, false, false), ("later", WoodAnswer::NotNow, false, true), ("never", WoodAnswer::Never, true, true)] {
        let mut camp = camp();
        let id = run::fire(&mut camp, &reg, "wood_inside", 100).unwrap();
        run::answer(&mut camp, &reg, OWNER, id, answer, 200).unwrap();
        assert_eq!(camp.wood.answer(Scope::Inside), wood, "{answer}");
        assert_eq!(camp.asks.never.contains("foundry_settlements:wood_inside"), never);
        assert!(camp.asks.open.is_empty());
        assert_eq!(camp.asks.latest("foundry_settlements:wood_inside").map(|e| (e.answer.as_str(), e.result)), Some((answer, Outcome::Answered)));
        let sad = camp.colonists.iter().filter(|c| c.thoughts.total(200, &c.traits) < 0).count();
        assert_eq!(sad, usize::from(mood), "only the asker minds a refusal ({answer})");
    }
}

#[test]
fn refusing_costs_a_little_and_never_ruins_the_colony() {
    assert!(REFUSED.raw >= -3 && REFUSED.span <= 2 * DAY && REFUSED.stack_limit == 1);
    let reg = Registry::shipped();
    let mut camp = camp();
    for round in 0..6u64 {
        let id = run::fire(&mut camp, &reg, "wood_inside", round * 10).unwrap();
        run::answer(&mut camp, &reg, OWNER, id, "never", round * 10 + 1).unwrap();
        camp.asks.never.clear();
    }
    let worst = camp.colonists.iter().map(|c| c.thoughts.total(100, &c.traits)).min().unwrap();
    let one = camp.colonists[0].thoughts.total(100, &camp.colonists[0].traits);
    assert_eq!(worst, one, "six refusals still count once");
    assert!(worst > -10 * crate::core::thoughts::SCALE, "{worst}");
}

#[test]
fn the_mine_question_keeps_its_old_answers_and_its_reason() {
    let reg = Registry::shipped();
    let mut camp = small();
    camp.rt.build_supply.set_order(1, Vec::new(), vec![("minecraft:iron_ore".into(), 2)]);
    camp.rt.planned_at = 50;
    crate::core::mine_ask::plan(&mut camp, 0);
    run::tick(&mut camp, &reg, 60);
    let open = &camp.asks.open[0];
    assert_eq!((open.kind.as_str(), open.detail.as_str()), ("foundry_settlements:mine", "message.foundry_settlements.mine_ore"));
    let id = open.id;
    run::answer(&mut camp, &reg, OWNER, id, "later", 70).unwrap();
    assert_eq!(camp.mining.answer, crate::core::mine_ask::Answer::NotNow);
    run::change(&mut camp, &reg, OWNER, "foundry_settlements:mine", "never", 80).unwrap();
    assert_eq!(camp.mining.answer, crate::core::mine_ask::Answer::Never);
    run::change(&mut camp, &reg, OWNER, "foundry_settlements:mine", "spot", 90).unwrap();
    assert_eq!(camp.rt.asks.mine_spot, Some(OWNER), "the accept opens the mining site choice");
}

#[test]
fn picking_a_place_on_the_open_mine_question_closes_it_and_asks_for_the_site_choice() {
    let reg = Registry::shipped();
    let mut camp = small();
    let id = run::fire(&mut camp, &reg, "foundry_settlements:mine", 10).unwrap();
    run::answer(&mut camp, &reg, OWNER, id, "spot", 20).unwrap();
    assert!(camp.asks.open.iter().all(|r| r.id != id));
    assert_eq!(camp.rt.asks.mine_spot, Some(OWNER));
}

#[test]
fn the_wood_question_changes_what_the_colony_may_cut() {
    let reg = Registry::shipped();
    let mut camp = small();
    assert_eq!(camp.wood.decide(Scope::Inside, true, 0, 100), crate::core::wood_permission::Decision::Ask);
    run::raise_signal(&mut camp, "wood_inside", None, "", 100);
    run::tick(&mut camp, &reg, 110);
    let id = first_open(&camp, "wood_inside");
    run::answer(&mut camp, &reg, OWNER, id, "allow", 120).unwrap();
    assert_eq!(camp.wood.decide(Scope::Inside, false, 9, 130), crate::core::wood_permission::Decision::Cut);
    run::change(&mut camp, &reg, OWNER, "foundry_settlements:wood_inside", "never", 140).unwrap();
    assert_eq!(camp.wood.decide(Scope::Inside, true, 0, 150), crate::core::wood_permission::Decision::Wait);
}

fn with_promise(camp: &mut Camp, reg: &Registry, now: u64) -> u32 {
    let id = run::fire(camp, reg, "haul_hut", now).unwrap();
    run::answer(camp, reg, OWNER, id, "accept", now).unwrap();
    id
}

fn add_haul_hut(camp: &mut Camp) {
    let wp = crate::core::camp::Workplace { id: 77, work: Work::Haul, tier: 1, origin: [4, 64, 4], rot: 0, station: [4, 64, 4], upgrading: None, style: None, building: String::new() };
    camp.workplaces.push(wp);
}

#[test]
fn a_kept_promise_makes_everyone_happier() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = with_promise(&mut camp, &reg, 0);
    assert_eq!(camp.asks.promises.len(), 1);
    assert_eq!(camp.asks.log[0].result, Outcome::Pending);
    run::tick(&mut camp, &reg, DAY);
    assert_eq!(camp.asks.promises.len(), 1, "the goal is not met and time is left");
    add_haul_hut(&mut camp);
    run::tick(&mut camp, &reg, DAY + 10);
    assert!(camp.asks.promises.is_empty());
    assert_eq!(camp.asks.log.iter().find(|e| e.request == id).unwrap().result, Outcome::Kept);
    assert!(camp.colonists.iter().all(|c| c.thoughts.total(DAY + 20, &c.traits) > 0));
}

#[test]
fn a_broken_promise_costs_the_asker_only() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = with_promise(&mut camp, &reg, 0);
    run::tick(&mut camp, &reg, 3 * DAY + 1);
    assert!(camp.asks.promises.is_empty());
    assert_eq!(camp.asks.log.iter().find(|e| e.request == id).unwrap().result, Outcome::Broken);
    let sad: Vec<_> = camp.colonists.iter().filter(|c| c.thoughts.total(3 * DAY + 2, &c.traits) < 0).map(|c| c.name.as_str()).collect();
    assert_eq!(sad, ["Ada"]);
}

#[test]
fn when_the_asker_dies_or_leaves_the_request_and_promise_end_quietly() {
    let reg = Registry::shipped();
    let mut open = camp();
    run::fire(&mut open, &reg, "haul_hut", 0).unwrap();
    open.colonists.retain(|c| c.name != "Ada");
    run::tick(&mut open, &reg, 10);
    assert!(open.asks.open.is_empty(), "nobody is left to ask");

    let mut promised = camp();
    let id = with_promise(&mut promised, &reg, 0);
    promised.colonists.retain(|c| c.name != "Ada");
    run::tick(&mut promised, &reg, 3 * DAY + 1);
    assert!(promised.asks.promises.is_empty());
    assert_eq!(promised.asks.log.iter().find(|e| e.request == id).unwrap().result, Outcome::Voided);
    assert!(promised.colonists.iter().all(|c| c.thoughts.total(3 * DAY + 2, &c.traits) >= 0), "no punishment for a promise to the dead");
}

#[test]
fn an_answer_can_be_changed_and_ends_a_running_promise() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = with_promise(&mut camp, &reg, 0);
    run::change(&mut camp, &reg, OWNER, "foundry_settlements:haul_hut", "never", 100).unwrap();
    assert!(camp.asks.promises.is_empty());
    assert_eq!(camp.asks.log.iter().find(|e| e.request == id).unwrap().result, Outcome::Voided);
    assert!(camp.asks.never.contains("foundry_settlements:haul_hut"));
    run::change(&mut camp, &reg, OWNER, "foundry_settlements:haul_hut", "accept", 200).unwrap();
    assert_eq!(camp.asks.promises.len(), 1);
    assert!(!camp.asks.never.contains("foundry_settlements:haul_hut"));
    assert_eq!(run::change(&mut camp, &reg, OWNER, "foundry_settlements:mine", "never", 1), Err(RequestError::NothingToChange));
}

#[test]
fn only_players_with_the_right_rank_may_answer() {
    let reg = Registry::shipped();
    let mut camp = camp();
    let id = run::fire(&mut camp, &reg, "wood_inside", 0).unwrap();
    let before = camp.clone().asks;
    assert_eq!(run::answer(&mut camp, &reg, FRIEND, id, "allow", 1), Err(RequestError::NotAllowed));
    assert_eq!(run::answer(&mut camp, &reg, STRANGER, id, "allow", 1), Err(RequestError::NotAllowed));
    assert_eq!(camp.asks, before);
    assert_eq!(camp.wood.answer(Scope::Inside), WoodAnswer::Unasked);
    assert_eq!(run::change(&mut camp, &reg, FRIEND, "foundry_settlements:wood_inside", "never", 2), Err(RequestError::NotAllowed));
    assert_eq!(run::answer(&mut camp, &reg, OWNER, id + 50, "allow", 1), Err(RequestError::NoSuchOpen));
    assert_eq!(run::answer(&mut camp, &reg, OWNER, id, "bogus", 1), Err(RequestError::NoSuchAnswer));
    assert!(run::answer(&mut camp, &reg, OWNER, id, "allow", 1).is_ok());
}

#[test]
fn fire_ignores_the_reason_but_not_a_second_copy() {
    let reg = Registry::shipped();
    let mut camp = camp();
    assert!(run::fire(&mut camp, &reg, "mine", 0).is_ok());
    assert_eq!(run::fire(&mut camp, &reg, "mine", 1), Err(RequestError::AlreadyOpen));
    assert_eq!(run::fire(&mut camp, &reg, "no_such_kind", 1), Err(RequestError::UnknownKind));
    let mut empty = Camp::new(OWNER, "Empty", [0, 64, 0]);
    assert_eq!(run::fire(&mut empty, &reg, "mine", 0), Err(RequestError::NoAsker));
}

#[test]
fn old_saves_without_requests_load_and_a_book_round_trips() {
    let camp = camp();
    let mut json: serde_json::Value = serde_json::to_value(&camp).unwrap();
    assert!(json.get("asks").is_none(), "an empty book is not written");
    json.as_object_mut().unwrap().remove("asks");
    let loaded: Camp = serde_json::from_value(json).unwrap();
    assert!(loaded.asks.is_empty());

    let reg = Registry::shipped();
    let mut camp = camp;
    with_promise(&mut camp, &reg, 5);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.asks, camp.asks);
}

#[test]
fn the_window_lists_requests_promises_and_past_answers_with_working_buttons() {
    let reg = Registry::shipped();
    let mut camp = camp();
    camp.rt.last_tick = Some(10);
    let live = Live { asks: Some(std::sync::Arc::new(reg.clone())), ..Default::default() };
    let (view, t) = build::view(&camp, Screen::Asks, OWNER, &live, 0).unwrap();
    let Body::Letter(paper) = &view.body else { panic!("a paper window") };
    assert!(paper.rows.iter().any(|r| matches!(r, Row::Empty { title, .. } if en(title) == "Nobody is asking for anything.")));

    let id = run::fire(&mut camp, &reg, "haul_hut", 0).unwrap();
    let (view, t2) = build::view(&camp, Screen::Asks, OWNER, &live, 0).unwrap();
    let Body::Letter(paper) = &view.body else { panic!() };
    let shown: Vec<String> = crate::core::ui::paper_tests::texts_of(paper);
    assert!(shown.iter().any(|s| s.starts_with("Ada: ") && s.contains("hauling hut")), "the colonist is named: {shown:?}");
    assert!(shown.iter().any(|s| s.starts_with("Reason:")), "the reason is shown");
    let accept = Click::Ask(AskClick::Answer { request: id, answer: "accept".into() });
    let button = control(&paper.rows, &t2, &accept).expect("accept button");
    assert!(button.on && button.tip.contains("A promise: build it in 3 days"), "each answer says its outcome: {button:?}");
    let pressed = build::resolve(&t2, id_of_click(&t2, crate::core::ui::ids::Act::PaperRow, &accept).unwrap());
    assert_eq!(pressed, Some(accept));
    let (friend, ft) = build::view(&camp, Screen::Asks, FRIEND, &live, 0).unwrap();
    let Body::Letter(fp) = &friend.body else { panic!() };
    let refused = Click::Ask(AskClick::Answer { request: id, answer: "accept".into() });
    assert!(!control(&fp.rows, &ft, &refused).unwrap().on, "a friend may look, not answer");
    drop(t);

    run::answer(&mut camp, &reg, OWNER, id, "accept", 0).unwrap();
    let (view, t3) = build::view(&camp, Screen::Asks, OWNER, &live, 0).unwrap();
    let Body::Letter(paper) = &view.body else { panic!() };
    let shown = crate::core::ui::paper_tests::texts_of(paper);
    assert!(shown.iter().any(|s| s.contains("Build a hauling hut")) && shown.iter().any(|s| s.contains("days left")), "{shown:?}");
    assert!(shown.iter().any(|s| s == "Promise running"));
    let change = Click::Ask(AskClick::Change { kind: "foundry_settlements:haul_hut".into(), answer: "never".into() });
    assert!(row_of(&t3, &change).is_some(), "every answer can be changed later");
}

#[test]
fn a_running_promise_blocks_the_same_kind_from_asking_again() {
    let reg = Registry::shipped();
    let mut camp = camp();
    with_promise(&mut camp, &reg, 0);
    let later = 5 * DAY;
    assert!(!run::eligible(&camp, &reg, later).iter().any(|d| d.id == "foundry_settlements:haul_hut"));
}

#[test]
fn craft_questions_are_made_once_until_they_change() {
    use std::sync::Arc;
    let loaded = Arc::new(Registry::shipped());
    let mut camp = camp();
    assert!(Arc::ptr_eq(&run::keep_kinds(&mut camp, &loaded), &loaded), "nothing of its own");
    let ask = |camp: &mut Camp, item: &str| run::raise_signal(camp, &super::def::craft_kind(item), None, "", 10);
    ask(&mut camp, "minecraft:ladder");
    let one = run::keep_kinds(&mut camp, &loaded);
    assert!(one.get(&super::def::craft_kind("minecraft:ladder")).is_some());
    assert!(Arc::ptr_eq(&one, &run::keep_kinds(&mut camp, &loaded)));
    ask(&mut camp, "minecraft:torch");
    let two = run::keep_kinds(&mut camp, &loaded);
    assert!(two.get(&super::def::craft_kind("minecraft:torch")).is_some() && two.get(&super::def::craft_kind("minecraft:ladder")).is_some());
    let reloaded = Arc::new(Registry::shipped());
    assert!(!Arc::ptr_eq(&two, &run::keep_kinds(&mut camp, &reloaded)), "a reload is taken up");
}
