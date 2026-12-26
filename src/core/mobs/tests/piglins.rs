//! `mobs_tests::piglins`.

use crate::core::Creature;
use crate::core::animals::Owner;
use crate::core::animals::allegiance::{Relations, Side, Stance, clears_target, relation};
use crate::core::camp::{self, Camp};
use crate::core::diplomacy::Roster;
use crate::core::factions::{DAY, FactionBook, FactionKind, FactionType, Status};
use crate::core::mobs::piglins::{self, PiglinStance, Prey};
use crate::core::mobs::seller::SellerData;
use crate::core::traders::Offer;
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
    assert_eq!(keys, ["settlement", "guild", "union", "pirates", "gentle_tribe", "fierce_tribe", "barbarians", "desert_raiders", "norsemen", "piglins", "illagers", "clockwork"]);
    assert_eq!(FactionKind::ALL.map(FactionKind::slot), std::array::from_fn(|i| i as u8));
    assert_eq!((FactionKind::from_id(9), FactionKind::from_id(10), FactionKind::from_id(11), FactionKind::from_id(12)), (Some(FactionKind::Piglins), Some(FactionKind::Illagers), Some(FactionKind::Clockwork), None));
}

#[test]
fn capability_table() {
    use FactionKind::{Clockwork, Illagers, Piglins};
    for k in FactionKind::ALL {
        assert_eq!(k.settles_overworld(), !matches!(k, Piglins | Illagers | Clockwork), "{k:?}");
    }
    assert_eq!((Piglins.faction_type(), Piglins.start(), Piglins.currency()), (FactionType::Outlanders, -20.0, Some("minecraft:gold_ingot")));
    assert_eq!((Illagers.faction_type(), Illagers.start(), Illagers.currency()), (FactionType::Enemy, -100.0, None));
    assert_eq!(FactionKind::CivilGuild.currency(), Some(crate::core::silver::SILVER));
    assert_eq!((Clockwork.faction_type(), Clockwork.start(), Clockwork.currency()), (FactionType::Enemy, -100.0, None));
    assert!(Clockwork.locked() && Illagers.locked() && !Piglins.locked());
    for k in [Piglins, Illagers, Clockwork] {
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
    assert_eq!(book.list.iter().map(|f| f.id).collect::<Vec<_>>(), (0..12).collect::<Vec<u8>>());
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
    assert_eq!(loaded.factions.list.len(), 12);
}

#[test]
fn whose_goodwill_counts() {
    let mut owned = colony(PLAYER, -10.0);
    let mut member = colony(2, 80.0);
    member.permissions.set_rank(PLAYER, Rank::Friend);
    let camps = vec![member.clone(), owned.clone()];
    assert_eq!(piglins::player_stance(&camps, PLAYER), Some(PiglinStance::Vanilla));
    owned.owner = 3;
    member.permissions.set_rank(PLAYER, Rank::Officer);
    let mut second = colony(4, 10.0);
    second.permissions.set_rank(PLAYER, Rank::Friend);
    assert_eq!(piglins::counting_camp(&[owned.clone(), second, member.clone()], PLAYER), Some(2));
    member.permissions.set_rank(PLAYER, Rank::Neutral);
    assert_eq!(piglins::player_stance(&[owned, member], PLAYER), None);
    assert_eq!(piglins::player_stance(&[], PLAYER), None);
}

#[test]
fn stance_thresholds() {
    for (g, want) in [
        (-100.0, PiglinStance::Hostile),
        (-75.0, PiglinStance::Hostile),
        (-74.0, PiglinStance::Vanilla),
        (-1.0, PiglinStance::Vanilla),
        (-0.4, PiglinStance::Friendly),
        (0.0, PiglinStance::Friendly),
        (100.0, PiglinStance::Friendly),
    ] {
        assert_eq!(piglins::stance(colony(1, g).factions.get(PIGLINS)), want, "{g}");
    }
    assert_eq!(piglins::stance(None), PiglinStance::Vanilla);
}

#[test]
fn hostility_lasts_until_goodwill_is_back_to_neutral() {
    let mut camp = colony(PLAYER, -80.0);
    camp.factions.set(PIGLINS, -60.0);
    assert_eq!(camp.factions.get(PIGLINS).unwrap().status, Status::Hostile);
    let camps = [camp];
    assert_eq!(piglins::player_stance(&camps, PLAYER), Some(PiglinStance::Hostile));
    assert!(camps[0].is_threat(&creature(piglins::PIGLIN)));
    let mut camp = camps.into_iter().next().unwrap();
    camp.factions.set(PIGLINS, 0.0);
    assert_eq!(piglins::stance(camp.factions.get(PIGLINS)), PiglinStance::Friendly);
}

#[test]
fn guards_answer_a_piglin_going_for_our_people() {
    let mut camp = colony(1, -20.0);
    camp.permissions.set_rank(2, Rank::Friend);
    let going_for = |prey| Creature { prey: Some(prey), ..creature(piglins::PIGLIN) };
    for prey in [Prey::Colonist, Prey::Player(1), Prey::Player(2)] {
        assert!(camp.is_threat(&going_for(prey)), "{prey:?}");
    }
    assert!(!camp.is_threat(&going_for(Prey::Player(3))));
}

#[test]
fn prey_is_ours_for_any_colonist_or_an_accepted_player() {
    assert!(piglins::turns_on(Some(Prey::Colonist), |_| false));
    assert!(piglins::turns_on(Some(Prey::Player(5)), |p| p == 5));
    assert!(!piglins::turns_on(Some(Prey::Player(6)), |p| p == 5));
    assert!(!piglins::turns_on(None, |_| true));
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
    assert_eq!(piglins::gift_cost(&camps, PLAYER, 11), Some(8));
    assert_eq!(goodwill(&camps[0]), -20.0, "asking the cost credits nothing");
    piglins::gift(&mut camps, PLAYER, 8, DAY);
    assert_eq!(goodwill(&camps[0]), -18.0);
    assert_eq!(piglins::gift_cost(&camps, PLAYER, 3), None);
    assert_eq!(piglins::gift_cost(&camps, 999, 64), None);
    camps[0].factions.set(PIGLINS, 98.5);
    assert_eq!(piglins::gift_cost(&camps, PLAYER, 64), Some(8));
    piglins::gift(&mut camps, PLAYER, 8, DAY);
    assert_eq!(goodwill(&camps[0]), 100.0);
    assert_eq!(piglins::gift_cost(&camps, PLAYER, 64), None);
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

fn stock() -> Vec<Offer> {
    let def: crate::core::mobs::seller::SellerDef = serde_json::from_value(
        serde_json::from_str::<serde_json::Value>(include_str!("../../../../data/foundry_settlements/data_maps/entity_type/sellers.json")).unwrap()["values"]["minecraft:piglin"].clone(),
    )
    .unwrap();
    def.stock
}

#[test]
fn stock_is_rolled_from_the_uuid_and_the_period() {
    let base = stock();
    let ids: Vec<_> = base.iter().map(|o| o.item.as_str()).collect();
    assert_eq!(ids, ["minecraft:quartz", "minecraft:blackstone", "minecraft:nether_wart", "minecraft:magma_cream", piglins::ALLY_ONLY, piglins::SADDLED_STRIDER]);
    let first = piglins::offers(5, 1, &base);
    assert_eq!(first, piglins::offers(5, 1, &base));
    assert!(first.iter().zip(&base).all(|(o, b)| o.item == b.item && o.lot == b.lot && (1..=b.left).contains(&o.left)));
    assert!((1..40).any(|p| piglins::offers(5, p * 3 + 1, &base) != first));
    assert!((6..40).any(|uuid| piglins::offers(uuid, 1, &base) != first));
    assert_eq!([0, 1, 2, 3, 5, 6].map(piglins::restock_day), [1, 1, 1, 4, 4, 7]);
}

#[test]
fn goods_are_priced_in_gold() {
    let data = SellerData { currency: "minecraft:gold_ingot".into(), stock: stock(), purse: 30, ..Default::default() };
    assert!(data.usable());
    let charge = |item: &str, n: u32| data.charge(item, n).unwrap();
    assert_eq!((charge("minecraft:quartz", 8), charge("minecraft:blackstone", 16), charge("minecraft:nether_wart", 4)), (5, 3, 2));
    assert_eq!((charge("minecraft:magma_cream", 2), charge(piglins::ALLY_ONLY, 1), charge(piglins::SADDLED_STRIDER, 1)), (2, 21, 10));
    assert!(data.buys.is_empty());
}

#[test]
fn nether_prices_stay_out_of_the_caravan() {
    for item in ["minecraft:quartz", "minecraft:blackstone", "minecraft:nether_wart", "minecraft:magma_cream", piglins::ALLY_ONLY, piglins::SADDLED_STRIDER] {
        assert!(crate::core::traders::value(item).is_none() && piglins::worth(item).is_some(), "{item}");
    }
}

#[test]
fn only_a_grown_friendly_piglin_that_is_not_after_the_player_deals() {
    use PiglinStance::{Friendly, Hostile, Vanilla};
    assert!(piglins::deals(Some(Friendly), false, false));
    for stance in [None, Some(Vanilla), Some(Hostile)] {
        assert!(!piglins::deals(stance, false, false), "{stance:?}");
    }
    assert!(!piglins::deals(Some(Friendly), true, false));
    assert!(!piglins::deals(Some(Friendly), false, true));
}

#[test]
fn only_allies_of_the_counting_colony_are_allies() {
    assert!(!piglins::player_ally(&[colony(PLAYER, 20.0)], PLAYER));
    assert!(piglins::player_ally(&[colony(PLAYER, 100.0)], PLAYER));
    assert!(!piglins::player_ally(&[], PLAYER));
}

