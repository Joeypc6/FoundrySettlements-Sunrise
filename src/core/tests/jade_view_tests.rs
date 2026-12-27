//! Jade's hut card, the block card's toggles and the wounded colonist's line.

use crate::core::Pos;
use crate::core::blueprint;
use crate::core::body::{Damage, Kind, Side};
use crate::core::camp::{Camp, Workplace};
use crate::core::construction;
use crate::core::jade_view::{BlockShow, MobFacts, block_card, card_data, health_line, hut_card, mob_lines, owner_details, passion_line, seller_ready, taming_view};
use crate::core::permissions::Rank;
use crate::core::mobs::seller::{PriceRule, SellerData};
use crate::core::room_info::tests::camp_with_rooms;
use crate::core::rooms::{Hint, scan};
use crate::core::Work;
use crate::core::animals::{AnimalData, Flags, MasterRef, Order, Owner};
use crate::core::jade_view::lines as animal_lines;

const HUT: Pos = [20, 64, 20];

fn camp() -> Camp {
    Camp::new(7, "Dawn", [0, 64, 0])
}

fn english(lines: &[crate::core::hall::Txt]) -> Vec<String> {
    lines.iter().map(|l| l.english()).collect()
}

fn order(camp: &mut Camp, name: &str) -> u32 {
    let mut bp = blueprint::workshop();
    bp.name = name.into();
    camp.add_order(bp, HUT, 0, None).unwrap()
}

fn finish(camp: &mut Camp, id: u32) {
    camp.orders.iter_mut().find(|o| o.id == id).unwrap().done = true;
}

fn baker(camp: &mut Camp, station: Pos) {
    camp.workplaces.push(Workplace { id: 99, work: Work::Cook, tier: 2, origin: HUT, rot: 0, station, upgrading: None, style: None, building: "baker".into() });
}

#[test]
fn hut_block_card_names_building_level_and_workers() {
    let mut camp = camp();
    camp.recruit(11, "Ada", 0).unwrap();
    baker(&mut camp, [21, 64, 20]);
    camp.colonists[0].workplace = Some(99);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Bakery, level 2", "1 of 3 workers Ada"]);
    assert_eq!(hut_card(&camp, HUT)[0].args[0].key, "block.foundry_settlements.hut_baker");
    assert!(hut_card(&camp, [21, 64, 20]).is_empty());
    camp.workplaces[0].upgrading = Some(5);
    assert_eq!(english(&hut_card(&camp, HUT)).last().unwrap(), "Upgrading to level 3");
}

#[test]
fn hut_block_card_replaces_the_station_lines_on_a_shared_block() {
    let mut camp = camp();
    baker(&mut camp, HUT);
    assert_eq!(english(&block_card(&camp, HUT, BlockShow::ALL)), ["Bakery, level 2", "0 of 3 workers "]);
}

#[test]
fn hut_block_card_while_building() {
    let mut camp = camp();
    let id = order(&mut camp, "residence_1");
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence".to_owned(), format!("Waiting for a builder (order #{id})")]);
    assert!(!english(&block_card(&camp, HUT, BlockShow::ALL)).iter().any(|l| l.starts_with("Being built: ")));
}

#[test]
fn residence_card_has_no_staff_line_and_takes_the_highest_level() {
    let mut camp = camp();
    let first = order(&mut camp, "residence_1");
    finish(&mut camp, first);
    let mut second = camp.orders[0].clone();
    second.id = first + 1;
    second.blueprint.name = "residence_2".into();
    second.done = false;
    camp.orders.push(second);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence, level 1".to_owned(), format!("Waiting for a builder (order #{})", first + 1)]);
    finish(&mut camp, first + 1);
    assert_eq!(english(&hut_card(&camp, HUT)), ["Residence, level 2"]);
    let mut gone = camp.orders[1].clone();
    gone.id = first + 2;
    gone.kind = construction::Kind::Remove;
    camp.orders.push(gone);
    assert!(hut_card(&camp, HUT).is_empty());
}

#[test]
fn block_card_toggles() {
    let (mut camp, mut grid) = camp_with_rooms(&[]);
    let bounds = grid.hut(0);
    camp.rt.rooms.rooms = scan(&grid, bounds, Hint::default(), 1).unwrap().rooms;
    let at = [2, 64, 2];
    camp.workplaces.push(Workplace { id: 99, work: Work::Smith, tier: 1, origin: at, rot: 0, station: at, upgrading: None, style: None, building: String::new() });
    let card = |building, room| english(&block_card(&camp, at, BlockShow { building, room }));
    let (all, no_building, no_room) = (card(true, true), card(false, true), card(true, false));
    assert!(card(false, false).is_empty(), "{:?}", card(false, false));
    assert_eq!(all, [no_room.clone(), no_building.clone()].concat());
    assert_eq!(no_room[0], "Smith hut, level 1");
    assert!(no_building[0].starts_with("Room: "), "{no_building:?}");
}

#[test]
fn health_line_only_for_a_wounded_colonist_on_its_feet() {
    let mut camp = camp();
    let id = camp.recruit(11, "Ada", 0).unwrap();
    assert!(health_line(&camp, &camp.colonists[0]).is_none());
    let torso = camp.colonists[0].body.find(Kind::Torso, Side::Center).unwrap();
    camp.colonists[0].body.hurt(torso, 12.0, Damage::Blunt);
    let want = format!("Health {:.0}%%", camp.colonists[0].body.health_fraction() * 100.0);
    assert_eq!(health_line(&camp, &camp.colonists[0]).unwrap().to_english(), want);
    camp.rt.downed.push(id);
    assert!(health_line(&camp, &camp.colonists[0]).is_none());
}

#[test]
fn animal_jade_lines_show_owner_orders_training_downing_and_keep_damage() {
    let mut data = AnimalData { owner: Some(Owner::Colony(7)), order: Order::Follow, training: [1, 0, 0, 0], bonded: Some(MasterRef::Colonist(2)), food: 0.5, down_until: 140, ..Default::default() };
    data.body = Some(test_animal_body());
    let def = crate::core::animals::data::AnimalDef { body_size: Some(1.0), hunger: Some(0.5), ..Default::default() };
    let output = animal_lines(Flags { downed: true, ..Flags::default() }, &data, Some(&def), Some("Dawn"), Some("Ada"), true, true, 100);
    let text: Vec<_> = output.iter().map(crate::core::line::Line::to_english).collect();
    assert_eq!(text[0], "Downed, wakes in 2 s");
    assert!(text.iter().any(|line| line == "Tamed: Dawn"));
    assert!(text.iter().any(|line| line == "Order: Follow"));
    assert!(text.iter().any(|line| line == "Trained: Obedience 1/3"));
    assert!(text.iter().any(|line| line.starts_with("Health ")));
    assert!(text.iter().any(|line| line == "Bonded to Ada"));
    assert!(text.iter().any(|line| line == "Fed"));
}

#[test]
fn animal_jade_hides_colony_details_without_visibility() {
    let data = AnimalData { owner: Some(Owner::Colony(7)), training: [2, 0, 0, 0], ..Default::default() };
    let text: Vec<_> = animal_lines(Flags::default(), &data, None, None, None, false, false, 0).iter().map(crate::core::line::Line::to_english).collect();
    assert!(!text.iter().any(|line| line.starts_with("Trained:")));
    assert!(!text.iter().any(|line| line.starts_with("Order:")));
    assert!(!text.iter().any(|line| line.starts_with("Tamed:")));
}

#[test]
fn animal_jade_shows_wildness_only_for_wild_animals_with_a_definition() {
    let def = crate::core::animals::data::AnimalDef { wildness: Some(0.35), min_handling: Some(6), ..Default::default() };
    let text = |data: &AnimalData, definition| animal_lines(Flags::default(), data, definition, None, None, false, false, 0).iter().map(crate::core::line::Line::to_english).collect::<Vec<_>>();
    assert_eq!(text(&AnimalData::default(), Some(&def)), ["Wildness 35%%, handling 6"]);
    assert!(text(&AnimalData::default(), None).is_empty());
    let owned = AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() };
    assert!(text(&owned, Some(&def)).is_empty());

    let untouched = card_data(None, Some(&def), false, false).expect("a wild animal with nothing saved still has a card");
    let mad: Vec<_> = animal_lines(Flags { mad: true, ..Flags::default() }, &untouched, Some(&def), None, None, false, false, 0).iter().map(crate::core::line::Line::to_english).collect();
    assert_eq!(mad, ["Wildness 35%%, handling 6", "Provoked"]);
    assert_eq!(card_data(Some(owned.clone()), None, false, false), Some(owned));
}

#[test]
fn animal_jade_gives_no_card_to_pets_or_excluded_kinds_with_nothing_saved() {
    use crate::core::animals::data::{AnimalDef, unlisted};
    let excluded = unlisted("butterflies:butterfly", false, true, true);
    assert_eq!(card_data(None, excluded.as_ref(), false, true), None, "an excluded kind has no card, mad or not");
    let tameable = AnimalDef::default();
    assert_eq!(card_data(None, Some(&tameable), true, false), None, "someone else's pet");
    assert_eq!(card_data(None, Some(&tameable), true, true), None);
    let own_mods = AnimalDef { tameable: Some(false), ..Default::default() };
    assert_eq!(card_data(None, Some(&own_mods), false, false), None, "a kind Foundry cannot tame");
    assert!(card_data(None, Some(&own_mods), false, true).is_some(), "but its madness shows");
}

#[test]
fn animal_jade_calls_no_pet_or_untamable_animal_wild() {
    let def = crate::core::animals::data::AnimalDef { wildness: Some(0.35), min_handling: Some(6), ..Default::default() };
    let fed_pet = AnimalData::default();
    let (kept, wild) = taming_view(Some(&fed_pet), Some(&def), false, || true);
    assert!(kept && wild.is_none(), "a pet tamed the game's way, once the hunger pass saved it");
    assert!(animal_lines(Flags::default(), &fed_pet, wild, None, None, false, false, 0).is_empty());
    let (kept, wild) = taming_view(None, Some(&def), true, || false);
    assert!(!kept && wild.is_none(), "a visitor's llama, a risen zombie or a raid animal");
    assert!(card_data(None, Some(&def), kept, true).is_some(), "but its madness still shows");
    let owned = AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() };
    let (kept, read) = taming_view(Some(&owned), Some(&def), true, || panic!("an owned animal is not looked up"));
    assert!(!kept && read.is_some(), "an owned one keeps its definition for the hunger line");
    assert!(taming_view(None, Some(&def), false, || false).1.is_some(), "a wild one");
}

#[test]
fn animal_jade_shows_no_wildness_for_a_kind_only_its_own_mod_tames_but_keeps_the_other_lines() {
    use crate::core::animals::CorpseState;
    let def = crate::core::animals::data::AnimalDef { tameable: Some(false), wildness: Some(0.35), ..Default::default() };
    let text = |flags: Flags, data: &AnimalData, owner: Option<&str>| animal_lines(flags, data, Some(&def), owner, None, false, false, 100).iter().map(crate::core::line::Line::to_english).collect::<Vec<_>>();
    let mad = Flags { mad: true, ..Flags::default() };
    let untouched = card_data(None, Some(&def), false, true).unwrap();
    assert_eq!(text(mad, &untouched, None), ["Provoked"]);
    let downed = AnimalData { down_until: 140, ..Default::default() };
    assert_eq!(text(Flags { downed: true, ..Flags::default() }, &downed, None), ["Downed, wakes in 2 s"]);
    let dead = AnimalData { corpse: Some(CorpseState::default()), ..Default::default() };
    let lines = text(Flags { corpse: true, ..Flags::default() }, &dead, None);
    assert!(lines.len() == 1 && lines[0].starts_with("Corpse ("), "{lines:?}");
    let tamed = AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() };
    assert_eq!(text(Flags::default(), &tamed, Some("Dawn")), ["Tamed: Dawn"]);
}

fn test_animal_body() -> crate::core::health::CreatureBody {
    use crate::core::health::{CreatureBody, HealthData, QUADRUPED};
    let source = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_health/body/quadruped.json")).unwrap();
    let (data, problems) = HealthData::load([("foundry_settlements", "body/quadruped", source.as_str())]);
    assert!(problems.is_empty());
    let mut body = CreatureBody::from_plan(QUADRUPED, data.plan(QUADRUPED).unwrap(), 1.5);
    body.hit_raw(12.0, false, 7).unwrap();
    body
}

fn mob(f: MobFacts) -> Vec<String> {
    mob_lines(f).iter().map(|l| crate::core::hall::Txt::from(l).english()).collect()
}

#[test]
fn mob_lines_show_each_shipped_state_in_order() {
    assert!(mob(MobFacts::default()).is_empty());
    let all = MobFacts { risen: true, visitor: true, stolen: true, trades: true, colony_golem: false, pack: Some((2, 5)), corpse: false, hive_born: false, passing: true };
    assert_eq!(mob(all), ["Risen", "Pack: 2/5", "Passing through", "Visiting with traders", "Carrying stolen goods", "Trades (right-click)"]);
}

#[test]
fn mob_lines_show_one_state_alone_and_no_pack_without_slots_or_permission() {
    assert_eq!(mob(MobFacts { risen: true, ..Default::default() }), ["Risen"]);
    assert_eq!(mob(MobFacts { visitor: true, ..Default::default() }), ["Visiting with traders"]);
    assert_eq!(mob(MobFacts { passing: true, ..Default::default() }), ["Passing through"]);
    assert_eq!(mob(MobFacts { stolen: true, ..Default::default() }), ["Carrying stolen goods"]);
    assert_eq!(mob(MobFacts { trades: true, ..Default::default() }), ["Trades (right-click)"]);
    assert_eq!(mob(MobFacts { pack: Some((0, 5)), ..Default::default() }), ["Pack: 0/5"]);
    assert!(mob(MobFacts { pack: Some((0, 0)), ..Default::default() }).is_empty());
    assert!(mob(MobFacts { pack: None, ..Default::default() }).is_empty());
}

#[test]
fn a_corpse_keeps_only_what_it_was() {
    let dead = MobFacts { corpse: true, risen: true, visitor: true, stolen: true, trades: true, colony_golem: false, pack: Some((2, 5)), hive_born: false, passing: true };
    assert_eq!(mob(dead), ["Risen"]);
}

#[test]
fn seller_ready_hides_a_shut_or_unusable_trader() {
    let mut data = SellerData { currency: "minecraft:emerald".into(), price: PriceRule::default(), ..Default::default() };
    assert!(seller_ready(None, 100));
    assert!(seller_ready(Some(&data), 100));
    data.closed_until = 200;
    assert!(!seller_ready(Some(&data), 199));
    assert!(seller_ready(Some(&data), 200));
    assert!(!seller_ready(Some(&SellerData::default()), 100));
}

#[test]
fn owner_details_of_a_player_owned_animal_are_for_the_owner_and_ops() {
    let owner = Some(Owner::Player(1));
    assert!(owner_details(owner, 1, false, &[]));
    assert!(owner_details(owner, 2, true, &[]));
    assert!(!owner_details(owner, 2, false, &[]));
}

#[test]
fn owner_details_of_a_colony_animal_follow_the_colony_without_op_bypass() {
    let mut camp = camp();
    camp.owner = 1;
    camp.permissions.set_rank(2, Rank::Friend);
    let camps = [camp];
    let owner = Some(Owner::Colony(camps[0].colony_id));
    assert!(owner_details(owner, 1, false, &camps));
    assert!(owner_details(owner, 2, false, &camps));
    assert!(!owner_details(owner, 3, false, &camps));
    assert!(!owner_details(owner, 3, true, &camps));
    assert!(!owner_details(Some(Owner::Colony(camps[0].colony_id + 1)), 1, true, &camps));
}

#[test]
fn a_wild_animal_has_no_owner_details() {
    assert!(!owner_details(None, 1, true, &[camp()]));
}

#[test]
fn the_passion_line_lists_burning_first_and_is_absent_without_a_passion() {
    use crate::core::passions::{Passion, Passions};
    let mut passions = Passions::default();
    assert!(passion_line(&passions).is_none());
    passions.set(Work::Farm, Passion::Interested);
    assert_eq!(passion_line(&passions).unwrap().to_english(), "Passions: Farmer (interested)");
    passions.set(Work::Cook, Passion::Burning);
    passions.set(Work::Mine, Passion::Interested);
    let line = passion_line(&passions).unwrap();
    let text = line.to_english();
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing in {text}"));
    assert!(at("(burning)") < at("(interested)"), "{text}");
    assert_eq!(text.matches("(interested)").count(), 2);
    assert_eq!(line.key, "message.foundry_settlements.jade_passions");
}

#[test]
fn a_colonist_saved_without_passions_loads_and_shows_the_rolled_line() {
    let mut camp = camp();
    camp.recruit(11, "Ada", 0).unwrap();
    let mut raw: serde_json::Value = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    raw["colonists"][0].as_object_mut().unwrap().remove("passions");
    let loaded = crate::core::camp::decode(&raw.to_string()).unwrap();
    assert!(passion_line(&loaded.colonists[0].passions).is_some());
}
