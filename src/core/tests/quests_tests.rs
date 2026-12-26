//! QUESTS (#913, #914): the board's life, its places in the wild, every kind's ending, rewards and rights.

use super::captive_quests_tests::QuestWorld;
use super::super::*;
use super::super::camp::Camp;
use super::super::caravan::{CaravanState, Purpose};
use super::super::factions::FactionBook;
use super::super::permissions::Rank;
use super::super::quest_sites::{self as sites, BUFFER, HALF, SITE_MASK, SPACING};
use super::super::quests::{self, Curse, Kind, MAST_COLD, Quest, Reward, State, Type};
use super::super::scheduler::Cap;
use super::super::screens::{Click, Live, Screen};
use super::super::timing::MC_DAY;
use super::super::traders::SILVER;
use super::super::ui::{build, registry};

const OWNER: u128 = 0xBB00_0001;
const OFFICER: u128 = 0xBB00_0003;
const MEMBER: u128 = 0xBB00_0004;
const STRANGER: u128 = 0xBB00_0005;
const STOCK: Pos = [2, 64, 0];
const NOW: u64 = 30 * MC_DAY;

fn setup() -> (Camp, QuestWorld) {
    let mut camp = Camp::new(OWNER, "Oakhaven", [0, 64, 0]);
    camp.colony_id = 1;
    camp.hall = Some([0, 64, 0]);
    camp.rt.last_tick = Some(NOW);
    camp.rt.stockpiles.push(STOCK);
    camp.permissions.set_rank(OFFICER, Rank::Officer);
    camp.permissions.set_rank(MEMBER, Rank::Member);
    camp.factions = FactionBook::new(3);
    for k in 0..4 {
        camp.recruit(0x1000 + k, &format!("P{k}"), 100).unwrap();
    }
    let mut w = QuestWorld::default();
    w.time = NOW;
    w.stock.insert(STOCK, Counts::new());
    (camp, w)
}

/// The first quest of `kind` some seed offers.
fn offered(camp: &mut Camp, w: &QuestWorld, kind: Type) -> u32 {
    (0..64).find_map(|seed| quests::offer(camp, w, kind, NOW, seed)).unwrap_or_else(|| panic!("no {kind:?}"))
}

fn accepted(camp: &mut Camp, w: &QuestWorld, kind: Type) -> u32 {
    let id = offered(camp, w, kind);
    if kind != Type::Mast {
        quests::accept(camp, id, OWNER).unwrap();
    }
    id
}

fn quest(camp: &Camp, id: u32) -> &Quest {
    camp.quest_board.get(id).unwrap()
}

fn spot(camp: &Camp, id: u32) -> Pos {
    quest(camp, id).site.as_ref().unwrap().pos
}

fn go(w: &mut QuestWorld, player: u128, to: Pos) {
    w.players.insert(player, traders::centre(to));
}

fn pass(camp: &mut Camp, w: &mut QuestWorld, now: u64) {
    w.time = now;
    camp.rt.last_tick = Some(now);
    quests::pass(camp, w, now);
}

fn kill_guards(camp: &mut Camp) {
    for g in camp.outpost_sites.iter().flat_map(|s| s.guard_entities.clone()).collect::<Vec<_>>() {
        assert!(prison_camp::on_guard_died(camp, g));
    }
}

fn notes(camp: &Camp) -> Vec<&'static str> {
    camp.rt.jail.notes.iter().map(|n| n.key.rsplit('.').next().unwrap()).collect()
}

fn goodwill(camp: &Camp, id: u8) -> f32 {
    camp.factions.get(id).unwrap().goodwill
}

fn won(camp: &Camp, id: u32) -> bool {
    quest(camp, id).state == State::Won { choice: None }
}

#[test]
fn offers_come_now_and_then_and_lapse() {
    let (mut camp, mut w) = setup();
    pass(&mut camp, &mut w, NOW);
    let first = camp.quest_board.next_offer_at;
    assert!(camp.quest_board.list.is_empty() && first >= NOW + quests::OFFER_GAP.min && first <= NOW + quests::OFFER_GAP.max);
    pass(&mut camp, &mut w, first - 1);
    assert!(camp.quest_board.list.is_empty());
    pass(&mut camp, &mut w, first);
    assert_eq!(camp.quest_board.list.len(), 1);
    assert!(camp.quest_board.next_offer_at >= first + quests::OFFER_GAP.min);

    let (mut camp, mut w) = setup();
    let id = offered(&mut camp, &w, Type::Stash);
    let until = quest(&camp, id).until;
    assert!((NOW + 2 * MC_DAY..=NOW + 4 * MC_DAY).contains(&until));
    camp.quest_board.next_offer_at = u64::MAX;
    pass(&mut camp, &mut w, until - 1);
    assert_eq!(camp.quest_board.list.len(), 1);
    camp.rt.last_tick = Some(until);
    assert!(quests::accept(&mut camp, id, OWNER).is_err(), "too late");
    pass(&mut camp, &mut w, until);
    assert!(camp.quest_board.list.is_empty());
    assert!(notes(&camp).contains(&"quest_lapsed"));
}

#[test]
fn a_months_offers_stay_within_the_limits() {
    let (mut camp, mut w) = setup();
    let mut kinds = std::collections::BTreeSet::new();
    for t in (NOW..NOW + 90 * MC_DAY).step_by(200) {
        pass(&mut camp, &mut w, t);
        let b = &camp.quest_board;
        assert!(b.list.iter().filter(|q| q.state == State::Offered).count() <= quests::MAX_OFFERS);
        assert!(quests::under_way(&camp) <= camp.cap_of(Cap::Quests) as usize);
        for q in &b.list {
            assert!(q.rewards.len() >= 2 && !q.rewards[0].items.is_empty());
            kinds.insert(q.kind.of().key());
        }
    }
    assert!(kinds.len() >= 6, "{kinds:?}");
}

#[test]
fn only_the_owner_and_officers_answer() {
    let (mut camp, w) = setup();
    let id = offered(&mut camp, &w, Type::Trade);
    for who in [MEMBER, STRANGER] {
        for refused in [
            quests::accept(&mut camp, id, who),
            quests::decline(&mut camp, id, who),
            quests::claim(&mut camp, id, 0, who),
            quests::send_courier(&mut camp, id, ColonistId(1), who),
        ] {
            assert_eq!(refused.unwrap_err().key, "error.foundry_settlements.quest_denied");
        }
    }
    assert_eq!(quest(&camp, id).state, State::Offered);
    quests::accept(&mut camp, id, OFFICER).unwrap();
    assert_eq!(quest(&camp, id).state, State::Active);
    assert!(quests::accept(&mut camp, id, OWNER).is_err(), "once is enough");
}

#[test]
fn the_tab_shows_everything_and_presses_need_the_rank() {
    let (mut camp, w) = setup();
    let trade = offered(&mut camp, &w, Type::Trade);
    let stash = offered(&mut camp, &w, Type::Stash);
    let owner = registry::tab_id(ui::quests::TAB.id).unwrap();
    let screen = Screen::Tab { window: registry::Window::Colony, target: 0, tab_id: registry::id_of(&ui::quests::TAB) };
    let press = |camp: &mut Camp, player, code, arg| screens::apply_by(camp, player, screen, &Click::Custom { owner, code, arg }, false, &|_, _, _| None);
    let clicks = |camp: &Camp, viewer| {
        let rows = build::view(camp, screen, viewer, &Live::default(), 0).unwrap().1.rows;
        rows.into_iter().filter(|c| matches!(c, Click::Custom { .. })).collect::<Vec<_>>()
    };
    let shown = clicks(&camp, OWNER);
    for code in [ui::quests::ACCEPT, ui::quests::DECLINE] {
        for arg in [trade, stash] {
            assert!(shown.contains(&Click::Custom { owner, code, arg }), "{shown:?}");
        }
    }
    press(&mut camp, MEMBER, ui::quests::ACCEPT, trade);
    press(&mut camp, MEMBER, ui::quests::DECLINE, stash);
    assert!(camp.quest_board.list.iter().all(|q| q.state == State::Offered));
    press(&mut camp, OFFICER, ui::quests::ACCEPT, trade);
    press(&mut camp, OWNER, ui::quests::DECLINE, stash);
    assert_eq!(quest(&camp, trade).state, State::Active);
    assert!(camp.quest_board.get(stash).is_none());
    let who = camp.colonists[0].id;
    let send = Click::Custom { owner, code: ui::quests::COURIER | trade as u16, arg: who.0 };
    assert!(clicks(&camp, OWNER).contains(&send));
    press(&mut camp, MEMBER, ui::quests::COURIER | trade as u16, who.0);
    assert!(camp.rt.quests.couriers.is_empty());
    press(&mut camp, OWNER, ui::quests::COURIER | trade as u16, who.0);
    assert_eq!(camp.rt.quests.couriers, vec![(trade, who)]);
}

#[test]
fn the_cap_counts_captive_quests_too() {
    let (mut camp, w) = setup();
    captive_quests::force_stranger(&mut camp, &w, NOW).unwrap();
    let a = offered(&mut camp, &w, Type::Stash);
    let b = offered(&mut camp, &w, Type::Trade);
    quests::accept(&mut camp, a, OWNER).unwrap();
    assert_eq!(quests::accept(&mut camp, b, OWNER).unwrap_err().key, "error.foundry_settlements.quest_cap");
    assert!((0..32).all(|s| quests::offer(&mut camp, &w, Type::Mast, NOW, s).is_none()), "a mast starts at once, so it needs room");
    camp.set_cap(Cap::Quests, Some(3));
    quests::accept(&mut camp, b, OWNER).unwrap();
}

fn off_land(heart: Pos, radius: i32, p: Pos) -> i32 {
    let side = |h: i32, p: i32| ((h.div_euclid(16) - radius) * 16 - p).max(p - ((h.div_euclid(16) + radius) * 16 + 15));
    side(heart[0], p[0]).max(side(heart[2], p[2]))
}

#[test]
fn places_keep_clear_of_forty_settlements_and_of_each_other() {
    let halls: Vec<Pos> = (0..40).map(|k| [(k % 8) * 260, 64, (k / 8) * 260]).collect();
    let mut spots: Vec<Vec<Pos>> = vec![Vec::new(); halls.len()];
    let mut placed = 0;
    for (i, hall) in halls.iter().enumerate() {
        let (mut camp, w) = setup();
        (camp.hall, camp.center) = (Some(*hall), *hall);
        camp.rt.caravan.claims = halls.iter().filter(|h| *h != hall).map(|h| (*h, camp.claim_radius)).collect();
        camp.rt.quests.elsewhere.spots = spots.concat();
        for kind in [Type::Stash, Type::Vein] {
            placed += usize::from((0..8).any(|s| quests::offer(&mut camp, &w, kind, NOW, s).is_some()));
        }
        spots[i] = camp.quest_board.spots();
        for p in &spots[i] {
            assert!(halls.iter().all(|h| off_land(*h, camp.claim_radius, *p) >= BUFFER + HALF), "{p:?}");
        }
        if i == 0 {
            assert_eq!(placed, 2);
        }
    }
    let all = spots.concat();
    assert!(all.len() <= rules::Rules::default().cap_quest_sites as usize);
    for (i, a) in all.iter().enumerate() {
        assert!(all[..i].iter().all(|b| (a[0] - b[0]).abs().max((a[2] - b[2]).abs()) >= SPACING));
    }
}

#[test]
fn the_servers_cap_stops_places_but_not_errands() {
    let (mut camp, w) = setup();
    camp.rt.rules.cap_quest_sites = 3;
    camp.rt.quests.elsewhere.spots = vec![[9_000, 64, 0]; 3];
    assert!((0..32).all(|s| quests::offer(&mut camp, &w, Type::Stash, NOW, s).is_none()));
    offered(&mut camp, &w, Type::Trade);
    camp.rt.quests.elsewhere.spots.pop();
    offered(&mut camp, &w, Type::Stash);
}

#[test]
fn an_outpost_is_built_fought_and_taken_down() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Outpost);
    let at = spot(&camp, id);
    pass(&mut camp, &mut w, NOW + 200);
    assert!(camp.outpost_sites.is_empty(), "nobody is near");
    go(&mut w, STRANGER, at);
    pass(&mut camp, &mut w, NOW + 400);
    assert!(quest(&camp, id).site.as_ref().unwrap().built);
    let site = camp.outpost_sites[0].clone();
    assert_eq!(site.record_id, SITE_MASK | id);
    assert!(site.captive_entity.is_none() && (2..=10).contains(&site.guard_entities.len()));
    assert!(prison_camp::is_known_entity(std::slice::from_ref(&camp), site.guard_entities[0]));
    pass(&mut camp, &mut w, NOW + 600);
    assert_eq!(quest(&camp, id).state, State::Active, "the guards stand");
    kill_guards(&mut camp);
    pass(&mut camp, &mut w, NOW + 800);
    assert_eq!(quest(&camp, id).state, State::Active, "none of ours came");
    go(&mut w, MEMBER, at);
    pass(&mut camp, &mut w, NOW + 1_000);
    assert!(won(&camp, id));
    assert!(camp.outpost_sites.is_empty());
    prison_camp::restore_ruins(&mut camp, &mut w);
    assert!(camp.ruins.is_empty());
    assert!(site.blocks.iter().all(|b| w.blocks[&b.pos].0 == b.block), "the ground is as it was");
    assert_eq!(quests::under_way(&camp), 0);
}

#[test]
fn a_stash_leaves_its_goods_to_those_who_reach_it() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Stash);
    let at = spot(&camp, id);
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    let guards = camp.outpost_sites[0].guard_entities.len();
    assert!((2..=6).contains(&guards));
    kill_guards(&mut camp);
    pass(&mut camp, &mut w, NOW + 400);
    assert!(won(&camp, id));
    assert_eq!(w.dropped.len(), 1);
}

#[test]
fn time_up_takes_a_place_down_once_everybody_left() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Outpost);
    let (at, until, asker) = (spot(&camp, id), quest(&camp, id).until, quest(&camp, id).asker.unwrap());
    assert!((NOW + 2 * MC_DAY..=NOW + 6 * MC_DAY).contains(&until));
    camp.quest_board.next_offer_at = u64::MAX;
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    let guards = w.guards.len();
    assert!(guards > 0);
    pass(&mut camp, &mut w, until + 200);
    assert_eq!(quest(&camp, id).state, State::Active, "the fight goes on");
    let before = goodwill(&camp, asker);
    w.players.clear();
    pass(&mut camp, &mut w, until + 400);
    assert!(camp.quest_board.list.is_empty() && camp.outpost_sites.is_empty() && w.guards.is_empty());
    assert!(goodwill(&camp, asker) < before);
    assert!(notes(&camp).contains(&"quest_failed"));
    prison_camp::restore_ruins(&mut camp, &mut w);
    assert!(camp.ruins.is_empty());
}

#[test]
fn giving_up_clears_the_place_and_declining_costs_nothing() {
    let (mut camp, mut w) = setup();
    camp.quest_board.next_offer_at = u64::MAX;
    let id = accepted(&mut camp, &w, Type::Outpost);
    let (at, asker) = (spot(&camp, id), quest(&camp, id).asker.unwrap());
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    quests::decline(&mut camp, id, OWNER).unwrap();
    assert_eq!(quests::under_way(&camp), 0);
    let before = goodwill(&camp, asker);
    pass(&mut camp, &mut w, NOW + 400);
    assert!(camp.quest_board.list.is_empty() && camp.outpost_sites.is_empty() && w.guards.is_empty());
    assert!(goodwill(&camp, asker) < before);
    let id = offered(&mut camp, &w, Type::Stash);
    let all: Vec<f32> = camp.factions.list.iter().map(|f| f.goodwill).collect();
    quests::decline(&mut camp, id, OWNER).unwrap();
    pass(&mut camp, &mut w, NOW + 600);
    assert_eq!(all, camp.factions.list.iter().map(|f| f.goodwill).collect::<Vec<_>>());
}

#[test]
fn a_place_never_stands_on_somebodys_work_or_new_land() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Outpost);
    let at = spot(&camp, id);
    for dx in -40..=40 {
        for dz in -40..=40 {
            w.blocks.insert([at[0] + dx, 63, at[2] + dz], ("minecraft:oak_planks".into(), Vec::new()));
        }
    }
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    assert!(camp.outpost_sites.is_empty());
    let next = spot(&camp, id);
    assert_ne!(next, at, "it moved on");

    // A settlement founded next to an unbuilt place moves it, one founded on a built place ends the quest.
    camp.rt.caravan.claims = vec![(next, 4)];
    pass(&mut camp, &mut w, NOW + 400);
    let last = spot(&camp, id);
    assert!(off_land(next, 4, last) >= BUFFER + HALF);
    go(&mut w, OWNER, last);
    pass(&mut camp, &mut w, NOW + 600);
    assert!(!camp.outpost_sites.is_empty());
    let before: Vec<f32> = camp.factions.list.iter().map(|f| f.goodwill).collect();
    camp.rt.caravan.claims.push((last, 4));
    pass(&mut camp, &mut w, NOW + 800);
    assert!(camp.quest_board.get(id).is_none() && camp.outpost_sites.is_empty() && w.guards.is_empty());
    assert_eq!(before, camp.factions.list.iter().map(|f| f.goodwill).collect::<Vec<_>>(), "nobody is to blame");
}

#[test]
fn a_vein_ends_when_the_ore_is_mined() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Vein);
    let at = spot(&camp, id);
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    let marks = quest(&camp, id).site.as_ref().unwrap().marks.clone();
    assert!(marks.len() >= 8 && camp.outpost_sites[0].guard_entities.is_empty());
    for (p, _) in &marks[1..] {
        w.blocks.insert(*p, ("minecraft:air".into(), Vec::new()));
    }
    pass(&mut camp, &mut w, NOW + 400);
    assert_eq!(quest(&camp, id).state, State::Active);
    w.blocks.insert(marks[0].0, ("minecraft:air".into(), Vec::new()));
    pass(&mut camp, &mut w, NOW + 600);
    assert!(won(&camp, id));
}

/// A camp with a mast of `curse`.
fn cursed(curse: Curse) -> (Camp, QuestWorld, u32) {
    for seed in 0..200 {
        let (mut camp, w) = setup();
        if let Some(id) = quests::offer(&mut camp, &w, Type::Mast, NOW, seed) {
            if matches!(quest(&camp, id).kind, Kind::Mast { curse: c, .. } if c == curse) {
                return (camp, w, id);
            }
        }
    }
    panic!("no {curse:?}");
}

#[test]
fn a_mast_chills_its_settlement_until_the_core_breaks() {
    let (mut camp, mut w, id) = cursed(Curse::Cold);
    let (other, _) = setup();
    assert_eq!(quest(&camp, id).state, State::Active, "nobody is asked");
    assert_eq!((camp.event_temp_offset(NOW), other.event_temp_offset(NOW)), (MAST_COLD, 0.0));
    assert!(quests::decline(&mut camp, id, OWNER).is_err());
    let at = spot(&camp, id);
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    let core = quest(&camp, id).site.as_ref().unwrap().marks.clone();
    assert_eq!((core.len(), core[0].1.as_str()), (1, sites::CORE));
    pass(&mut camp, &mut w, NOW + 400);
    assert_eq!(camp.event_temp_offset(NOW + 400), MAST_COLD);
    w.blocks.insert(core[0].0, ("minecraft:air".into(), Vec::new()));
    pass(&mut camp, &mut w, NOW + 600);
    assert!(won(&camp, id) && w.guards.is_empty());
    assert_eq!(camp.event_temp_offset(NOW + 600), 0.0);
}

#[test]
fn a_dread_mast_weighs_on_the_mood_and_burns_out() {
    let (mut camp, mut w, id) = cursed(Curse::Dread);
    camp.quest_board.next_offer_at = u64::MAX;
    quests::dread(&mut camp, NOW);
    let dreads = |camp: &Camp| camp.colonists.iter().filter(|c| c.thoughts.list.iter().any(|t| t.key == "mast_dread")).count();
    assert_eq!(dreads(&camp), 4);
    let until = quest(&camp, id).until;
    assert!((NOW + 2 * MC_DAY..=NOW + 6 * MC_DAY).contains(&until));
    pass(&mut camp, &mut w, until);
    assert!(camp.quest_board.list.is_empty());
    assert!(notes(&camp).contains(&"quest_mast_out"));
}

fn wanted(camp: &Camp, id: u32) -> (String, u32) {
    match &quest(camp, id).kind {
        Kind::Trade { item, count } => (item.clone(), *count),
        k => panic!("{k:?}"),
    }
}

/// Lets the courier's trip run its course.
fn travel(camp: &mut Camp, w: &mut QuestWorld, mut now: u64) -> u64 {
    while camp.active_caravans().next().is_some() {
        now += 20;
        w.time = now;
        camp.rt.last_tick = Some(now);
        caravan_travel::tick(camp, w, now);
        assert!(now < NOW + 20 * MC_DAY, "{:?}", camp.caravans);
    }
    now
}

#[test]
fn a_courier_brings_the_goods_once() {
    let (mut camp, mut w) = setup();
    let id = accepted(&mut camp, &w, Type::Trade);
    assert!((NOW + 4 * MC_DAY..=NOW + 6 * MC_DAY).contains(&quest(&camp, id).until));
    let (item, count) = wanted(&camp, id);
    let (who, other) = (camp.colonists[0].id, camp.colonists[1].id);
    w.stock.get_mut(&STOCK).unwrap().insert(item.clone(), count - 1);
    quests::send_courier(&mut camp, id, who, OWNER).unwrap();
    quests::tick(&mut camp, &mut w, NOW);
    assert!(camp.caravans.is_empty() && notes(&camp).contains(&"quest_goods_short"));
    assert_eq!(w.stock[&STOCK][&item], count - 1);

    w.stock.get_mut(&STOCK).unwrap().insert(item.clone(), count + 5);
    quests::send_courier(&mut camp, id, who, OWNER).unwrap();
    assert!(quests::send_courier(&mut camp, id, other, OWNER).is_err(), "one courier");
    quests::tick(&mut camp, &mut w, NOW);
    assert_eq!(camp.caravans[0].purpose, Purpose::Delivery { quest: id });
    assert_eq!((camp.caravans[0].state, camp.caravans[0].cargo.get(&item)), (CaravanState::Outbound, Some(&count)));
    assert_eq!(w.stock[&STOCK][&item], 5);
    assert!(quests::send_courier(&mut camp, id, other, OWNER).is_err());
    assert!(quests::decline(&mut camp, id, OWNER).is_err(), "the goods are on the road");
    let until = quest(&camp, id).until;
    pass(&mut camp, &mut w, until + 1);
    assert_eq!(quest(&camp, id).state, State::Active, "the courier may still arrive");
    quests::delivered(&mut camp, id, NOW);
    assert!(won(&camp, id));
    assert!(quests::goods_due(&camp, id).is_none(), "paid for once");
}

#[test]
fn the_trip_itself_ends_the_trade() {
    let (mut camp, mut w) = setup();
    camp.quest_board.next_offer_at = u64::MAX;
    let id = accepted(&mut camp, &w, Type::Trade);
    let (item, count) = wanted(&camp, id);
    w.stock.get_mut(&STOCK).unwrap().insert(item.clone(), count);
    let who = camp.colonists[0].id;
    quests::send_courier(&mut camp, id, who, OWNER).unwrap();
    quests::tick(&mut camp, &mut w, NOW);
    let end = travel(&mut camp, &mut w, NOW);
    // An ambush may cost the courier or some of the goods; then the quest stays open for another try.
    if notes(&camp).contains(&"quest_won") {
        assert!(won(&camp, id));
        assert_eq!(camp.caravans[0].cargo.get(&item).copied().unwrap_or(0), 0);
    } else {
        assert_eq!(quest(&camp, id).state, State::Active);
        let until = quest(&camp, id).until;
        pass(&mut camp, &mut w, until.max(end));
        assert!(camp.quest_board.get(id).is_none());
    }
}

#[test]
fn a_trade_nobody_answers_fails() {
    let (mut camp, mut w) = setup();
    camp.quest_board.next_offer_at = u64::MAX;
    let id = accepted(&mut camp, &w, Type::Trade);
    let (until, asker) = (quest(&camp, id).until, quest(&camp, id).asker.unwrap());
    let before = goodwill(&camp, asker);
    pass(&mut camp, &mut w, until);
    assert!(camp.quest_board.list.is_empty());
    assert!(goodwill(&camp, asker) < before);
}

#[test]
fn peace_talks_need_a_good_outcome() {
    for (level, good) in [(10u32, true), (0, false)] {
        let (mut camp, w) = setup();
        let id = accepted(&mut camp, &w, Type::PeaceTalks);
        let faction = quest(&camp, id).asker.unwrap();
        let open = camp.trade.events.peace_talks.unwrap();
        assert_eq!((open.faction, open.until), (faction, quest(&camp, id).until));
        assert!(!peace_talks::can_invite(&camp));
        camp.colonists[0].set_skill(Work::Warden, i64::from(level));
        let seed = (0..1_000).find(|s| (peace_talks::Outcome::of(level, (recreation::roll(*s) % 100) as u32).goodwill() > 0.0) == good).unwrap();
        peace_talks::conclude(&mut camp, 0, faction, seed, NOW);
        assert_eq!(camp.quest_board.get(id).is_some_and(|q| q.state == State::Won { choice: None }), good);
        assert_eq!(camp.quest_board.list.len(), usize::from(good));
    }
}

#[test]
fn a_negotiator_on_the_road_keeps_the_talks_open_and_a_lost_one_ends_them() {
    let (mut camp, mut w) = setup();
    camp.quest_board.next_offer_at = u64::MAX;
    let id = accepted(&mut camp, &w, Type::PeaceTalks);
    let who = camp.colonists[0].id;
    peace_talks::send(&mut camp, who, NOW).unwrap();
    pass(&mut camp, &mut w, NOW + 200);
    assert_eq!(quest(&camp, id).state, State::Active);
    camp.caravans.clear();
    pass(&mut camp, &mut w, NOW + 400);
    assert!(camp.quest_board.list.is_empty());
}

#[test]
fn a_refugee_must_reach_shelter() {
    for lives in [true, false] {
        let (mut camp, mut w) = setup();
        camp.quest_board.next_offer_at = u64::MAX;
        let id = accepted(&mut camp, &w, Type::Refugee);
        pass(&mut camp, &mut w, NOW + 200);
        let Kind::Refugee { guest: Some(uuid) } = quest(&camp, id).kind else { panic!("nobody came") };
        pass(&mut camp, &mut w, NOW + 400);
        assert_eq!((quest(&camp, id).state, camp.trade.guests.len()), (State::Active, 1));
        if lives {
            let events::Role::Refugee { sheltered, .. } = &mut camp.trade.guests[0].role else { panic!() };
            *sheltered = Some(NOW + 500);
        } else {
            assert!(camp.guest_lost(uuid));
        }
        pass(&mut camp, &mut w, NOW + 600);
        assert_eq!(camp.quest_board.get(id).is_some(), lives);
        assert_eq!(notes(&camp).contains(&"quest_won"), lives);
    }
}

/// A finished quest with `rewards`, asked by a friendly faction.
fn finished(camp: &mut Camp, w: &QuestWorld, rewards: Vec<Reward>) -> (u32, u8) {
    let id = accepted(camp, w, Type::Trade);
    quests::delivered(camp, id, NOW);
    let q = camp.quest_board.list.iter_mut().find(|q| q.id == id).unwrap();
    q.rewards = rewards;
    (id, q.asker.unwrap())
}

fn choices() -> Vec<Reward> {
    vec![
        Reward { items: vec![(SILVER.into(), 90)], ..Reward::default() },
        Reward { goodwill: 15, ..Reward::default() },
        Reward { recruit: Some((Work::Cook, 5)), ..Reward::default() },
    ]
}

#[test]
fn the_chosen_reward_and_no_other_is_paid_once() {
    for choice in 0..3 {
        let (mut camp, mut w) = setup();
        camp.set_cap(Cap::Quests, Some(5));
        let (id, asker) = finished(&mut camp, &w, choices());
        let (before, people) = (goodwill(&camp, asker), camp.colonists.len());
        assert!(quests::claim(&mut camp, id, 3, OWNER).is_err());
        quests::claim(&mut camp, id, choice, OWNER).unwrap();
        assert!(quests::claim(&mut camp, id, (choice + 1) % 3, OWNER).is_err(), "chosen is chosen");
        for t in 0..3 {
            quests::tick(&mut camp, &mut w, NOW + t);
        }
        assert!(camp.quest_board.list.is_empty());
        assert_eq!(w.stock[&STOCK].get(SILVER).copied().unwrap_or(0), if choice == 0 { 90 } else { 0 });
        assert_eq!(goodwill(&camp, asker) > before, choice == 1);
        assert_eq!(camp.colonists.len(), people + usize::from(choice == 2));
        if choice == 2 {
            assert!(camp.colonists.last().unwrap().skill(Work::Cook) >= 5);
        }
    }
}

#[test]
fn an_unclaimed_reward_is_paid_and_a_full_house_takes_nobody() {
    let (mut camp, mut w) = setup();
    camp.quest_board.next_offer_at = u64::MAX;
    let (id, _) = finished(&mut camp, &w, choices());
    for k in 0.. {
        if camp.recruit(0x3000 + k, &format!("Q{k}"), 100).is_none() {
            break;
        }
    }
    assert_eq!(quests::claim(&mut camp, id, 2, OWNER).unwrap_err().key, "error.foundry_settlements.quest_no_room");
    w.stock.clear();
    pass(&mut camp, &mut w, NOW + quests::CHOOSE);
    quests::tick(&mut camp, &mut w, NOW + quests::CHOOSE);
    assert!(camp.quest_board.list.is_empty());
    assert_eq!(w.dropped, vec![([0, 64, 0], SILVER.to_owned(), 90)], "no chest: it lies at the town hall");
}

#[test]
fn an_accepted_place_is_on_its_own_peoples_map_only() {
    let (mut camp, w) = setup();
    let id = offered(&mut camp, &w, Type::Vein);
    let mine = |camp: &Camp, who| markers::player_markers(std::slice::from_ref(camp), who).iter().filter(|m| m.id.starts_with(markers::QUEST_PREFIX)).count();
    assert_eq!(mine(&camp, OWNER), 0);
    quests::accept(&mut camp, id, OWNER).unwrap();
    assert_eq!((mine(&camp, OWNER), mine(&camp, MEMBER), mine(&camp, STRANGER)), (1, 1, 0));
}

#[test]
fn peaceful_worlds_and_small_settlements_get_no_foes() {
    let (mut camp, mut w) = setup();
    w.peaceful = true;
    let foes = [Type::Stash, Type::Outpost, Type::Refugee, Type::Mast];
    let none = |camp: &mut Camp, w: &QuestWorld| foes.iter().all(|k| (0..8).all(|s| quests::offer(camp, w, *k, NOW, s).is_none()));
    assert!(none(&mut camp, &w));
    w.peaceful = false;
    camp.colonists.truncate(1);
    assert!(none(&mut camp, &w));
    offered(&mut camp, &w, Type::Vein);
}

#[test]
fn the_board_survives_a_save_and_old_saves_load() {
    let (mut camp, mut w) = setup();
    let fresh = serde_json::to_value(&camp).unwrap();
    assert!(fresh.get("quest_board").is_none());
    let old: Camp = serde_json::from_value(fresh).unwrap();
    assert!(old.quest_board.is_new());
    camp.set_cap(Cap::Quests, Some(5));
    for kind in [Type::Outpost, Type::Trade, Type::Mast] {
        accepted(&mut camp, &w, kind);
    }
    let at = spot(&camp, 1);
    go(&mut w, OWNER, at);
    pass(&mut camp, &mut w, NOW + 200);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!((&back.quest_board, &back.outpost_sites), (&camp.quest_board, &camp.outpost_sites));
    let bare = serde_json::json!({"id": 4, "kind": "PeaceTalks", "state": "Offered", "until": 5, "seed": 6, "rewards": [{}]});
    let q: Quest = serde_json::from_value(bare).unwrap();
    assert!(q.site.is_none() && q.asker.is_none() && q.rewards == vec![Reward::default()]);
}

#[test]
fn a_slept_night_brings_the_next_offer_closer_but_no_deadline() {
    let (mut camp, w) = setup();
    let id = accepted(&mut camp, &w, Type::Trade);
    let until = quest(&camp, id).until;
    camp.quest_board.next_offer_at = NOW + 20_000;
    camp.skip_night(10_000, NOW, 0);
    assert_eq!((camp.quest_board.next_offer_at, quest(&camp, id).until), (NOW + 10_000, until));
}
