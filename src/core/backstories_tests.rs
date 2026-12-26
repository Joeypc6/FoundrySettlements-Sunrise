use super::*;
use crate::core::camp;
use crate::core::draft::Refusal;
use crate::core::hostility::Response;
use crate::core::screens::{self, Click, Screen};
use crate::core::passions::Passions;

const OWNER: u128 = 1;

fn past(childhood: &str, adulthood: &str) -> Backstory {
    let id = |s: &str| Some(format!("foundry_settlements:{s}"));
    Backstory { childhood: id(childhood), adulthood: id(adulthood) }
}

/// A camp of one person with this past.
fn camp_of(story: Backstory) -> Camp {
    let mut camp = Camp::new(OWNER, "Past", [0, 64, 0]);
    camp.enlist(100, "Ada", 0);
    camp.colonists[0].traits.clear();
    camp.colonists[0].begin_with(story);
    camp
}

#[test]
fn every_shipped_story_file_is_loaded_and_its_english_matches_the_lang_file() {
    let registry = Registry::shipped();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/");
    let files: BTreeSet<String> = std::fs::read_dir(format!("{root}data/foundry_settlements/{FOLDER}"))
        .unwrap()
        .map(|f| format!("foundry_settlements:{}", f.unwrap().path().file_stem().unwrap().to_string_lossy()))
        .collect();
    assert_eq!(files, registry.ids().map(str::to_owned).collect());
    for lang in ["en_us", "de_de", "ar_sa", "tr_tr"] {
        let text = std::fs::read_to_string(format!("{root}assets/foundry_settlements/lang/{lang}.json")).unwrap();
        let keys: BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
        for id in registry.ids() {
            let story = registry.get(id).unwrap();
            for line in [&story.title, &story.description] {
                let shown = keys.get(line.key).unwrap_or_else(|| panic!("{lang}: {}", line.key));
                assert!(lang != "en_us" || *shown == line.en, "{}", line.key);
            }
        }
    }
}

#[test]
fn bad_stories_are_refused_and_leave_the_old_one() {
    let mut registry = Registry::shipped();
    let id = "foundry_settlements:farmhand";
    let before = registry.get(id).cloned();
    for (json, why) in [
        ("{", "EOF"),
        (r#"{"stage":"old_age","title":"X","description":""}"#, "old_age"),
        (r#"{"stage":"adulthood","title":" ","description":""}"#, "no title"),
        (r#"{"stage":"adulthood","title":"X","description":"","skills":{"juggle":1}}"#, "unknown skill"),
        (r#"{"stage":"adulthood","title":"X","description":"","skills":{"farm":9}}"#, "bonus"),
        (r#"{"stage":"adulthood","title":"X","description":"","incapable":["breathing"]}"#, "breathing"),
        (r#"{"stage":"adulthood","title":"X","description":"","incapable":["violence"],"skills":{"hunt":1}}"#, "rules out"),
        (r#"{"stage":"adulthood","title":"X","description":"","odd":1}"#, "odd"),
    ] {
        let err = registry.insert_json(id, json).unwrap_err();
        assert!(err.contains(why), "{err}");
    }
    assert_eq!(registry.get(id).cloned(), before);
    registry.insert_json("pack:deep/diver", r#"{"stage":"childhood","title":"Diver","description":"Wet.","skills":{"fish":-1}}"#).unwrap();
    assert!(registry.get("pack:deep/diver").is_some());
}

#[test]
fn a_data_packs_texts_show_as_written_and_unchanged_ones_stay_translated() {
    use crate::core::ui::view::Txt;
    let id = "foundry_settlements:farmhand";
    let mut registry = Registry::shipped();
    let ours = registry.get(id).unwrap().clone();
    registry.insert_json("pack:diver", r#"{"stage":"childhood","title":"Diver","description":"Always wet."}"#).unwrap();
    registry.insert_json(id, &format!(r#"{{"stage":"adulthood","title":"Serf","description":"{}"}}"#, ours.description.en)).unwrap();
    // What a client with the mod's own translations shows.
    let shown = |line: &Line| Txt::from(line).render(&|key: &str| key.starts_with("backstory").then(|| format!("translated {key}")));
    let (diver, serf) = (registry.get("pack:diver").unwrap(), registry.get(id).unwrap());
    assert_eq!((shown(&diver.title), shown(&diver.description)), ("Diver".into(), "Always wet.".into()));
    assert_eq!((shown(&serf.title), serf.title.to_english()), ("Serf".into(), "Serf".into()));
    assert_eq!((shown(&serf.tip()), serf.description.key), (shown(&ours.description), ours.description.key));
    assert!(shown(&ours.title).starts_with("translated"));
}

#[test]
fn a_rescue_is_care_and_a_caravan_is_everyones() {
    let rescue = JobKey::Rescue { patient: 9 };
    let pack = JobKey::PackCaravan { caravan: 1, item: "#1".into() };
    let deliver = JobKey::Collect { handle: 1 };
    let mut camp = camp_of(past("farm_child", "scholar"));
    let c = &camp.colonists[0];
    assert_eq!((c.rules_out(&rescue), c.rules_out(&pack), c.rules_out(&deliver)), (false, false, true));
    assert!(camp.can_rescue(0, crate::core::ColonistId(99)));
    camp.colonists[0].priorities.set(Work::Doctor, 2);
    assert_eq!(camp.job_priority(&camp.colonists[0], &rescue), Some(2), "a doctor who never hauls still carries the wounded");
    assert_eq!(camp.job_priority(&camp.colonists[0], &pack), Some(1));

    let camp = camp_of(past("farm_child", "mercenary"));
    assert!(camp.colonists[0].incapable(Work::Doctor) && camp.colonists[0].rules_out(&rescue));
    assert!(!camp.can_rescue(0, crate::core::ColonistId(99)));
}

#[test]
fn a_past_is_fixed_by_the_uuid_and_never_against_what_the_person_is() {
    let registry = Registry::shipped();
    let (mut seen, mut limited) = (BTreeSet::new(), 0);
    for s in 0..2_000u128 {
        let uuid = s.wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835).wrapping_add(7);
        let offered = Work::ALL[(s % 21) as usize];
        let story = Backstory::of(uuid, Some(offered));
        assert_eq!(story, Backstory::of(uuid, Some(offered)));
        assert_eq!((story.childhood.is_some(), story.adulthood.is_some()), (true, true));
        let disabled = story.stories(&registry).fold(0, |b, s| b | s.disabled());
        limited += u32::from(disabled != 0);
        assert_eq!(disabled & bits([offered]), 0, "the skill they are taken in for");
        assert_eq!(disabled & bits(Passions::roll(uuid).levels.into_keys()), 0, "a passion");
        if traits::stands_ground(&Trait::pick(uuid)) {
            assert_eq!(disabled & bits([Work::Guard]), 0, "a brawler fights");
        }
        seen.extend([story.childhood.unwrap(), story.adulthood.unwrap()]);
    }
    assert!((400..1_400).contains(&limited), "{limited} of 2000 have limits");
    let drawn: BTreeSet<String> = registry.ids().filter(|id| ![COLONY_CHILD, COLONY_GROWN].contains(id)).map(str::to_owned).collect();
    assert_eq!(seen, drawn, "every story turns up but the settlement's own");
}

#[test]
fn a_past_gives_its_skills_once_and_the_offered_level_wins() {
    let mut camp = camp_of(past("farm_child", "farmhand"));
    let c = &mut camp.colonists[0];
    assert_eq!((c.skill(Work::Farm), c.skill(Work::Ranch), c.skill(Work::Haul), c.skill(Work::Cook)), (6, 2, 2, 1));
    c.begin_offering(Work::Cook, 5);
    assert_eq!((c.skill(Work::Cook), c.priorities.get(Work::Cook)), (5, Some(1)));
    assert_eq!(c.backstory, Backstory::of(100, Some(Work::Cook)));
}

#[test]
fn ruled_out_work_is_off_and_cannot_be_hired_for_or_switched_on() {
    let mut camp = camp_of(past("sheltered_noble", "pacifist_healer"));
    let id = camp.colonists[0].id;
    for work in Work::ALL {
        let never = [Work::Guard, Work::Hunt, Work::Haul, Work::Clean].contains(&work);
        assert_eq!(camp.colonists[0].incapable(work), never, "{work:?}");
        assert!(!never || camp.colonists[0].priorities.get(work).is_none());
    }
    let why = camp.hire(id, Work::Guard).unwrap_err().to_english();
    assert_eq!(why, "Ada will never work as Guard: Pacifist Healer");
    let before = camp.colonists[0].priorities;
    screens::apply(&mut camp, Screen::Work, &Click::Priority { id, work: Work::Haul }, false);
    assert_eq!(camp.colonists[0].priorities, before);
    screens::apply(&mut camp, Screen::Work, &Click::Priority { id, work: Work::Farm }, false);
    assert_ne!(camp.colonists[0].priorities, before);
}

#[test]
fn someone_incapable_of_violence_is_never_drafted_and_flees() {
    let mut camp = camp_of(past("temple_novice", "farmhand"));
    let id = camp.colonists[0].id;
    assert_eq!(camp.draft(OWNER, id, true, false), Err(Refusal::NoViolence));
    assert!(!camp.colonists[0].drafted);
    camp.response = Response::Attack;
    assert_eq!(camp.response_of(&camp.colonists[0]), Response::Flee);
    camp.colonists[0].response = Some(Response::Ignore);
    assert_eq!(camp.response_of(&camp.colonists[0]), Response::Ignore);
    camp.colonists[0].begin_with(past("farm_child", "farmhand"));
    assert_eq!(camp.draft(OWNER, id, true, false), Ok(()));
}

#[test]
fn a_reload_that_rules_work_out_takes_people_off_it() {
    let mut camp = camp_of(past("farm_child", "farmhand"));
    let c = &mut camp.colonists[0];
    c.hired = Some(Work::Guard);
    c.workplace = Some(9);
    c.priorities.set(Work::Guard, 1);
    c.backstory = past("farm_child", "pacifist_healer");
    c.settle_story();
    assert_eq!((c.hired, c.workplace, c.priorities.get(Work::Guard)), (None, None, None));

    let mut camp = camp_of(past("farm_child", "farmhand"));
    let id = camp.colonists[0].id;
    camp.draft(OWNER, id, true, false).unwrap();
    camp.settle_stories();
    assert!(camp.colonists[0].drafted);
    camp.colonists[0].backstory = past("farm_child", "pacifist_healer");
    camp.settle_stories();
    assert!(!camp.colonists[0].drafted && camp.colonists[0].draft_order.is_none());
}

#[test]
fn a_past_survives_saving_and_an_old_save_gets_one_without_limits() {
    let mut camp = Camp::new(OWNER, "Past", [0, 64, 0]);
    for k in 0..40u128 {
        camp.enlist(1_000 + k, &format!("C{k}"), 0);
    }
    let loaded = camp::decode(&camp::encode(&camp)).unwrap();
    for (was, is) in camp.colonists.iter().zip(&loaded.colonists) {
        assert_eq!((&was.backstory, was.disabled_work, was.priorities), (&is.backstory, is.disabled_work, is.priorities));
    }
    assert!(camp.colonists.iter().any(|c| c.disabled_work != 0));

    let mut raw: serde_json::Value = serde_json::from_str(&camp::encode(&camp)).unwrap();
    for (k, c) in raw["colonists"].as_array_mut().unwrap().iter_mut().enumerate() {
        let c = c.as_object_mut().unwrap();
        for field in ["backstory", "fading", "passions"] {
            c.remove(field);
        }
        c.insert("priorities".into(), serde_json::json!(vec![2; crate::core::WORKS]));
        if k == 0 {
            c.insert("child_until".into(), 99_999.into());
        }
    }
    let old = camp::decode(&raw.to_string()).unwrap();
    assert_eq!(old.colonists[0].backstory, Backstory::of_newborn());
    for (was, is) in camp.colonists.iter().zip(&old.colonists) {
        assert!(is.backstory.childhood.is_some() && is.passions.rolled && is.fading.is_clear());
        assert_eq!((is.disabled_work, is.priorities.0), (0, [2; crate::core::WORKS]), "nobody loses the work they had");
        assert_eq!(is.xp, was.xp, "nobody's skills change");
    }
    let again = camp::decode(&camp::encode(&old)).unwrap();
    assert_eq!(again.colonists, old.colonists);
}

#[test]
fn a_traveller_joins_as_their_card_said() {
    let mut camp = Camp::new(OWNER, "Past", [0, 64, 0]);
    for uuid in 0..60u128 {
        let v = camp.visitor_arrived(uuid * 0x1_0001 + 3, "Cora", 0).clone();
        let id = camp.welcome(1).unwrap();
        let c = &camp.colonists[camp.index(id).unwrap()];
        assert_eq!(c.backstory, Backstory::of(v.uuid, Some(v.skill)));
        assert_eq!((c.skill(v.skill), c.priorities.get(v.skill), c.incapable(v.skill)), (v.level, Some(1), false));
        camp.remove(id);
    }
}
