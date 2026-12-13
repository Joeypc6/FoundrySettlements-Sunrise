//! `mobs_tests::piglins`.

use crate::core::Creature;
use crate::core::animals::Owner;
use crate::core::animals::allegiance::{Relations, Side, Stance, clears_target, relation};
use crate::core::camp::{self, Camp};
use crate::core::diplomacy::Roster;
use crate::core::factions::{DAY, FactionBook, FactionKind, FactionType, Status};
use crate::core::mobs::piglins::{self, PiglinStance};
use crate::core::permissions::Rank;

const PIGLINS: u8 = 9;
const PLAYER: u128 = 100;

fn colony(owner: u128, goodwill: f32) -> Camp {
    let mut camp = Camp::new(owner, "camp", [0, 64, 0]);
    camp.colony_id = owner as u32;
    camp.factions.ensure(7, 50);
    for f in &mut camp.factions.list {
        f.beliefs.clear();
    }
    camp.factions.set(PIGLINS, goodwill);
    camp
}

fn goodwill(camp: &Camp) -> f32 {
    camp.factions.get(PIGLINS).unwrap().goodwill
}

fn creature(kind: &str) -> Creature {
    Creature { kind: kind.to_owned(), hostile: true, ..Creature::default() }
}

#[test]
fn faction_ids_are_appended_and_stable() {
    let keys: Vec<_> = FactionKind::ALL.iter().map(|k| k.key()).collect();
    assert_eq!(keys, ["settlement", "guild", "union", "pirates", "gentle_tribe", "fierce_tribe", "barbarians", "desert_raiders", "norsemen", "piglins", "illagers"]);
    assert_eq!(FactionKind::ALL.map(FactionKind::slot), std::array::from_fn(|i| i as u8));
    assert_eq!((FactionKind::from_id(9), FactionKind::from_id(10), FactionKind::from_id(11)), (Some(FactionKind::Piglins), Some(FactionKind::Illagers), None));
}

#[test]
fn capability_table() {
    use FactionKind::{Illagers, Piglins};
    for k in FactionKind::ALL {
        assert_eq!(k.settles_overworld(), !matches!(k, Piglins | Illagers), "{k:?}");
    }
    assert_eq!((Piglins.faction_type(), Piglins.start(), Piglins.currency()), (FactionType::Outlanders, -20.0, Some("minecraft:gold_ingot")));
    assert_eq!((Illagers.faction_type(), Illagers.start(), Illagers.currency()), (FactionType::Enemy, -100.0, None));
    assert_eq!(FactionKind::CivilGuild.currency(), Some("minecraft:emerald"));
    assert!(Illagers.locked() && !Piglins.locked());
    for k in [Piglins, Illagers] {
        assert!(k.trader_kinds().is_empty() && k.culture().is_none(), "{k:?}");
    }
}

#[test]
fn neither_sends_caravans_nor_is_picked_for_visits() {
    let mut book = FactionBook::new(7);
    book.set(PIGLINS, 90.0);
    assert_eq!(book.sender_of(crate::core::traders::Kind::Bulk), 0);
    assert_eq!(book.non_hostile(), 3);
    for roll in 0..200 {
        let id = book.pick_friendly(roll, 4).unwrap();
        assert!(id != PIGLINS && id != 10, "{roll}");
    }
}

#[test]
fn old_nine_row_book_and_roster_gain_the_two() {
    let mut book = FactionBook::new(7);
    book.list.truncate(9);
    book.change_goodwill(0, 12.0, crate::core::factions::Why::Gift, DAY);
    let kept = book.list.clone();
    let mut book: FactionBook = serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
    book.ensure(7, 50);
    assert_eq!(book.list[..9], kept[..]);
    assert_eq!(book.list.iter().map(|f| f.id).collect::<Vec<_>>(), (0..11).collect::<Vec<u8>>());
    assert_eq!((book.get(9).unwrap().goodwill, book.get(10).unwrap().status), (-20.0, Status::Hostile));

    let mut roster = Roster::new(7);
    roster.succeed(2);
    roster.rows.truncate(9);
    let old = roster.rows.clone();
    let done = roster.completed();
    assert_eq!(done.rows[..9], old[..]);
    assert_eq!(done.rows[9..], Roster::new(7).rows[9..]);
}

#[test]
fn old_camp_save_loads_with_the_two_new_rows() {
    let mut camp = colony(1, -20.0);
    camp.factions.list.truncate(9);
    let mut loaded = camp::decode_all(&camp::encode_all(&[camp])).unwrap().remove(0);
    loaded.factions.ensure(7, 50);
    assert_eq!(loaded.factions.list.len(), 11);
}

#[test]
fn whose_goodwill_counts() {
    let mut owned = colony(PLAYER, -10.0);
    let mut member = colony(2, 80.0);
    member.permissions.set_rank(PLAYER, Rank::Friend);
    let camps = vec![member.clone(), owned.clone()];
    assert_eq!(piglins::player_goodwill(&camps, PLAYER), Some(-10.0));
    owned.owner = 3;
    member.permissions.set_rank(PLAYER, Rank::Officer);
    let mut second = colony(4, 10.0);
    second.permissions.set_rank(PLAYER, Rank::Friend);
    assert_eq!(piglins::player_goodwill(&[owned.clone(), second, member.clone()], PLAYER), Some(80.0));
    member.permissions.set_rank(PLAYER, Rank::Neutral);
    assert_eq!(piglins::player_goodwill(&[owned, member], PLAYER), None);
    assert_eq!(piglins::player_goodwill(&[], PLAYER), None);
}

#[test]
fn stance_thresholds() {
    for (g, want) in [
        (None, PiglinStance::Vanilla),
        (Some(-100.0), PiglinStance::Hostile),
        (Some(-75.0), PiglinStance::Hostile),
        (Some(-74.0), PiglinStance::Vanilla),
        (Some(-1.0), PiglinStance::Vanilla),
        (Some(-0.4), PiglinStance::Friendly),
        (Some(0.0), PiglinStance::Friendly),
        (Some(100.0), PiglinStance::Friendly),
    ] {
        assert_eq!(piglins::stance(g), want, "{g:?}");
    }
}

#[test]
fn players_are_ignored_only_when_friendly_and_unprovoked() {
    use PiglinStance::{Friendly, Hostile, Vanilla};
    assert!(!piglins::keeps_player(Friendly, false));
    assert!(piglins::keeps_player(Friendly, true));
    for s in [Vanilla, Hostile] {
        assert!(piglins::keeps_player(s, false), "{s:?}");
    }
}

#[test]
fn gifts_take_fours_and_stop_at_the_top() {
    assert_eq!((piglins::gift_goodwill(3), piglins::gift_goodwill(4), piglins::gift_goodwill(11)), (0.0, 1.0, 2.0));
    let mut camps = vec![colony(PLAYER, -20.0)];
    assert_eq!(piglins::gift(&mut camps, PLAYER, 11, DAY), Some(8));
    assert_eq!(goodwill(&camps[0]), -18.0);
    assert_eq!(piglins::gift(&mut camps, PLAYER, 3, DAY), None);
    assert_eq!(piglins::gift(&mut camps, 999, 64, DAY), None);
    camps[0].factions.set(PIGLINS, 98.5);
    assert_eq!(piglins::gift(&mut camps, PLAYER, 64, DAY), Some(8));
    assert_eq!(goodwill(&camps[0]), 100.0);
    assert_eq!(piglins::gift(&mut camps, PLAYER, 64, DAY), None);
}

#[test]
fn killing_costs_and_is_clamped() {
    let mut camps = vec![colony(PLAYER, -60.0)];
    assert!(piglins::killed(&mut camps, PLAYER, false, DAY));
    assert_eq!(goodwill(&camps[0]), -65.0);
    assert!(piglins::killed(&mut camps, PLAYER, true, DAY));
    assert_eq!((goodwill(&camps[0]), camps[0].factions.get(PIGLINS).unwrap().status), (-75.0, Status::Hostile));
    assert!(camps[0].rt.jail.notes.len() >= 3);
    for _ in 0..20 {
        piglins::killed(&mut camps, PLAYER, true, DAY);
    }
    assert_eq!(goodwill(&camps[0]), -100.0);
    assert!(!piglins::killed(&mut camps, 999, true, DAY));
}

#[test]
fn guards_spare_piglins_unless_hostile_or_aggressive() {
    let camp = colony(1, -20.0);
    for kind in [piglins::PIGLIN, piglins::BRUTE] {
        assert!(piglins::spares(&camp, &creature(kind)) && !camp.is_threat(&creature(kind)), "{kind}");
        assert!(camp.is_threat(&Creature { mad: true, ..creature(kind) }));
    }
    assert!(camp.is_threat(&creature("minecraft:zombie")));
    assert!(camp.is_threat(&creature("minecraft:zombified_piglin")));
    let hostile = colony(1, -80.0);
    assert!(hostile.is_threat(&creature(piglins::PIGLIN)));
    let mut off = colony(1, 90.0);
    off.rt.mob_rules.piglin_faction = false;
    assert!(off.is_threat(&creature(piglins::PIGLIN)));
}

#[test]
fn colony_animals_follow_the_faction_stance() {
    let piglin = Side::Faction(PIGLINS);
    for (g, stance, unprovoked_drops, provoked_drops) in [(90.0, Stance::Ally, true, true), (-20.0, Stance::Neutral, true, false), (-90.0, Stance::Hostile, false, false)] {
        let relations = Relations::build(&[colony(1, g)]);
        assert_eq!(relation(&relations, Side::Colony(1), piglin), stance, "{g}");
        assert_eq!(clears_target(&relations, Owner::Colony(1), piglin, false), unprovoked_drops, "{g}");
        assert_eq!(clears_target(&relations, Owner::Colony(1), piglin, true), provoked_drops, "{g}");
        assert_eq!(clears_target(&relations, Owner::Player(1), piglin, false), unprovoked_drops, "{g}");
    }
}
