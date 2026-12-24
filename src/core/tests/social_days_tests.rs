use crate::core::ColonistId;
use crate::core::camp::{self, Camp};
use crate::core::kinship;
use crate::core::social_days::{self, MARRY_AFTER, YEAR};
use crate::core::thoughts::DAY;

fn couple_camp() -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    camp.rt.rules.join_couple_percent = 0;
    camp.rt.rules.join_family_percent = 0;
    camp.rt.rules.romance_enabled = false;
    camp.recruit(1, "Ada", 0).unwrap();
    camp.recruit(2, "Bram", 0).unwrap();
    for c in &mut camp.colonists {
        c.birth_day = Some((YEAR - 1) as u32);
    }
    camp.rt.jail.notes.clear();
    camp
}

fn told(camp: &Camp, key: &str) -> usize {
    let full = format!("message.foundry_settlements.{key}");
    camp.rt.jail.notes.iter().filter(|n| n.key == full).count()
}

#[test]
fn a_birthday_letter_comes_once_a_year() {
    let mut camp = couple_camp();
    camp.colonists[0].birth_day = Some(7);
    social_days::pass(&mut camp, 6 * DAY);
    assert_eq!(told(&camp, "social_birthday"), 0);
    social_days::pass(&mut camp, 7 * DAY);
    social_days::pass(&mut camp, 7 * DAY + 200);
    assert_eq!(told(&camp, "social_birthday"), 1);
    let mut camp = camp::decode(&camp::encode(&camp)).unwrap();
    social_days::pass(&mut camp, 7 * DAY + 400);
    assert_eq!(
        told(&camp, "social_birthday"),
        0,
        "not again after a reload"
    );
    social_days::pass(&mut camp, (7 + YEAR) * DAY);
    assert_eq!(told(&camp, "social_birthday"), 1);
}

#[test]
fn a_colonist_who_arrived_today_gets_no_birthday_letter() {
    let mut camp = couple_camp();
    camp.colonists[0].birth_day = Some(7);
    camp.colonists[0].joined = 7 * DAY;
    social_days::pass(&mut camp, 7 * DAY + 200);
    assert_eq!(told(&camp, "social_birthday"), 0);
}

#[test]
fn an_old_save_gives_every_colonist_a_birth_day() {
    let camp = couple_camp();
    let mut saved: serde_json::Value = serde_json::from_str(&camp::encode(&camp)).unwrap();
    saved.as_object_mut().unwrap().remove("social");
    for c in saved["colonists"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("birth_day");
    }
    let mut old = camp::decode(&saved.to_string()).unwrap();
    assert!(old.colonists.iter().all(|c| c.birth_day.is_none()));
    social_days::pass(&mut old, 3 * DAY);
    assert!(
        old.colonists
            .iter()
            .all(|c| c.birth_day.is_some_and(|d| u64::from(d) < YEAR))
    );
}

#[test]
fn a_couple_marries_after_staying_together_and_divorces_on_breaking_up() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    social_days::pass(&mut camp, DAY);
    social_days::pass(&mut camp, MARRY_AFTER * DAY);
    assert_eq!(told(&camp, "social_married"), 0);
    let mut camp = camp::decode(&camp::encode(&camp)).unwrap();
    camp.rt.rules.romance_enabled = false;
    social_days::pass(&mut camp, (1 + MARRY_AFTER) * DAY);
    social_days::pass(&mut camp, (2 + MARRY_AFTER) * DAY);
    assert_eq!(told(&camp, "social_married"), 1);
    assert!(camp.social.married(bram, ada));
    let settings = crate::core::lights::Settings::default();
    let lights = crate::core::lights::festival_lights(&camp, settings, (1 + MARRY_AFTER) * DAY);
    assert_eq!(lights.iter().map(|l| l.kind).collect::<Vec<_>>(), [crate::core::lights::LightSourceKind::Festival], "a wedding lights the town");
    assert!(crate::core::lights::festival_lights(&camp, settings, (2 + MARRY_AFTER) * DAY).is_empty());

    fall_out(&mut camp, ada, bram);
    assert_eq!(
        (
            told(&camp, "social_divorced"),
            told(&camp, "social_broke_up")
        ),
        (1, 0)
    );
    social_days::pass(&mut camp, (3 + MARRY_AFTER) * DAY);
    assert!(!camp.social.married(ada, bram) && camp.social.couples.is_empty());
}

#[test]
fn an_unmarried_couple_only_breaks_up() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    social_days::pass(&mut camp, DAY);
    fall_out(&mut camp, ada, bram);
    assert_eq!(
        (
            told(&camp, "social_divorced"),
            told(&camp, "social_broke_up")
        ),
        (0, 1)
    );
}

fn fall_out(camp: &mut Camp, a: ColonistId, b: ColonistId) {
    let i = camp.index(a).unwrap();
    camp.colonists[i].bonds.adjust_colonist(b.0, -500);
    kinship::daily_pass(camp, 20 * DAY, 1);
}
