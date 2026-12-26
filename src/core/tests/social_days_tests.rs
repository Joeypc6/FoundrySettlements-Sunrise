use crate::core::ColonistId;
use crate::core::camp::{self, Camp};
use crate::core::kinship;
use crate::core::social_days::{self, COURT_DAYS, YEAR};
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
fn a_couple_courts_gets_engaged_and_never_marries_without_a_wedding() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    be_fond(&mut camp, ada, bram, 100, 100);
    social_days::pass(&mut camp, DAY);
    for day in 2..=COURT_DAYS {
        social_days::pass(&mut camp, day * DAY);
    }
    assert_eq!(told(&camp, "social_engaged"), 0, "they court first");
    let mut camp = camp::decode(&camp::encode(&camp)).unwrap();
    for day in COURT_DAYS + 1..40 {
        social_days::pass(&mut camp, day * DAY);
    }
    assert_eq!((told(&camp, "social_engaged"), told(&camp, "social_wedding_where"), told(&camp, "social_married")), (1, 1, 0));
    assert!(camp.social.engaged(bram, ada) && !camp.social.married(bram, ada));
    assert!(camp.colonists.iter().all(|c| c.thoughts.list.iter().any(|t| t.key == "engaged")));

    fall_out(&mut camp, ada, bram);
    assert_eq!((told(&camp, "social_divorced"), told(&camp, "social_broke_up")), (0, 1));
    assert!(camp.social.couples.is_empty(), "the engagement goes with the couple");
}

#[test]
fn a_cool_partner_refuses_and_is_not_asked_again_for_days() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    be_fond(&mut camp, ada, bram, 80, 0);
    let mut asked = Vec::new();
    for day in 1..60 {
        let before = told(&camp, "social_refused");
        social_days::pass(&mut camp, day * DAY);
        if told(&camp, "social_refused") > before {
            asked.push(day);
        }
        if camp.social.engaged(ada, bram) {
            break;
        }
    }
    assert!(!asked.is_empty());
    assert!(asked.windows(2).all(|d| d[1] >= d[0] + social_days::ASK_AGAIN / DAY), "{asked:?}");
    let hurt = |c: &crate::core::camp::Colonist| c.thoughts.list.iter().any(|t| t.key == "proposal_refused");
    assert!(hurt(&camp.colonists[0]) && !hurt(&camp.colonists[1]), "only the one who asked is hurt");
}

#[test]
fn nobody_proposes_to_someone_they_hardly_like() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    be_fond(&mut camp, ada, bram, 40, 40);
    for day in 1..60 {
        social_days::pass(&mut camp, day * DAY);
    }
    assert_eq!((told(&camp, "social_engaged"), told(&camp, "social_refused")), (0, 0));
}

#[test]
fn a_marriage_that_breaks_is_a_divorce_and_weighs_more() {
    let mut camp = couple_camp();
    let (ada, bram) = (camp.colonists[0].id, camp.colonists[1].id);
    kinship::set_tie_by_name(&mut camp, "Ada", "Bram", "lover").unwrap();
    social_days::pass(&mut camp, DAY);
    camp.social.couples[0].married = true;
    fall_out(&mut camp, ada, bram);
    assert_eq!((told(&camp, "social_divorced"), told(&camp, "social_broke_up")), (1, 0));
    let t = camp.colonists[0].thoughts.list.iter().find(|t| t.key == "divorced").unwrap();
    assert!(t.raw < kinship::BROKE_UP.raw && camp.social.couples.is_empty());
}

#[test]
fn a_save_from_before_weddings_keeps_its_couples() {
    let old = r#"{"day":12,"couples":[{"a":1,"b":2,"since":3,"married":true},{"a":3,"b":4,"since":5}]}"#;
    let s: social_days::SocialDays = serde_json::from_str(old).unwrap();
    assert!(s.married(ColonistId(2), ColonistId(1)) && !s.engaged(ColonistId(3), ColonistId(4)));
    assert!(s.gathering.is_none() && s.brawl.is_none() && s.funerals.is_empty());
    assert_eq!((s.next_party, s.next_ceremony, s.next_brawl, s.couples[1].ask_after), (0, 0, 0, 0));
    assert_eq!(serde_json::from_str::<social_days::SocialDays>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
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

fn be_fond(camp: &mut Camp, a: ColonistId, b: ColonistId, ab: i32, ba: i32) {
    for (x, y, v) in [(a, b, ab), (b, a, ba)] {
        let i = camp.index(x).unwrap();
        camp.colonists[i].bonds.colonists.insert(y.0, v);
    }
}

fn fall_out(camp: &mut Camp, a: ColonistId, b: ColonistId) {
    let i = camp.index(a).unwrap();
    camp.colonists[i].bonds.adjust_colonist(b.0, -500);
    kinship::daily_pass(camp, 20 * DAY, 1);
}
