//! RM4: decor by request - when a colonist asks, what for, where, and how it is met.

use super::*;
use crate::core::decor::{self, Kind, Why};
use crate::core::mind::BuffKind;
use crate::core::modules::{RequestKind, RequestSource, RequestStatus, Scope};
use crate::core::rooms::{Hint, Role, Room, RoomBook, Stats};
use crate::core::screens::{self, Click, Screen};
use crate::core::sculpture::{Material, Size};
use std::collections::{BTreeMap, HashSet};

const NOW: u64 = 2 * decor::DAY;

/// A 5 x 5 floor, 2 high, from `min` up: a bedroom with its bed at `min + (0, 0, 0..1)` and a door at
/// the east wall.
fn bedroom(min: Pos, impressiveness: f32) -> Room {
    let mut cells = HashSet::new();
    for x in min[0]..min[0] + 5 {
        for z in min[2]..min[2] + 5 {
            for y in min[1]..min[1] + 2 {
                cells.insert([x, y, z]);
            }
        }
    }
    Room {
        building: 1,
        role: Role::Bedroom,
        cells: cells.into(),
        floor: 25,
        doors: vec![[min[0] + 5, min[1], min[2] + 2]],
        beds: vec![min, [min[0], min[1], min[2] + 1]],
        cots: vec![],
        tables: vec![],
        chairs: vec![],
        rec: vec![],
        cooking: vec![],
        work: vec![],
        shelves: vec![],
        filth: 0,
        stats: Stats { wealth: 150.0, beauty: 0.0, space: 30.0, cleanliness: 0.0, impressiveness },
        hint: Hint::default(),
        min,
        max: [min[0] + 4, min[1] + 1, min[2] + 4],
        t_c: None,
        thermal: Default::default(),
    }
}

fn book(rooms: Vec<Room>) -> RoomBook {
    let mut b = RoomBook::default();
    b.rooms = rooms;
    b.scans = 1;
    b
}

/// A camp of `n` colonists, each sleeping in a bedroom of their own, 10 blocks apart.
fn camp_of(n: usize, impressiveness: f32, m: &mut Mock) -> Camp {
    let mut camp = camp_with(n, m);
    let mut rooms = Vec::new();
    for k in 0..n {
        let min = [100 * (k as i32 + 1), 64, 0];
        camp.colonists[k].bed = Some(min);
        rooms.push(bedroom(min, impressiveness));
    }
    camp.rt.rooms = book(rooms);
    // Everyone is due.
    for c in &camp.colonists {
        camp.modules.decor.next_ask.insert(c.id.0, 0);
    }
    camp
}

fn open(camp: &Camp) -> Vec<(u32, RequestSource)> {
    camp.modules.board.list(Scope::Kind(RequestKind::Decor)).iter().map(|r| (r.id, r.from)).collect()
}

fn notes(camp: &mut Camp) -> Vec<String> {
    std::mem::take(&mut camp.rt.jail.notes).iter().map(|l| l.to_english()).collect()
}

#[test]
fn a_colonist_asks_when_the_bedroom_gives_nothing_the_need_is_low_or_they_expect_more() {
    let room = |i| bedroom([0, 64, 0], i);
    // (mood, need, impressiveness, camp wealth) -> why
    assert_eq!(decor::why(0, 50.0, &room(10.0), 0.0), Some(Why::Bedroom), "awful bedroom: -2");
    assert_eq!(decor::why(0, 50.0, &room(25.0), 0.0), Some(Why::Bedroom), "dull bedroom: 0 mood");
    assert_eq!(decor::why(0, 50.0, &room(45.0), 0.0), None, "a decent bedroom is content");
    assert_eq!(decor::why(0, 34.0, &room(45.0), 0.0), Some(Why::Beauty), "beauty need under neutral");
    assert_eq!(decor::why(0, 35.0, &room(45.0), 0.0), None, "neutral is fine");
    // High expectations: a good mood in a rich camp whose bedroom lags.
    assert_eq!(decor::why(40, 50.0, &room(45.0), 4000.0), Some(Why::Expects));
    assert_eq!(decor::why(10, 50.0, &room(45.0), 4000.0), None, "not in a good mood");
    assert_eq!(decor::why(40, 50.0, &room(70.0), 4000.0), None, "the bedroom meets what a 3000-wealth camp expects");
    assert_eq!(decor::why(40, 50.0, &room(45.0), 1000.0), None, "a poor camp expects nothing");
    // The cause order: the bedroom first.
    assert_eq!(decor::why(40, 10.0, &room(10.0), 9000.0), Some(Why::Bedroom));
}

#[test]
fn expectations_rise_with_the_camps_wealth() {
    assert_eq!(decor::expected(0.0), 0.0);
    assert_eq!(decor::expected(1499.0), 0.0);
    assert_eq!(decor::expected(1500.0), 40.0);
    assert_eq!(decor::expected(3000.0), 65.0);
    assert_eq!(decor::expected(6000.0), 85.0);
    assert_eq!(decor::expected(50_000.0), 85.0);
}

#[test]
fn the_kind_is_the_cheapest_lift_the_room_still_has_room_for() {
    let room = bedroom([0, 64, 0], 10.0);
    // Every kind lifts the room; a sculpture lifts it by far the most per unit.
    for k in Kind::ALL {
        assert!(decor::gain(&room, k) > 0.0, "{k:?}");
    }
    assert!(decor::gain(&room, Kind::Sculpture) > 5.0 * decor::gain(&room, Kind::PlantPot));
    let mut have = BTreeMap::new();
    let anywhere = |_| true;
    assert_eq!(decor::pick(&room, &have, anywhere), Some(Kind::Sculpture));
    // With a sculpture already there: the pot (4 beauty for 3) beats the carpet (2 for 2).
    have.insert(Kind::Sculpture, 1);
    assert_eq!(decor::pick(&room, &have, anywhere), Some(Kind::PlantPot));
    have.insert(Kind::PlantPot, 2);
    assert_eq!(decor::pick(&room, &have, anywhere), Some(Kind::Carpet));
    have.insert(Kind::Carpet, 2);
    // A better bed only where there is a bed.
    assert_eq!(decor::pick(&room, &have, anywhere), None);
    have.insert(Kind::Bed, 1);
    assert_eq!(decor::pick(&room, &have, anywhere), Some(Kind::Bed));
    // No spot for a kind: the next one.
    assert_eq!(decor::pick(&room, &BTreeMap::new(), |k| k != Kind::Sculpture), Some(Kind::PlantPot));
    assert_eq!(decor::pick(&room, &BTreeMap::new(), |_| false), None);
    // The values come from beauty.rs.
    assert_eq!(Kind::Sculpture.beauty(), 50.0);
    assert_eq!(Kind::PlantPot.beauty(), 4.0);
    assert_eq!(Kind::Carpet.beauty(), 2.0);
}

#[test]
fn the_spot_is_a_free_floor_cell_away_from_door_and_furniture() {
    let room = bedroom([0, 64, 0], 10.0);
    let free = |_| true;
    let p = decor::spot(&room, Kind::Sculpture, &[], &free).unwrap();
    assert_eq!(p[1], 64, "on the floor");
    assert!(room.cells.contains(&p));
    assert!(!room.beds.contains(&p));
    // Not beside the door (east wall, middle).
    assert!(!((p[0] - 5).abs() + (p[2] - 2).abs() <= 1), "{p:?}");
    // Taken cells and cells the world has filled are skipped; a full room has no spot.
    let q = decor::spot(&room, Kind::Sculpture, &[p], &free).unwrap();
    assert_ne!(p, q);
    assert_eq!(decor::spot(&room, Kind::Sculpture, &[], &|c| c != p).unwrap(), q);
    assert_eq!(decor::spot(&room, Kind::Sculpture, &[], &|_| false), None);
    // Deterministic.
    assert_eq!(decor::spot(&room, Kind::Sculpture, &[], &free), Some(p));
    // A bed needs a free neighbour too.
    let b = decor::spot(&room, Kind::Bed, &[], &free).unwrap();
    assert!([[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| room.cells.contains(&[b[0] + d[0], b[1], b[2] + d[1]])));
    assert_eq!(decor::spot(&room, Kind::Bed, &[], &|c| c == p), None, "one free cell is no room for a bed");
}

#[test]
fn a_discontent_colonist_raises_one_request_with_room_and_spot_and_a_chat_line() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    camp.rt.last_tick = Some(NOW);
    decor::tick(&mut camp, &m, NOW);
    let ids = open(&camp);
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].1, RequestSource::Colonist(camp.colonists[0].id));
    let r = camp.modules.board.get(ids[0].0).unwrap().clone();
    assert_eq!((r.kind, r.item.as_str(), r.qty), (RequestKind::Decor, "sculpture", 1));
    assert_eq!(r.reason.line().to_english(), "Wants a sculpture");
    let ask = camp.modules.decor.asks[&r.id].clone();
    assert_eq!((ask.kind, ask.why, ask.expires), (Kind::Sculpture, Why::Bedroom, NOW + decor::EXPIRES));
    assert!(camp.rt.rooms.rooms[0].contains(ask.target) && ask.room == camp.rt.rooms.rooms[0].min);
    let said = notes(&mut camp);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("C0 would like a sculpture in their bedroom"), "{said:?}");
    // The page shows the room, the spot and why.
    let lore: Vec<String> = decor::lore(&camp, &r).iter().map(|l| l.to_english()).collect();
    let at = format!("{} {} {}", ask.target[0], ask.target[1], ask.target[2]);
    assert!(lore[0].contains("C0's bedroom") && lore[0].contains(&at), "{lore:?}");
    assert!(lore[1].contains("bedroom does nothing") && lore[2].contains("5 more days") && lore[3].contains("order it made"), "{lore:?}");
    // The same colonist doesn't ask twice, today or tomorrow before the next look.
    decor::tick(&mut camp, &m, NOW + 100);
    assert_eq!(open(&camp).len(), 1);
    assert!(notes(&mut camp).is_empty());
    assert_eq!(camp.modules.decor.next_ask[&camp.colonists[0].id.0], NOW + decor::DAY);
    decor::tick(&mut camp, &m, NOW + decor::DAY + 5);
    assert_eq!(open(&camp).len(), 1, "an open request is not duplicated");
}

#[test]
fn a_content_colonist_asks_for_nothing() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 90.0, &mut m);
    decor::tick(&mut camp, &m, NOW);
    assert!(open(&camp).is_empty());
    assert!(notes(&mut camp).is_empty());
    // The look still happened: the next one is a day on.
    assert_eq!(camp.modules.decor.next_ask[&camp.colonists[0].id.0], NOW + decor::DAY);
    // A low beauty need asks even in a decent bedroom; prisoners and the sick don't ask.
    camp.rt.rooms.rooms[0].stats.impressiveness = 45.0;
    camp.colonists[0].room_mood.beauty_need = 10.0;
    camp.colonists[0].sick = true;
    decor::tick(&mut camp, &m, NOW + 2 * decor::DAY);
    assert!(open(&camp).is_empty(), "the sick are left alone");
    camp.colonists[0].sick = false;
    decor::tick(&mut camp, &m, NOW + 3 * decor::DAY);
    let id = open(&camp)[0].0;
    assert_eq!(camp.modules.decor.asks[&id].why, Why::Beauty);
    // Not a bedroom (a barracks), or no bed: nothing.
    let mut m2 = Mock::default();
    let mut c2 = camp_of(1, 10.0, &mut m2);
    c2.rt.rooms.rooms[0].role = Role::Barracks;
    decor::tick(&mut c2, &m2, NOW);
    assert!(open(&c2).is_empty());
    c2.rt.rooms.rooms[0].role = Role::Bedroom;
    c2.colonists[0].bed = None;
    c2.modules.decor.next_ask.insert(c2.colonists[0].id.0, 0);
    decor::tick(&mut c2, &m2, NOW);
    assert!(open(&c2).is_empty());
}

#[test]
fn at_most_three_decor_requests_are_open() {
    let mut m = Mock::default();
    let mut camp = camp_of(5, 10.0, &mut m);
    decor::tick(&mut camp, &m, NOW);
    assert_eq!(open(&camp).len(), decor::MAX_OPEN);
    assert_eq!(notes(&mut camp).len(), 3);
    // Each asks from their own bedroom, at their own spot.
    let targets: Vec<Pos> = camp.modules.decor.asks.values().map(|a| a.target).collect();
    assert_eq!(targets.iter().collect::<HashSet<_>>().len(), 3);
    // The other two are still due and ask once a place frees up.
    let first = open(&camp)[0].0;
    camp.modules.board.cancel(first, NOW + 10).unwrap();
    decor::tick(&mut camp, &m, NOW + 100);
    assert_eq!(open(&camp).len(), 3, "a slot freed, another colonist asked");
}

#[test]
fn placing_the_wanted_block_in_the_room_fulfils_it_with_thanks_and_a_two_day_bump() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    // A carpet already lies there: it doesn't count.
    camp.modules.decor.next_ask.insert(camp.colonists[0].id.0, 0);
    block(&mut m, [101, 64, 3], "minecraft:red_carpet");
    // Make the sculpture impossible so the request is for a pot, then check the baseline of the pot.
    block(&mut m, [101, 64, 1], "minecraft:flower_pot");
    block(&mut m, [101, 64, 4], "foundry_settlements:sculpture_small");
    decor::tick(&mut camp, &m, NOW);
    let id = open(&camp)[0].0;
    let ask = camp.modules.decor.asks[&id].clone();
    assert_eq!(ask.kind, Kind::PlantPot, "a sculpture stands already, the pot is next");
    assert_eq!(ask.baseline.values().sum::<u32>(), 1, "the pot that was there");
    notes(&mut camp);
    // Nothing new yet.
    decor::tick(&mut camp, &m, NOW + 200);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Open);
    // The player sets a pot where they like in that room.
    block(&mut m, [103, 64, 3], "minecraft:flower_pot");
    decor::tick(&mut camp, &m, NOW + 300);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Fulfilled);
    assert!(!camp.modules.decor.asks.contains_key(&id));
    let said = notes(&mut camp);
    assert!(said.len() == 1 && said[0].contains("C0 thanks you for a plant pot in their bedroom"), "{said:?}");
    let buff = camp.colonists[0].mind.buffs.iter().find(|b| b.kind == BuffKind::Decor).unwrap();
    assert_eq!((buff.amount, buff.until), (4, NOW + 300 + 2 * decor::DAY), "+4 Foundry mood points for two days");
    assert_eq!(decor::BUMP, 2 * crate::core::room_mood::SCALE, "the colony sim's +2 on the doubled scale");
    assert_eq!(camp.colonists[0].mind.mood_effect(NOW + 300), 4);
    assert_eq!(camp.colonists[0].mind.mood_effect(NOW + 300 + 2 * decor::DAY), 0, "it ends");
    // The colonist rests before asking again, and thanks don't stack.
    assert_eq!(camp.modules.decor.next_ask[&camp.colonists[0].id.0], NOW + 300 + decor::COOLDOWN);
    decor::tick(&mut camp, &m, NOW + 300 + decor::COOLDOWN);
    assert_eq!(open(&camp).len(), 1, "the room is still dull: a new ask");
}

#[test]
fn a_replaced_bed_of_another_colour_counts_and_a_block_outside_the_room_does_not() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    // Fill the limits so the better bed is the only thing left to ask for.
    block(&mut m, [101, 64, 4], "foundry_settlements:sculpture_small");
    block(&mut m, [102, 64, 4], "minecraft:flower_pot");
    block(&mut m, [103, 64, 4], "minecraft:flower_pot");
    block(&mut m, [104, 64, 4], "minecraft:white_carpet");
    block(&mut m, [104, 64, 3], "minecraft:red_carpet");
    block(&mut m, [100, 64, 0], "minecraft:white_bed");
    decor::tick(&mut camp, &m, NOW);
    let id = open(&camp)[0].0;
    assert_eq!(camp.modules.decor.asks[&id].kind, Kind::Bed);
    assert_eq!(camp.modules.board.get(id).unwrap().reason.line().to_english(), "Wants a better bed");
    // A bed built outside the bedroom is not the answer.
    block(&mut m, [300, 64, 0], "minecraft:red_bed");
    decor::tick(&mut camp, &m, NOW + 200);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Open);
    // Swapping the white bed for a red one is.
    block(&mut m, [100, 64, 0], "minecraft:red_bed");
    decor::tick(&mut camp, &m, NOW + 400);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Fulfilled);
}

#[test]
fn an_unmet_request_drops_after_its_days_with_no_penalty() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    camp.colonists[0].mood = 0;
    decor::tick(&mut camp, &m, NOW);
    let id = open(&camp)[0].0;
    notes(&mut camp);
    decor::tick(&mut camp, &m, NOW + decor::EXPIRES - 1);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Open);
    decor::tick(&mut camp, &m, NOW + decor::EXPIRES);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Cancelled);
    assert!(camp.modules.decor.asks.is_empty());
    assert!(camp.colonists[0].mind.buffs.iter().all(|b| b.kind != BuffKind::Decor));
    assert_eq!(camp.colonists[0].mind.mood_effect(NOW + decor::EXPIRES), 0, "no penalty, no bump");
    assert!(notes(&mut camp).is_empty(), "no thanks");
    assert_eq!(camp.modules.decor.next_ask[&camp.colonists[0].id.0], NOW + decor::EXPIRES + decor::COOLDOWN);
    // After the rest it may ask again.
    decor::tick(&mut camp, &m, NOW + decor::EXPIRES + decor::COOLDOWN);
    assert_eq!(open(&camp).len(), 1);
}

#[test]
fn a_withdrawn_request_and_a_colonist_who_left_are_forgotten() {
    let mut m = Mock::default();
    let mut camp = camp_of(2, 10.0, &mut m);
    decor::tick(&mut camp, &m, NOW);
    let ids = open(&camp);
    assert_eq!(ids.len(), 2);
    camp.modules.board.cancel(ids[0].0, NOW + 5).unwrap();
    let gone = camp.colonists[1].id;
    camp.colonists.remove(1);
    decor::tick(&mut camp, &m, NOW + 100);
    assert!(camp.modules.decor.asks.is_empty());
    assert!(open(&camp).is_empty());
    assert!(camp.colonists[0].mind.buffs.iter().all(|b| b.kind != BuffKind::Decor), "withdrawing earns no thanks");
    let _ = gone;
}

#[test]
fn a_sculpture_is_ordered_from_the_sculptors_into_the_rooms_spot() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    decor::tick(&mut camp, &m, NOW);
    let id = open(&camp)[0].0;
    let target = camp.modules.decor.asks[&id].target;
    // No sculptor's table: the player is told and nothing is ordered.
    let e = decor::order(&mut camp, id).unwrap_err().to_english();
    assert!(e.contains("sculptor's table"), "{e}");
    assert!(camp.studio.orders.is_empty() && !camp.modules.decor.asks[&id].ordered);
    camp.rt.sculpt_tables.push([2, 64, 2]);
    let ok = decor::order(&mut camp, id).unwrap().to_english();
    assert!(ok.contains("sculpture is ordered for C0's bedroom"), "{ok}");
    let o = camp.studio.orders[0].clone();
    assert_eq!((o.size, o.material, o.at, o.about), (Size::Small, Material::Wood, Some(target), Some(camp.colonists[0].id)));
    assert!(camp.modules.decor.asks[&id].ordered);
    assert!(decor::order(&mut camp, id).unwrap_err().to_english().contains("already"));
    assert_eq!(camp.studio.orders.len(), 1);
    // The sculptor sets it down at that spot, not on open ground.
    stock(&mut m, "minecraft:oak_planks", 20);
    camp.rt.stockpiles = vec![STOCK];
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.stage_sculpt(0, o.id, [2, 64, 2], &m, &Counts::new(), &mut stages, &mut reserved).unwrap();
    let placed = stages.iter().find_map(|s| match &s.action {
        jobs::Action::Place { pos, item, .. } => Some((*pos, item.clone())),
        _ => None,
    });
    assert_eq!(placed, Some((target, Size::Small.block().to_owned())));
    // A spot that has been filled meanwhile falls back to open ground.
    block(&mut m, target, "minecraft:stone");
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.stage_sculpt(0, camp.studio.orders[0].id, [2, 64, 2], &m, &Counts::new(), &mut stages, &mut reserved).unwrap();
    let again = stages.iter().find_map(|s| match &s.action {
        jobs::Action::Place { pos, .. } => Some(*pos),
        _ => None,
    });
    assert!(again.is_some_and(|p| p != target));
}

#[test]
fn a_pot_carpet_or_bed_needs_a_builder_and_is_set_down_by_one() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    block(&mut m, [101, 64, 4], "foundry_settlements:sculpture_small");
    decor::tick(&mut camp, &m, NOW);
    let id = open(&camp)[0].0;
    let ask = camp.modules.decor.asks[&id].clone();
    assert_eq!(ask.kind, Kind::PlantPot);
    // No builder: told so, nothing ordered.
    let e = decor::order(&mut camp, id).unwrap_err().to_english();
    assert!(e.contains("No builder"), "{e}");
    assert!(camp.modules.decor.orders.is_empty() && !camp.modules.decor.asks[&id].ordered);
    // A builder's hut with someone in it.
    camp.workplaces.push(Workplace { id: 9, work: Work::Build, tier: 1, origin: [0, 64, 0], rot: 0, station: [0, 64, 0], upgrading: None, style: None, building: "builder".into() });
    assert!(!decor::has_builder(&camp), "an empty hut is no builder");
    camp.colonists[0].workplace = Some(9);
    assert!(decor::has_builder(&camp));
    let ok = decor::order(&mut camp, id).unwrap().to_english();
    assert!(ok.contains("builder will place a plant pot in C0's bedroom"), "{ok}");
    assert_eq!(camp.modules.decor.orders.len(), 1);
    assert_eq!((camp.modules.decor.orders[0].item.as_str(), camp.modules.decor.orders[0].pos), ("minecraft:flower_pot", ask.target));
    // The job is on the board, as the builder's work, and stages take the item from stock and place it.
    let mut board = Vec::new();
    camp.plan_furnish(&m, &mut board);
    assert_eq!(board.len(), 1);
    assert_eq!((board[0].key.work(), board[0].at), (Work::Build, ask.target));
    assert!(describe(&board[0]).to_english().contains("Place flower pot at"));
    stock(&mut m, "minecraft:flower_pot", 1);
    camp.rt.stockpiles = vec![STOCK];
    let order = camp.modules.decor.orders[0].id;
    let (mut stages, mut reserved) = (Vec::new(), Vec::new());
    camp.stage_furnish(0, order, "minecraft:flower_pot", &m, &Counts::new(), &mut stages, &mut reserved).unwrap();
    assert!(matches!(stages[0].action, jobs::Action::Take { ref item, .. } if item == "minecraft:flower_pot"));
    assert!(matches!(&stages.last().unwrap().action, jobs::Action::Place { pos, item, .. } if *pos == ask.target && item == "minecraft:flower_pot"));
    // Without the item in stock the builder waits for it.
    let mut empty = Mock::default();
    empty.containers.insert(STOCK, Counts::new());
    let r = camp.stage_furnish(0, order, "minecraft:flower_pot", &empty, &Counts::new(), &mut Vec::new(), &mut Vec::new());
    assert!(matches!(r, Err(Reason::WaitingFor(_))));
    // Once the block stands (the builder's work, or the player's) the request is met and the order goes.
    block(&mut m, ask.target, "minecraft:flower_pot");
    let mut board = Vec::new();
    camp.plan_furnish(&m, &mut board);
    assert!(board.is_empty(), "the cell is taken");
    decor::tick(&mut camp, &m, NOW + 300);
    assert_eq!(camp.modules.board.get(id).unwrap().status, RequestStatus::Fulfilled);
    assert!(camp.modules.decor.orders.is_empty());
    // An order whose request ended can't be staged any more.
    assert!(camp.stage_furnish(0, order, "minecraft:flower_pot", &m, &Counts::new(), &mut Vec::new(), &mut Vec::new()).is_err());
}

#[test]
fn the_requests_page_shows_decor_and_the_clicks_order_or_dismiss_it() {
    let mut m = Mock::default();
    let mut camp = camp_of(2, 10.0, &mut m);
    camp.rt.last_tick = Some(NOW);
    decor::tick(&mut camp, &m, NOW);
    notes(&mut camp);
    let ids = open(&camp);
    let (view, _) = crate::core::ui::build::view(&camp, Screen::Requests, camp.owner, &screens::Live::default(), 0).unwrap();
    let crate::core::ui::view::Body::Requests(q) = view.body else { panic!("the requests window") };
    assert!(q.rows.iter().all(|r| r.decor), "decor asks are ordered, not handed in");
    let why = format!("{:?}", q.rows[0].reason);
    assert!(why.contains("decor_where") && !why.contains("decor_click"), "{why}");
    // Left click orders it: without a table the owner gets the reason in chat.
    assert!(decor::is_decor(&camp, ids[0].0));
    screens::apply(&mut camp, Screen::Requests, &Click::Request(ids[0].0), false);
    let said = notes(&mut camp);
    assert!(said.len() == 1 && said[0].contains("sculptor's table"), "{said:?}");
    assert_eq!(camp.modules.board.get(ids[0].0).unwrap().status, RequestStatus::Open, "never fulfilled by the click");
    camp.rt.sculpt_tables.push([2, 64, 2]);
    screens::apply(&mut camp, Screen::Requests, &Click::Request(ids[0].0), false);
    assert!(notes(&mut camp)[0].contains("is ordered for"));
    assert_eq!(camp.studio.orders.len(), 1);
    // Right click dismisses it.
    screens::apply(&mut camp, Screen::Requests, &Click::Request(ids[1].0), true);
    assert_eq!(camp.modules.board.get(ids[1].0).unwrap().status, RequestStatus::Cancelled);
    // An ordinary request still hands in on a left click.
    let other = camp.modules.board.raise(RequestSource::Hut(1), RequestKind::Item, "minecraft:coal", 2, crate::core::modules::Reason::Lacks, NOW).unwrap();
    assert!(!decor::is_decor(&camp, other));
    screens::apply(&mut camp, Screen::Requests, &Click::Request(other), false);
    assert_eq!(camp.modules.board.get(other).unwrap().status, RequestStatus::Fulfilled);
}

#[test]
fn the_modules_tick_runs_decor_even_without_a_stockpile_and_old_saves_load() {
    let mut m = Mock::default();
    let mut camp = camp_of(1, 10.0, &mut m);
    camp.rt.stockpiles.clear();
    crate::core::modules::tick(&mut camp, &m, NOW);
    assert_eq!(open(&camp).len(), 1);
    // The state round-trips, and a save without it loads with none.
    let json = serde_json::to_value(&camp.modules).unwrap();
    let back: crate::core::modules::Modules = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, camp.modules);
    let mut old = json;
    old.as_object_mut().unwrap().remove("decor");
    let loaded: crate::core::modules::Modules = serde_json::from_value(old).unwrap();
    assert!(loaded.decor.asks.is_empty() && loaded.decor.orders.is_empty());
    // A sculpture order saved before RM4 has no spot.
    let order: crate::core::sculpture::Order = serde_json::from_str(r#"{"id":1,"about":null,"size":"Small","material":"Wood"}"#).unwrap();
    assert_eq!(order.at, None);
}

#[test]
fn every_decor_line_is_translated() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let en: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(&read("assets/foundry_settlements/lang/de_de.json")).unwrap();
    let src = read("src/core/decor.rs");
    let mut keys = 0;
    for part in src.split("line!(\"").skip(1) {
        let key = part.split('"').next().unwrap();
        assert!(en.get(key).is_some() && de.get(key).is_some(), "{key}");
        keys += 1;
    }
    assert!(keys >= 18, "{keys}");
    assert!(en.get("job.foundry_settlements.furnish").is_some() && de.get("job.foundry_settlements.furnish").is_some());
    // Every kind has a phrase and a distinct key.
    let keys: HashSet<_> = Kind::ALL.iter().map(|k| k.key()).collect();
    assert_eq!(keys.len(), 4);
    for k in Kind::ALL {
        assert_eq!(Kind::parse(k.key()), Some(k));
        assert_eq!(k.phrase().to_english(), k.english());
    }
}
