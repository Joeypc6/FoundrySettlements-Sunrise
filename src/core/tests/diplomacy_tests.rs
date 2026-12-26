//! FACTIONS-EVO F1: the world roster, relations, B-2 migration, beliefs, history and the goodwill rows.

use super::*;
use crate::core::camp::{self, Camp};
use crate::core::factions::{Why, ARREST_CAP, DAY, RECENT};
use crate::core::traders::Kind;

fn kind(id: u8) -> FactionKind {
    FactionKind::from_id(id).unwrap()
}

fn gw(b: &FactionBook, id: u8) -> f32 {
    b.get(id).unwrap().goodwill
}

/// A book whose factions all hold no beliefs, at the goodwill given for `id`.
fn plain(id: u8, goodwill: f32) -> FactionBook {
    let mut b = FactionBook::new(7);
    for f in &mut b.list {
        f.beliefs.clear();
    }
    b.set(id, goodwill);
    b
}

fn believer(id: u8, goodwill: f32, p: Precept) -> FactionBook {
    let mut b = plain(id, goodwill);
    b.list[usize::from(id)].beliefs = vec![p];
    b
}

/// A B-2 save's book: four rows without leader, beliefs or history.
const B2_BOOK: &str = r#"{"list":[
 {"id":0,"name":"Millbrook","kind":"CivilSettlement","goodwill":33.0,"status":"Neutral","trade_rest":7},
 {"id":1,"name":"Coin League","kind":"CivilGuild","goodwill":-80.0,"status":"Hostile","last_call":48000},
 {"id":2,"name":"Gorse Wolves","kind":"RoughUnion","goodwill":-70.0,"status":"Hostile"},
 {"id":3,"name":"Ebb Wolves","kind":"Pirates","goodwill":-100.0,"status":"Hostile"}
],"drift_day":4}"#;

#[test]
fn roster_is_deterministic_per_seed() {
    let a = Roster::new(1234);
    assert_eq!(a, Roster::new(1234));
    assert_eq!(a.rows.iter().map(|r| r.id).collect::<Vec<_>>(), (0..11).collect::<Vec<u8>>());
    for row in &a.rows {
        let k = kind(row.id);
        assert!(k.names().contains(&row.name.as_str()), "{}", row.name);
        assert!(!row.leader.is_empty() && row.generation == 0);
        assert_eq!(row.beliefs.len(), 2);
    }
    // Another world has other names, leaders and beliefs.
    for pick in [|r: &Row| r.name.clone(), |r: &Row| r.leader.clone(), |r: &Row| format!("{:?}", r.beliefs)] {
        assert!((0..8).any(|s| Roster::new(s).rows.iter().map(pick).ne(a.rows.iter().map(pick))));
    }
    // Colour and banner belong to the kind, all different.
    let colours: std::collections::BTreeSet<&str> = FactionKind::ALL.iter().map(|k| k.colour()).collect();
    assert_eq!(colours.len(), FactionKind::ALL.len());
    for k in FactionKind::ALL {
        assert_eq!(k.banner(), format!("minecraft:{}_banner", k.colour()));
    }
}

#[test]
fn beliefs_are_two_different_and_never_opposites() {
    for seed in 0..500 {
        for row in Roster::new(seed).rows {
            let (a, b) = (row.beliefs[0], row.beliefs[1]);
            assert_ne!(a, b, "{seed}");
            assert_ne!(a.opposite(), Some(b), "{seed}");
        }
    }
}

#[test]
fn successors_are_named_from_the_seed() {
    let mut a = Roster::new(5);
    let mut b = Roster::new(5);
    for id in 0..9 {
        let before = a.get(id).unwrap().leader.clone();
        let next = a.succeed(id).unwrap().to_owned();
        assert_ne!(next, before);
        assert_eq!(b.succeed(id).unwrap(), next);
        assert_eq!(a.get(id).unwrap().generation, 1);
    }
    assert!(a.succeed(11).is_none());
}

#[test]
fn types_cultures_and_tech() {
    use FactionKind::*;
    assert_eq!(CivilGuild.faction_type(), FactionType::Settlers);
    assert_eq!(RoughUnion.faction_type(), FactionType::Outlanders);
    assert_eq!(GentleTribe.faction_type(), FactionType::Tribal);
    for k in [Pirates, Barbarians, DesertRaiders, Norsemen] {
        assert!(k.locked() && k.faction_type() == FactionType::Enemy && k.trader_kinds().is_empty());
        assert_eq!(k.start(), -100.0);
    }
    assert_eq!((GentleTribe.start(), FierceTribe.start()), (0.0, -85.0));
    assert_eq!(GentleTribe.trader_kinds(), &[Kind::Bulk]);
    assert_eq!(FierceTribe.trader_kinds(), RoughUnion.trader_kinds());
    let cultures = [Pirates, Norsemen, DesertRaiders, FierceTribe, Barbarians].map(|k| k.culture().unwrap());
    assert_eq!(cultures, ["pirates", "norsemen", "egyptians", "amazons", "barbarians"]);
    assert_eq!(RoughUnion.culture(), Some("barbarians"));
    for k in [GentleTribe, FierceTribe, Barbarians] {
        assert_eq!((k.tech_tier(0), k.tech_tier(3)), (0, 2));
    }
    assert_eq!((CivilSettlement.tech_tier(3), Norsemen.tech_tier(5)), (3, 5));
}

#[test]
fn relations_symmetric() {
    let (mut friendly_ally, mut friendly_all, mut rough_hostile, mut rough_all, mut enemy_hostile, mut enemy_all) = (0, 0, 0, 0, 0, 0);
    for seed in 0..400u64 {
        let r = Roster::new(seed);
        assert_eq!(r.relation(2, 5), Status::Neutral);
        for a in 0..9u8 {
            assert_eq!(r.relation(a, a), Status::Ally);
            for b in a + 1..9 {
                let s = r.relation(a, b);
                assert_eq!(s, r.relation(b, a), "{seed} {a} {b}");
                assert_eq!(r.enemies_of(a).contains(&b), s == Status::Hostile);
                let (x, y) = (kind(a), kind(b));
                let friendly = |k: FactionKind| matches!(k.slot(), 0 | 1 | 4);
                if x.locked() && y.locked() {
                    assert_ne!(s, Status::Ally);
                    enemy_all += 1;
                    enemy_hostile += u32::from(s == Status::Hostile);
                } else if x.locked() || y.locked() {
                    assert_eq!(s, Status::Hostile);
                } else if friendly(x) && friendly(y) {
                    assert_ne!(s, Status::Hostile);
                    friendly_all += 1;
                    friendly_ally += u32::from(s == Status::Ally);
                } else if friendly(x) || friendly(y) {
                    assert_ne!(s, Status::Ally);
                    rough_all += 1;
                    rough_hostile += u32::from(s == Status::Hostile);
                }
            }
        }
    }
    let share = |n: u32, of: u32| f64::from(n) / f64::from(of);
    assert!((share(friendly_ally, friendly_all) - 0.25).abs() < 0.05);
    assert!((share(rough_hostile, rough_all) - 0.60).abs() < 0.05);
    assert!((share(enemy_hostile, enemy_all) - 0.50).abs() < 0.05);
}

#[test]
fn old_four_faction_save_gains_the_rest() {
    let mut b: FactionBook = serde_json::from_str(B2_BOOK).unwrap();
    assert!(b.list.iter().all(|f| f.leader.is_empty() && f.beliefs.is_empty() && f.recent.is_empty()));
    b.ensure(99, 100);
    assert_eq!(b.list.iter().map(|f| f.id).collect::<Vec<_>>(), (0..11).collect::<Vec<u8>>());
    // The four keep everything they had; the legacy number is not applied a second time.
    assert_eq!((gw(&b, 0), gw(&b, 1), gw(&b, 2), gw(&b, 3)), (33.0, -80.0, -70.0, -100.0));
    assert_eq!(b.get(0).unwrap().name, "Millbrook");
    assert_eq!(b.get(0).unwrap().trade_rest, 7);
    assert_eq!(b.get(1).unwrap().last_call, Some(48_000));
    assert_eq!(b.get(2).unwrap().status, Status::Hostile);
    // The new ones start where their kind starts.
    for id in 4..11 {
        assert_eq!(gw(&b, id), kind(id).start());
    }
    assert!(b.list.iter().all(|f| !f.leader.is_empty() && f.beliefs.len() == 2));
}

#[test]
fn old_save_with_only_the_trade_number_maps_onto_every_faction() {
    let mut camp = Camp::new(7, "Old", [0, 64, 0]);
    camp.trade.legacy_goodwill = 80;
    let mut v: serde_json::Value = serde_json::from_str(&camp::encode_all(&[camp])).unwrap();
    fn strip(v: &mut serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(o) => usize::from(o.remove("factions").is_some()) + o.values_mut().map(strip).sum::<usize>(),
            serde_json::Value::Array(a) => a.iter_mut().map(strip).sum(),
            _ => 0,
        }
    }
    assert_eq!(strip(&mut v), 1);
    let mut camp = camp::decode_all(&v.to_string()).unwrap().remove(0);
    assert!(camp.factions.list.is_empty());
    let roster = Roster::for_world(5, [&camp.factions]);
    assert_eq!(roster, Roster::new(5));
    roster.apply(&mut camp.factions, camp.trade.legacy_goodwill);
    assert_eq!(camp.factions.list.len(), 11);
    assert_eq!((gw(&camp.factions, 0), gw(&camp.factions, 1)), (30.0, 30.0));
    for id in 2..11 {
        assert_eq!(gw(&camp.factions, id), kind(id).start());
    }
}

#[test]
fn names_adopted_from_first_camp() {
    let first: FactionBook = serde_json::from_str(B2_BOOK).unwrap();
    let mut second = first.clone();
    second.list[0].name = "Pinewick".to_owned();
    second.set(0, 12.0);
    let empty = FactionBook::default();
    let roster = Roster::for_world(5, [&empty, &first, &second]);
    let names: Vec<&str> = roster.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names[..4], ["Millbrook", "Coin League", "Gorse Wolves", "Ebb Wolves"]);
    assert_eq!(roster.rows[4..], Roster::new(5).rows[4..]);
    // Every other camp takes the roster's names, leaders and beliefs; its goodwill stays its own.
    roster.apply(&mut second, 50);
    assert_eq!(second.get(0).unwrap().name, "Millbrook");
    assert_eq!(gw(&second, 0), 12.0);
    for row in &roster.rows {
        let f = second.get(row.id).unwrap();
        assert_eq!((&f.name, &f.leader, &f.beliefs), (&row.name, &row.leader, &row.beliefs));
    }
    // Applying again changes nothing, and a reload derives the same roster.
    let once = second.clone();
    roster.apply(&mut second, 50);
    assert_eq!(second, once);
    assert_eq!(Roster::for_world(5, [&second]), roster);
}

#[test]
fn roster_and_history_round_trip() {
    let mut roster = Roster::new(11);
    roster.succeed(2);
    let back: Roster = serde_json::from_str(&serde_json::to_string(&roster).unwrap()).unwrap();
    assert_eq!(back, roster);
    assert_eq!(serde_json::from_str::<Roster>("{}").unwrap(), Roster::default());
    let mut b = FactionBook::new(11);
    b.record(0, Why::RescuedReturned, 3 * DAY);
    let back: FactionBook = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(back, b);
}

#[test]
fn recent_keeps_eight() {
    let mut b = plain(0, 0.0);
    for day in 0..12u64 {
        b.change_goodwill(0, 1.0, Why::Gift, day * DAY);
    }
    let recent = &b.get(0).unwrap().recent;
    assert_eq!(recent.len(), RECENT);
    assert_eq!((recent[0].day, recent[7].day), (4, 11));
    // Blows of one day are one row.
    let mut b = plain(0, 0.0);
    b.damage(0, false, 1.0, DAY);
    b.damage(0, true, 2.0, DAY + 5);
    b.damage(0, false, 1.0, 2 * DAY);
    let recent = &b.get(0).unwrap().recent;
    assert_eq!(recent.iter().map(|c| (c.day, c.delta)).collect::<Vec<_>>(), [(1, -5.0), (2, -2.0)]);
    // Nothing moved, nothing remembered: a locked faction, and a bound.
    b.record(3, Why::RescuedReturned, DAY);
    assert!(b.get(3).unwrap().recent.is_empty());
    let mut b = plain(0, 100.0);
    b.record(0, Why::RescuedReturned, DAY);
    assert!(b.get(0).unwrap().recent.is_empty());
}

#[test]
fn change_goodwill_reports_the_status_change() {
    let mut b = plain(0, 70.0);
    let a = b.change_goodwill(0, 10.0, Why::Gift, DAY);
    assert_eq!((a.delta, a.before, a.after), (10.0, Status::Neutral, Status::Ally));
    let a = b.change_goodwill(0, -500.0, Why::Damage, DAY);
    assert_eq!((a.delta, a.before, a.after), (-180.0, Status::Ally, Status::Hostile));
    let a = b.change_goodwill(6, 50.0, Why::Gift, DAY);
    assert_eq!((a.delta, a.after), (0.0, Status::Hostile));
    assert_eq!(b.change_goodwill(42, 5.0, Why::Gift, DAY).delta, 0.0);
}

#[test]
fn row_fixed_changes() {
    for (why, want) in [
        (Why::RescuedReturned, 16.0),
        (Why::TradeRequest, 12.0),
        (Why::CallCaravan, -15.0),
        (Why::CallAid, -20.0),
        (Why::KillVisitor, -5.0),
        (Why::KillTrader, -20.0),
        (Why::KillLeader, -25.0),
        (Why::StripDowned, -40.0),
        (Why::Organs, -20.0),
        (Why::Execution, -20.0),
        (Why::LootChest, -5.0),
        (Why::EnemyCampDestroyed, 8.0),
        (Why::EnemyColonyDestroyed, 20.0),
    ] {
        let mut b = plain(4, 10.0);
        assert_eq!(b.record(4, why, 2 * DAY).delta, want, "{why:?}");
        assert_eq!(gw(&b, 4), 10.0 + want);
        assert_eq!(b.get(4).unwrap().recent[0].why, why);
    }
    for why in [Why::Release, Why::Trade, Why::Gift, Why::Damage, Why::Arrest, Why::ColonyDestroyed] {
        assert_eq!(plain(4, 10.0).record(4, why, DAY).delta, 0.0, "{why:?}");
    }
}

#[test]
fn row_organs_and_execution_only_against_the_not_hostile() {
    for why in [Why::Organs, Why::Execution] {
        let mut b = plain(0, -80.0);
        assert_eq!(b.record(0, why, DAY).delta, 0.0);
        assert_eq!(gw(&b, 0), -80.0);
        assert!(b.get(0).unwrap().recent.is_empty());
    }
}

#[test]
fn row_arrest_and_colony_destroyed() {
    let mut b = plain(0, 60.0);
    assert_eq!(b.arrest(0, DAY).after, Status::Hostile);
    assert_eq!(gw(&b, 0), ARREST_CAP);
    assert_eq!(b.get(0).unwrap().recent[0].delta, ARREST_CAP - 60.0);
    let mut b = plain(0, 60.0);
    assert_eq!(b.colony_destroyed(0, DAY).delta, -160.0);
    assert_eq!(gw(&b, 0), -100.0);
    let mut b = plain(0, -10.0);
    b.colony_destroyed(0, DAY);
    assert_eq!(gw(&b, 0), -100.0);
}

#[test]
fn row_gift_is_a_quarter_better_toward_natural() {
    let mut b = plain(0, -10.0);
    assert!((b.gift_silver(0, 40.0, DAY) - 1.25).abs() < 1e-5);
    let mut b = plain(0, 75.0);
    assert!((b.gift_silver(0, 160.0, DAY) - 1.0).abs() < 1e-5);
}

#[test]
fn belief_mercantile() {
    let mut b = believer(0, 0.0, Precept::Mercantile);
    assert_eq!(b.add_trade(0, 2_000, DAY), 5.0);
    assert_eq!(plain(0, 0.0).add_trade(0, 2_000, DAY), 4.0);
}

#[test]
fn belief_proud() {
    for (why, base) in [(Why::KillVisitor, -5.0), (Why::KillTrader, -20.0), (Why::KillLeader, -25.0), (Why::Execution, -20.0)] {
        assert_eq!(believer(0, 0.0, Precept::Proud).record(0, why, DAY).delta, base * 1.25, "{why:?}");
    }
    assert_eq!(believer(0, 0.0, Precept::Proud).damage(0, false, 4.0, DAY).delta, -10.0);
    // Not every loss, and no gain.
    assert_eq!(believer(0, 0.0, Precept::Proud).record(0, Why::LootChest, DAY).delta, -5.0);
    assert_eq!(believer(0, 0.0, Precept::Proud).record(0, Why::RescuedReturned, DAY).delta, 16.0);
}

#[test]
fn belief_forgiving_and_vindictive_drift() {
    for (p, up) in [(Precept::Forgiving, 0.4), (Precept::Vindictive, 0.1), (Precept::Proud, 0.2)] {
        let mut b = believer(0, -60.0, p);
        b.daily(5 * DAY);
        b.daily(6 * DAY);
        assert!((gw(&b, 0) + 60.0 - up).abs() < 1e-4, "{p:?} {}", gw(&b, 0));
        // Downward drift is the same for all.
        b.set(0, 60.0);
        b.daily(7 * DAY);
        assert!((gw(&b, 0) - 59.6).abs() < 1e-4);
    }
}

#[test]
fn belief_body_purist() {
    assert_eq!(believer(0, 0.0, Precept::BodyPurist).record(0, Why::Organs, DAY).delta, -40.0);
    assert_eq!(believer(0, 0.0, Precept::BodyPurist).record(0, Why::StripDowned, DAY).delta, -40.0);
}

#[test]
fn belief_isolationist() {
    let mut b = believer(0, -10.0, Precept::Isolationist);
    assert!((b.gift_silver(0, 160.0, DAY) - 4.0 * 1.25 * 0.75).abs() < 1e-5);
}

#[test]
fn belief_warlike_and_industrious() {
    let (w, i) = ([Precept::Warlike], [Precept::Industrious]);
    assert_eq!((raid_weight(&w), raid_weight(&i)), (1.5, 1.0));
    assert_eq!((extra_defenders(&w), extra_defenders(&i)), (2, 0));
    assert_eq!((growth_factor(&i), growth_factor(&w)), (1.25, 1.0));
}
