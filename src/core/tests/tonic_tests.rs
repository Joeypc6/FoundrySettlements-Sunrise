//! #855: tonics (DRUGS1 #899), tolerance and dependence (DRUGS2 #900) and the policies (DRUGS3 #901).

use super::*;
use crate::core::bills::{Bench, BillMode};
use crate::core::craft_permission::{Candidate, Station};
use crate::core::mind::BreakKind;
use crate::core::people::Trait;
use crate::core::permissions::{Action as Right, Rank};
use crate::core::schedule::{DayPlan, HOURS, HourKind};
use crate::core::screens::{self, Click, Screen};
use crate::core::timing::MC_DAY;
use crate::core::tonic_casks::FERMENT;
use crate::core::tonic_dependence::{Change, EVERFLAME_BERSERK, EVERFLAME_DEATH, SAFE_TOLERANCE, recovery};
use crate::core::tonic_policy::{Field, Look, MAX_POLICIES, PolicyBook, TonicClick, Why};
use crate::core::tonics::{Class, HEARTH_MASH, Refusal, Tonic, TonicState};

const NOW: u64 = 1_000_000;
const PASS: u64 = 200;
/// Rolls that bring no dependence and no overdose.
const LUCK: [f32; 3] = [0.999; 3];
const UNLUCK: [f32; 3] = [0.0; 3];

fn camp_of(n: usize) -> (Camp, Mock) {
    let mut m = Mock { time: NOW, ..Mock::default() };
    let mut camp = camp_with(n, &mut m);
    camp.rt.last_tick = Some(NOW);
    camp.plan(&m);
    (camp, m)
}

fn give(camp: &Camp, m: &mut Mock, i: usize, kind: Tonic, n: u32) {
    add(m.cargo.entry(camp.colonists[i].id).or_default(), kind.item(), n);
}

fn holds(camp: &Camp, m: &Mock, i: usize, kind: Tonic) -> u32 {
    m.cargo.get(&camp.colonists[i].id).and_then(|c| c.get(kind.item())).copied().unwrap_or(0)
}

fn follow(camp: &mut Camp, word: &str) {
    let id = camp.tonic_policies.find(word).unwrap().id;
    assert!(camp.set_default_tonic_policy(id));
}

fn said(camp: &Camp) -> String {
    camp.rt.jail.notes.iter().map(|n| n.to_english()).collect::<Vec<_>>().join(" | ")
}

fn hooked(kind: Tonic, now: u64) -> TonicState {
    let mut s = TonicState::default();
    s.dose(kind, 1.0, LUCK, now);
    s.habits[0].dependent = true;
    s
}

fn look(state: &TonicState) -> Look<'_> {
    Look { child: false, abstains: false, drawn: false, mood: 50, rest: 50, fun: 10.0, working: false, state, now: NOW }
}

fn jailed() -> crate::core::prison::Prisoner {
    use crate::core::prison::{Kind, Order, Prisoner};
    Prisoner { id: 1, kind: Kind::Raider, resistance: 1.0, order: Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false }
}

/// Colonist 0 works in a hut with a powered network terminal.
fn networked_hut(camp: &mut Camp, m: &mut Mock, hut: Pos, terminal: Pos) -> ColonistId {
    camp.workplaces.push(crate::core::camp::Workplace { id: 1, work: Work::Cook, tier: 1, origin: hut, rot: 0, station: hut, upgrading: None, style: None, building: String::new() });
    let id = camp.colonists[0].id;
    camp.hire(id, Work::Cook).unwrap();
    super::net_stock_tests::raise_terminal(camp, m, hut, terminal);
    camp.rt.net_online = true;
    m.net_up.insert(terminal);
    camp.refresh_network(m, NOW);
    camp.plan(m);
    id
}

/// Firm ground around the camp, and nobody has work.
fn idle_ground(camp: &mut Camp, m: &mut Mock) {
    for c in &mut camp.colonists {
        Work::ALL.into_iter().for_each(|w| { c.priorities.set(w, 0); });
    }
    for x in -2..=14 {
        for z in -2..=14 {
            m.blocks.insert([x, 63, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
}

/// Makes colonist 0 need the elixir for `gap` ticks already.
fn starve(camp: &mut Camp, gap: u64) {
    camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, NOW - gap);
    camp.colonists[0].tonics.seen = NOW;
}

// ---- DRUGS1: what a dose does

#[test]
fn every_tonic_has_an_item_of_its_own_and_reads_back() {
    for kind in Tonic::ALL {
        assert_eq!(Tonic::of_item(kind.item()), Some(kind));
        assert_eq!(Tonic::parse(crate::core::short(kind.item())), Some(kind));
        assert_eq!(kind.line().key, format!("item.{}", kind.item().replace(':', ".")));
        assert!(crate::core::traders::value(kind.item()).is_some(), "{kind:?}");
    }
    assert_eq!(Tonic::parse("minecraft:bread"), None);
}

#[test]
fn each_dose_works_for_its_time_and_then_wears_off() {
    // mood, work, step, aim, pain taken away
    let expected = [
        (Tonic::HearthAle, 10, 0.95, 0.97, 0.9, 0.0),
        (Tonic::BrimleafTea, 12, 1.05, 1.0, 1.0, 0.0),
        (Tonic::HazeRoll, 26, 0.75, 0.85, 0.85, 0.0),
        (Tonic::Sunpetal, 32, 1.0, 1.0, 1.0, 0.0),
        (Tonic::GlimmerDust, 40, 1.1, 1.0, 1.0, 0.0),
        (Tonic::SparkTonic, 0, 1.5, 1.0, 1.0, 0.0),
        (Tonic::VigorDraught, 0, 1.0, 1.2, 1.15, 0.9),
        (Tonic::Feverbane, 0, 1.0, 1.0, 1.0, 0.0),
        (Tonic::EverflameElixir, 10, 1.15, 1.15, 1.1, 0.3),
    ];
    for (kind, mood, work, step, aim, numb) in expected {
        let mut s = TonicState::default();
        s.dose(kind, 1.0, LUCK, NOW);
        s.habits[0].tolerance = 0.0;
        let e = s.effects(NOW);
        assert_eq!((e.mood, e.work, e.step, e.aim, s.numb(NOW)), (mood, work, step, aim, numb), "{kind:?}");
        let end = NOW + kind.def().ticks;
        assert!(s.active(kind, end - 1) && !s.active(kind, end), "{kind:?}");
        assert_eq!(s.numb(end), 0.0);
    }
}

#[test]
fn a_dose_moves_work_walk_mood_rest_and_fun() {
    let (mut camp, mut m) = camp_of(1);
    let step = |c: &Camp| c.colonists[0].tonics.effects(NOW).step;
    (camp.colonists[0].rest, camp.colonists[0].recreation.level) = (20.0, 20.0);
    give(&camp, &mut m, 0, Tonic::SparkTonic, 1);
    assert!(camp.take_tonic(0, &mut m, Tonic::SparkTonic, NOW));
    assert_eq!(camp.colonists[0].rest, 100.0, "sleep is put off");
    assert_eq!(holds(&camp, &m, 0, Tonic::SparkTonic), 0);
    assert!(!camp.take_tonic(0, &mut m, Tonic::SparkTonic, NOW), "none left");
    give(&camp, &mut m, 0, Tonic::Sunpetal, 1);
    camp.take_tonic(0, &mut m, Tonic::Sunpetal, NOW);
    assert_eq!(camp.colonists[0].recreation.level, 60.0);
    give(&camp, &mut m, 0, Tonic::VigorDraught, 1);
    let before = step(&camp);
    camp.take_tonic(0, &mut m, Tonic::VigorDraught, NOW);
    assert!(step(&camp) > before && camp.colonists[0].body.numb > 0.8);
}

#[test]
fn pain_relief_and_stupor_reach_the_body() {
    let mut body = crate::core::body::Body::default();
    let part = body.parts.iter().position(|p| p.scar == 0.0).unwrap();
    body.parts[part].scar = 3.0;
    let hurt = body.pain();
    body.numb = 0.9;
    assert!((body.pain() - hurt * 0.1).abs() < 1e-4);
    body.heal_worst_scar();
    assert_eq!(body.parts[part].scar, 0.0);
    let awake = body.capacities().consciousness;
    body.stupor = 0.25;
    assert!((awake - body.capacities().consciousness - 0.25).abs() < 1e-4);
}

#[test]
fn feverbane_keeps_an_outbreak_and_an_infection_away() {
    let (mut camp, mut m) = camp_of(1);
    give(&camp, &mut m, 0, Tonic::Feverbane, 1);
    assert!(camp.take_tonic(0, &mut m, Tonic::Feverbane, NOW));
    assert_eq!(camp.disease_outbreak(&mut m, NOW + 10, 2, 5), 0);
    let over = NOW + 2 * MC_DAY;
    assert_eq!(camp.disease_outbreak(&mut m, over, 2, 5), 1, "two days, no longer");
    let mut body = crate::core::body::Body::default();
    let mut wound = crate::core::body::Injury::new(crate::core::body::Damage::Bite, 2.0, 0.0);
    wound.infect_in = Some(1.0);
    body.parts[0].injuries.push(wound);
    body.ward_wounds();
    assert_eq!(body.parts[0].injuries[0].infect_in, None);
}

#[test]
fn mash_in_a_barrel_is_ale_after_two_days_and_in_a_chest_it_is_not() {
    let (mut camp, mut m) = camp_of(1);
    let barrel: Pos = [9, 64, 9];
    m.containers.insert(barrel, Counts::new());
    m.blocks.insert(barrel, BlockView::Block { id: "minecraft:barrel".into(), mature: false });
    camp.plan(&m);
    assert!(camp.rt.stockpiles.contains(&barrel) && camp.rt.stockpiles.contains(&STOCK));
    assert_eq!(camp.mash_barrel(&m, "minecraft:bread", STOCK), None);
    assert_eq!(camp.mash_barrel(&m, HEARTH_MASH, STOCK), Some(barrel), "mash goes where it ferments");
    m.full.push(barrel);
    assert_eq!(camp.mash_barrel(&m, HEARTH_MASH, STOCK), None, "a full barrel leaves it to the chests");
    m.full.clear();
    let id = camp.colonists[0].id;
    assert_eq!(camp.deposit_by_route(&m, id, HEARTH_MASH, &[]), Some(barrel));
    camp.rt.no_room.insert((barrel, HEARTH_MASH.to_owned()), NOW);
    assert_eq!(camp.deposit_by_route(&m, id, HEARTH_MASH, &[]), Some(STOCK), "it had no room when tried");
    camp.rt.no_room.clear();

    stock(&mut m, HEARTH_MASH, 5);
    add(m.containers.get_mut(&barrel).unwrap(), HEARTH_MASH, 4);
    camp.cask_pass(&mut m, NOW);
    add(m.containers.get_mut(&barrel).unwrap(), HEARTH_MASH, 2);
    camp.cask_pass(&mut m, NOW + 1_000);
    let ale = |m: &Mock| m.containers[&barrel].get(Tonic::HearthAle.item()).copied().unwrap_or(0);
    camp.cask_pass(&mut m, NOW + FERMENT - 1);
    assert_eq!(ale(&m), 0);
    camp.cask_pass(&mut m, NOW + FERMENT);
    assert_eq!(ale(&m), 4, "the first lot");
    assert_eq!(sub(m.containers.get_mut(&barrel).unwrap(), HEARTH_MASH, 1), 1);
    camp.cask_pass(&mut m, NOW + FERMENT + 1_000);
    assert_eq!((ale(&m), camp.casks.len()), (5, 0));
    camp.cask_pass(&mut m, NOW + 9 * MC_DAY);
    assert_eq!(m.containers[&STOCK][HEARTH_MASH], 5, "a chest keeps it mash");
}

/// A camp with a barrel of mash, and the lot noted.
fn brewing() -> (Camp, Mock, Pos) {
    let (mut camp, mut m) = camp_of(1);
    let barrel: Pos = [9, 64, 9];
    m.containers.insert(barrel, [(HEARTH_MASH.to_owned(), 3)].into());
    m.blocks.insert(barrel, BlockView::Block { id: "minecraft:barrel".into(), mature: false });
    camp.plan(&m);
    camp.cask_pass(&mut m, NOW);
    assert_eq!(camp.casks.len(), 1);
    (camp, m, barrel)
}

#[test]
fn an_unloaded_barrel_keeps_its_lots_until_the_plan_has_seen_it_again() {
    let (mut camp, mut m, barrel) = brewing();
    let (block, held) = (m.blocks.insert(barrel, BlockView::Unloaded).unwrap(), m.containers.remove(&barrel).unwrap());
    camp.plan(&m);
    camp.cask_pass(&mut m, NOW + PASS);
    camp.cask_pass(&mut m, NOW + 2 * PASS);
    assert_eq!(camp.casks.len(), 1);
    m.blocks.insert(barrel, block);
    m.containers.insert(barrel, held);
    camp.cask_pass(&mut m, NOW + 3 * PASS);
    assert!(camp.casks.len() == 1 && camp.rt.replan, "loaded, but not planned yet");
    camp.plan(&m);
    camp.cask_pass(&mut m, NOW + FERMENT);
    assert_eq!(m.containers[&barrel].get(Tonic::HearthAle.item()), Some(&3));
}

#[test]
fn a_barrel_kept_from_the_colony_does_not_ferment_for_it() {
    let (mut camp, mut m, barrel) = brewing();
    camp.colony_chests.toggle_keep_out(barrel);
    camp.cask_pass(&mut m, NOW + FERMENT);
    assert_eq!((m.containers[&barrel][HEARTH_MASH], camp.casks.len()), (3, 0));
    assert_eq!(camp.mash_barrel(&m, HEARTH_MASH, barrel), None);
    camp.colony_chests.toggle_keep_out(barrel);
    m.foreign_storage.push(barrel);
    camp.cask_pass(&mut m, NOW + 2 * FERMENT);
    assert_eq!((m.containers[&barrel][HEARTH_MASH], camp.casks.len()), (3, 0), "nor one in a foreign claim");
}

#[test]
fn a_barrel_taken_off_the_stockpile_or_broken_stops_fermenting() {
    let (mut camp, mut m, barrel) = brewing();
    camp.zones.clear();
    camp.plan(&m);
    camp.cask_pass(&mut m, NOW + FERMENT);
    camp.cask_pass(&mut m, NOW + FERMENT + PASS);
    assert_eq!((m.containers[&barrel][HEARTH_MASH], camp.casks.len()), (3, 0));

    let (mut camp, mut m, barrel) = brewing();
    m.blocks.insert(barrel, BlockView::Air);
    m.containers.remove(&barrel);
    camp.cask_pass(&mut m, NOW + PASS);
    assert!(camp.casks.is_empty());
}

#[test]
fn a_cook_in_a_networked_hut_takes_mash_to_a_barrel_first() {
    let (mut camp, mut m, barrel) = brewing();
    let hut: Pos = [3, 64, 6];
    let terminal: Pos = [4, 64, 6];
    let id = networked_hut(&mut camp, &mut m, hut, terminal);
    let mash = Recipe { inputs: vec![("minecraft:wheat".into(), 3), ("minecraft:sugar".into(), 1)], output: HEARTH_MASH.into(), count: 3, execution: None };
    m.making = vec![Candidate { recipe: mash.clone(), station: Station::Table }];
    let bill = camp.order_production(&m, Bench::Cook, HEARTH_MASH, BillMode::DoXTimes(1)).unwrap();
    let work = crate::core::bills::BillWork { recipe: mash, runs: 1, fuel: None, ticks: 20, beside: false };
    let pack: Counts = [("minecraft:wheat".to_owned(), 3), ("minecraft:sugar".to_owned(), 1)].into();
    m.cargo.insert(id, pack.clone());
    let dest = |camp: &Camp, m: &Mock| {
        let mut stages = Vec::new();
        camp.stage_bill(0, bill, hut, &work, m, &pack, &mut stages, &mut Vec::new()).unwrap();
        stages.last().unwrap().at
    };
    assert_eq!(camp.net_store(id, HEARTH_MASH), Some(terminal));
    assert_eq!(dest(&camp, &m), barrel);
    m.full.push(barrel);
    assert_eq!(dest(&camp, &m), terminal, "a full barrel does not stall the bill");
}

#[test]
fn a_cook_brews_ale_from_wheat_through_a_bill_and_a_barrel() {
    let (mut camp, mut m) = camp_of(1);
    let c = &mut camp.colonists[0];
    Work::ALL.into_iter().for_each(|w| { c.priorities.set(w, 0); });
    c.priorities.set(Work::Cook, 1);
    c.set_skill(Work::Cook, 5);
    follow(&mut camp, "no_tonics");
    camp.meal_target = 0;
    let put = |m: &mut Mock, at: Pos, id: &str| { m.blocks.insert(at, BlockView::Block { id: id.into(), mature: false }); };
    for x in 0..=20 {
        for z in 0..=20 {
            put(&mut m, [x, 63, z], "minecraft:stone");
        }
    }
    put(&mut m, [3, 64, 6], "minecraft:crafting_table");
    let barrel: Pos = [9, 64, 9];
    m.containers.insert(barrel, Counts::new());
    put(&mut m, barrel, "minecraft:barrel");
    let mash = Recipe { inputs: vec![("minecraft:wheat".into(), 3), ("minecraft:sugar".into(), 1)], output: HEARTH_MASH.into(), count: 3, execution: None };
    m.making = vec![Candidate { recipe: mash, station: Station::Table }];
    stock(&mut m, "minecraft:wheat", 6);
    stock(&mut m, "minecraft:sugar", 2);
    camp.order_production(&m, Bench::Cook, HEARTH_MASH, BillMode::DoXTimes(2)).unwrap();
    let held = |m: &Mock, item: &str| m.containers[&barrel].get(item).copied().unwrap_or(0);
    assert!(run(&mut camp, &mut m, 12_000, |_, m| held(m, HEARTH_MASH) == 6), "{:?} {}", m.containers, camp.colonists[0].status);
    run(&mut camp, &mut m, PASS + 1, |_, _| false);
    let ready = camp.casks.iter().map(|c| c.ready).max().unwrap();
    camp.cask_pass(&mut m, ready);
    assert_eq!((held(&m, HEARTH_MASH), held(&m, Tonic::HearthAle.item())), (0, 6));
    for item in ["foundry_settlements:brimleaf_tea", "foundry_settlements:haze_roll"] {
        assert!(Bench::Cook.catalog().contains(&item), "{item}");
    }
}

#[test]
fn the_fabrication_bench_offers_the_stronger_tonics() {
    for kind in [Tonic::GlimmerDust, Tonic::SparkTonic, Tonic::VigorDraught, Tonic::Feverbane] {
        let p = crate::core::fabrication::product(kind.item()).unwrap_or_else(|| panic!("{kind:?}"));
        assert!(p.craftable && !p.research.is_empty() && !p.ingredients.is_empty());
    }
    assert!(crate::core::fabrication::product(Tonic::EverflameElixir.item()).is_none(), "found or bought, never made");
}

// ---- DRUGS2: tolerance, dependence, withdrawal, overdose

#[test]
fn a_social_dose_at_its_safe_interval_never_causes_dependence() {
    for kind in Tonic::ALL.into_iter().filter(|k| k.class() == Class::Social) {
        let gap = kind.def().safe.unwrap().max(MC_DAY);
        let mut s = TonicState::default();
        let mut now = NOW;
        for _ in 0..60 {
            assert!(!s.dose(kind, 2.0, UNLUCK, now).dependent, "{kind:?}");
            for _ in 0..gap / PASS {
                now += PASS;
                s.upkeep(PASS, now, 1);
            }
        }
        s.dose(kind, 1.0, UNLUCK, now);
        assert!(s.dose(kind, 1.0, UNLUCK, now + 10).dependent, "{kind:?} right after another");
    }
}

#[test]
fn tolerance_builds_up_weakens_the_dose_and_ends_the_safety() {
    let mut s = TonicState::default();
    s.dose(Tonic::BrimleafTea, 1.0, LUCK, NOW);
    let first = s.effects(NOW).mood;
    let mut now = NOW;
    while s.habit(Tonic::BrimleafTea).unwrap().tolerance < SAFE_TOLERANCE {
        now += 500;
        s.dose(Tonic::BrimleafTea, 1.0, LUCK, now);
    }
    assert!(s.effects(now).mood < first && s.effects(now).work < 1.05);
    assert!(s.dose(Tonic::BrimleafTea, 1.0, UNLUCK, now + MC_DAY / 2).dependent);
    let held = s.habits[0].tolerance;
    s.upkeep(MC_DAY, now + MC_DAY / 2 + 200, 1);
    assert!((held - s.habits[0].tolerance - 0.15).abs() < 1e-4, "it fades with the days");
}

#[test]
fn a_hard_tonic_is_never_safe_and_some_people_fall_for_it_sooner() {
    let hit = |prone: f32, roll: f32| TonicState::default().dose(Tonic::SparkTonic, prone, [roll, 0.999, 0.999], NOW).dependent;
    assert!(hit(1.0, 0.049) && !hit(1.0, 0.051));
    assert!(hit(2.0, 0.099) && !hit(2.0, 0.101));
    use crate::core::tonic_dependence::proneness;
    assert!(proneness(&[Trait::TonicCraver]) > proneness(&[Trait::TonicCurious]) && proneness(&[Trait::TonicCurious]) > proneness(&[]));
    assert_eq!(TonicState::default().dose(Tonic::Feverbane, 2.0, UNLUCK, NOW), Default::default(), "medicine is harmless");
}

#[test]
fn withdrawal_hurts_for_days_and_then_the_dependence_is_over() {
    let mut s = hooked(Tonic::GlimmerDust, NOW);
    let (mut now, seed) = (NOW, 9);
    let mut seen = Vec::new();
    let mut started = 0;
    while seen.len() < 2 && now < NOW + 20 * MC_DAY {
        now += PASS;
        for change in s.upkeep(PASS, now, seed) {
            if matches!(change, Change::Withdrawal(_)) {
                started = now;
                let e = s.effects(now);
                assert!(e.mood <= -35 && e.work < 0.8 && e.step < 1.0);
            }
            seen.push(change);
        }
    }
    assert_eq!(seen, [Change::Withdrawal(Tonic::GlimmerDust), Change::Recovered(Tonic::GlimmerDust)]);
    assert!(started > NOW + MC_DAY && started <= NOW + MC_DAY + PASS);
    let length = now - started;
    assert!(length.abs_diff(recovery(Tonic::GlimmerDust, seed)) <= PASS, "{length}");
    assert!((3 * MC_DAY..=5 * MC_DAY).contains(&recovery(Tonic::GlimmerDust, seed)));
    assert_eq!(s.effects(now).mood, 0);
}

#[test]
fn the_mood_page_names_what_doses_withdrawal_and_an_overdose_do() {
    let (mut camp, _) = camp_of(1);
    let c = &mut camp.colonists[0];
    c.tonics = hooked(Tonic::GlimmerDust, NOW);
    c.tonics.overdose = None;
    let named = |c: &Colonist, now: u64| c.mood_lines(now).into_iter().map(|(l, v)| (l.to_english(), v)).collect::<Vec<_>>();
    c.tonics.dose(Tonic::HearthAle, 1.0, LUCK, NOW);
    let high = named(c, NOW);
    assert!(high.iter().any(|(l, v)| l == "Hearth Ale" && *v > 0), "{high:?}");
    assert_eq!(c.tonics.mood_lines(NOW).iter().map(|(_, v)| v).sum::<i32>(), c.tonics.effects(NOW).mood);
    let later = NOW + 2 * MC_DAY;
    let low = named(c, later);
    assert!(low.contains(&("Withdrawal: Glimmer Dust".to_owned(), -35)), "{low:?}");
    c.tonics.dose(Tonic::GlimmerDust, 1.0, [0.999, 0.0, 0.9], later);
    assert!(named(c, later).contains(&("Overdose".to_owned(), -10)));
}

#[test]
fn a_dose_ends_withdrawal_and_the_recovery_starts_over() {
    let mut s = hooked(Tonic::HearthAle, NOW);
    let mut now = NOW;
    while now < NOW + 2 * MC_DAY {
        now += PASS;
        s.upkeep(PASS, now, 1);
    }
    assert!(s.habits[0].withdrawn(now) && s.habits[0].clean > 0);
    s.dose(Tonic::HearthAle, 1.0, LUCK, now);
    assert!(!s.habits[0].withdrawn(now) && s.habits[0].clean == 0 && s.habits[0].dependent);
}

#[test]
fn an_overdose_sickens_and_mixing_hard_tonics_makes_it_likely() {
    let mut s = TonicState::default();
    assert_eq!(s.dose(Tonic::GlimmerDust, 1.0, [0.999, 0.02, 0.9], NOW).overdose, Some(false));
    assert!(s.stupor(NOW) > 0.0 && s.stupor(NOW) < 0.5 && s.effects(NOW).work < 1.0);
    assert_eq!(s.dose(Tonic::GlimmerDust, 1.0, [0.999, 0.0, 0.9], NOW + 10).overdose, Some(true), "again while sick");
    let mixed = |first: Option<Tonic>| {
        let mut s = TonicState::default();
        first.into_iter().for_each(|k| { s.dose(k, 1.0, LUCK, NOW); });
        s.dose(Tonic::SparkTonic, 1.0, [0.999, 0.2, 0.9], NOW + 10).overdose.is_some()
    };
    assert!(!mixed(None) && !mixed(Some(Tonic::HearthAle)) && !mixed(Some(Tonic::EverflameElixir)) && mixed(Some(Tonic::GlimmerDust)));
    assert_eq!(TonicState::default().dose(Tonic::HearthAle, 1.0, UNLUCK, NOW).overdose, None);
}

#[test]
fn a_severe_overdose_brings_a_colonist_down_until_it_is_over() {
    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].tonics.dose(Tonic::GlimmerDust, 1.0, UNLUCK, NOW);
    camp.tonic_pass(&mut m, NOW + PASS);
    assert!(camp.colonists[0].body.capacities().consciousness < 0.3);
    assert!(camp.rt.downed.contains(&camp.colonists[0].id));
    camp.colonists[0].tonics.seen = NOW + 9_000;
    camp.tonic_pass(&mut m, NOW + 9_000 + PASS);
    assert_eq!(camp.colonists[0].body.stupor, 0.0);
    assert!(!camp.rt.downed.contains(&camp.colonists[0].id));
}

#[test]
fn the_everflame_drives_mad_and_then_kills_whoever_goes_without() {
    let (mut camp, mut m) = camp_of(2);
    camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, NOW);
    let id = camp.colonists[0].id;
    let step = |camp: &mut Camp, m: &mut Mock, now: u64| {
        if let Some(i) = camp.index(id) {
            camp.colonists[i].tonics.seen = now - PASS;
        }
        m.time = now;
        camp.tonic_pass(m, now);
    };
    step(&mut camp, &mut m, NOW + EVERFLAME_BERSERK - 1);
    assert!(camp.colonists[0].mind.active.is_none());
    step(&mut camp, &mut m, NOW + EVERFLAME_BERSERK);
    assert_eq!(camp.colonists[0].mind.active.as_ref().map(|b| b.kind), Some(BreakKind::Berserk));
    assert!(!camp.rt.body_dead.contains(&id));
    step(&mut camp, &mut m, NOW + EVERFLAME_DEATH);
    assert!(camp.rt.body_dead.contains(&id));
    assert!(said(&camp).contains("C0 died for want of the Everflame Elixir."), "{}", said(&camp));
}

#[test]
fn an_unloaded_colonist_neither_goes_mad_nor_dies_for_want_of_the_everflame() {
    let (mut camp, mut m) = camp_of(1);
    let id = camp.colonists[0].id;
    starve(&mut camp, EVERFLAME_DEATH - PASS);
    let at = m.pos.remove(&id).unwrap();
    for k in 1..=300 {
        camp.tonic_pass(&mut m, NOW + k * PASS);
    }
    assert!(camp.colonists[0].mind.active.is_none() && camp.rt.body_dead.is_empty());
    m.pos.insert(id, at);
    let back = NOW + 301 * PASS;
    camp.tonic_pass(&mut m, back - PASS);
    assert_eq!(camp.colonists[0].tonics.since(Tonic::EverflameElixir, back - PASS), Some(EVERFLAME_DEATH - PASS), "its clock stood still");
    assert!(camp.rt.body_dead.is_empty());
}

#[test]
fn a_led_party_waits_for_its_tonics_like_one_on_its_own() {
    use crate::core::caravan::{CaravanDraft, Purpose, TravelMode};
    let (mut camp, mut m) = camp_of(1);
    let id = camp.colonists[0].id;
    let draft = CaravanDraft { purpose: Purpose::Travel { target: [500, 64, 0] }, mode: TravelMode::PlayerLed { player_uuid: 42 }, destination: [500, 64, 0], members: vec![id], ..Default::default() };
    let car = camp.form_caravan(None, draft, NOW).unwrap();
    camp.depart_caravan(car, None, NOW).unwrap();
    assert_eq!(camp.caravan_leader(0), Some(42));
    starve(&mut camp, EVERFLAME_BERSERK - PASS);
    for k in 1..=10 {
        camp.tonic_pass(&mut m, NOW + k * PASS);
    }
    assert_eq!(camp.colonists[0].tonics.since(Tonic::EverflameElixir, NOW + 10 * PASS), Some(EVERFLAME_BERSERK - PASS));
    assert!(camp.colonists[0].mind.active.is_none());
}

#[test]
fn whoever_died_for_want_of_the_everflame_can_be_revived() {
    let (mut camp, mut m) = camp_of(2);
    let id = camp.colonists[0].id;
    starve(&mut camp, EVERFLAME_DEATH);
    camp.tonic_pass(&mut m, NOW);
    assert!(camp.rt.body_dead.contains(&id));
    let corpse = camp.died(id, "tonic", [2, 64, 2], NOW).unwrap();
    camp.rt.body_dead.clear();
    camp.rt.rules.revival_side_effects = false;
    let back = NOW + 5_000;
    camp.revive_corpse_record(corpse, 0xFACE, back).unwrap();
    m.pos.insert(id, [2.0, 64.0, 2.0]);
    let i = camp.index(id).unwrap();
    assert_eq!(camp.colonists[i].tonics.since(Tonic::EverflameElixir, back), Some(0));
    assert!(camp.colonists[i].tonics.habits[0].dependent, "the need itself stays");
    camp.tonic_pass(&mut m, back + PASS);
    assert!(camp.rt.body_dead.is_empty());
    assert_eq!(camp.colonists[i].tonics.since(Tonic::EverflameElixir, back + PASS), Some(PASS));
}

#[test]
fn an_elixir_put_in_stock_after_the_berserk_began_saves_the_colonist() {
    let (mut camp, mut m) = camp_of(1);
    idle_ground(&mut camp, &mut m);
    starve(&mut camp, EVERFLAME_BERSERK);
    camp.tonic_pass(&mut m, NOW);
    assert_eq!(camp.colonists[0].mind.active.as_ref().map(|b| b.kind), Some(BreakKind::Berserk));
    stock(&mut m, Tonic::EverflameElixir.item(), 1);
    camp.tonic_pass(&mut m, NOW + PASS);
    assert!(camp.colonists[0].mind.active.is_none(), "it goes for the elixir instead");
    let task = camp.colonists[0].task.clone();
    camp.tonic_pass(&mut m, NOW + 2 * PASS);
    assert!(camp.colonists[0].mind.active.is_none() && camp.colonists[0].task.is_some() && task.is_some(), "the only dose, reserved by itself, still counts");
    m.time = NOW + 2 * PASS;
    assert!(run(&mut camp, &mut m, 3_000, |c, m| c.colonists[0].tonics.active(Tonic::EverflameElixir, m.time)), "{}", camp.colonists[0].status);
    assert!(camp.rt.body_dead.is_empty() && camp.colonists[0].mind.active.is_none());
}

#[test]
fn bedtime_does_not_end_the_errand_for_a_last_elixir() {
    let (mut camp, mut m) = camp_of(1);
    idle_ground(&mut camp, &mut m);
    ordinary_bed(&mut m, [3, 64, 3]);
    m.night = true;
    assert!(run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep), "{}", camp.colonists[0].status);
    let now = m.time;
    camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, now - EVERFLAME_BERSERK);
    camp.colonists[0].tonics.seen = now;
    stock(&mut m, Tonic::EverflameElixir.item(), 1);
    camp.tonic_pass(&mut m, now);
    assert!(camp.fetches_last_elixir(0, now) && !camp.colonists[0].asleep);
    camp.tick(&mut m);
    assert!(camp.fetches_last_elixir(0, now), "{}", camp.colonists[0].status);
    assert!(run(&mut camp, &mut m, 3_000, |c, m| c.colonists[0].tonics.active(Tonic::EverflameElixir, m.time)), "{}", camp.colonists[0].status);
    assert!(m.night && run(&mut camp, &mut m, 400, |c, _| c.colonists[0].asleep), "then back to bed");
}

#[test]
fn a_berserk_colonist_takes_the_elixir_it_holds_even_at_the_last_moment() {
    let (mut camp, mut m) = camp_of(1);
    starve(&mut camp, EVERFLAME_BERSERK);
    camp.tonic_pass(&mut m, NOW);
    starve(&mut camp, EVERFLAME_DEATH);
    give(&camp, &mut m, 0, Tonic::EverflameElixir, 1);
    camp.tonic_pass(&mut m, NOW);
    assert!(camp.rt.body_dead.is_empty());
    assert_eq!(holds(&camp, &m, 0, Tonic::EverflameElixir), 0);
}

#[test]
fn no_policy_of_the_players_withholds_the_everflame_from_the_dependent() {
    let (mut camp, mut m) = camp_of(1);
    let own = camp.tonic_policies.add("strict").unwrap();
    camp.tonic_policies.list.last_mut().unwrap().rules.clear();
    camp.set_default_tonic_policy(own);
    let press = TonicClick::Rule { policy: own, kind: Tonic::EverflameElixir, field: Field::Dependence };
    camp.click_tonic(&press, false);
    assert!(camp.tonic_policies.get(own).unwrap().rule(Tonic::EverflameElixir).dependence);
    starve(&mut camp, 60_000);
    give(&camp, &mut m, 0, Tonic::EverflameElixir, 1);
    camp.tonic_pass(&mut m, NOW);
    assert_eq!(holds(&camp, &m, 0, Tonic::EverflameElixir), 0);
}

#[test]
fn every_preset_lets_the_dependent_have_the_everflame() {
    for word in ["no_tonics", "social_only", "scheduled", "preventive_only"] {
        let (mut camp, mut m) = camp_of(1);
        follow(&mut camp, word);
        give(&camp, &mut m, 0, Tonic::EverflameElixir, 1);
        camp.tonic_pass(&mut m, NOW);
        assert_eq!(holds(&camp, &m, 0, Tonic::EverflameElixir), 1, "{word}: never a first one");
        let now = NOW + 60_000;
        camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, NOW);
        camp.colonists[0].tonics.seen = now - PASS;
        camp.colonists[0].asleep = true;
        camp.tonic_pass(&mut m, now);
        assert_eq!(holds(&camp, &m, 0, Tonic::EverflameElixir), 0, "{word}: even in its sleep");
        assert_eq!(camp.colonists[0].tonics.habits[0].last, now);
    }
}

#[test]
fn time_spent_away_or_in_a_cell_does_not_count_against_anyone() {
    let mut s = hooked(Tonic::EverflameElixir, NOW);
    let back = NOW + 10 * MC_DAY;
    assert!(s.upkeep(PASS, back, 1).is_empty());
    assert_eq!(s.since(Tonic::EverflameElixir, back), Some(0));

    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, NOW);
    camp.colonists[0].prisoner = Some(jailed());
    for k in 1..=30 {
        camp.tonic_pass(&mut m, NOW + k * MC_DAY / 5);
    }
    assert!(camp.colonists[0].mind.active.is_none() && camp.rt.body_dead.is_empty());
    camp.colonists[0].prisoner = None;
    let free = NOW + 7 * MC_DAY;
    camp.tonic_pass(&mut m, free);
    assert_eq!(camp.colonists[0].tonics.since(Tonic::EverflameElixir, free), Some(0));
}

#[test]
fn everything_waits_while_the_settlement_is_paused() {
    let (mut camp, _) = camp_of(1);
    let c = &mut camp.colonists[0];
    c.tonics.dose(Tonic::GlimmerDust, 1.0, UNLUCK, NOW - 10);
    camp.casks.push(crate::core::tonic_casks::Cask { pos: STOCK, count: 1, ready: NOW + 700 });
    let before = camp.colonists[0].tonics.clone();
    camp.set_running(false, NOW);
    camp.tick_paused(NOW + 90_000);
    camp.set_running(true, NOW + 100_000);
    let after = &camp.colonists[0].tonics;
    assert_eq!(after.doses[0].until, before.doses[0].until + 100_000);
    assert_eq!(after.habits[0].last, before.habits[0].last + 100_000);
    assert_eq!(after.overdose.unwrap().until, before.overdose.unwrap().until + 100_000);
    assert_eq!(camp.casks[0].ready, NOW + 100_700);
}

#[test]
fn a_slept_night_goes_on_with_the_brew_and_the_recovery_but_wakes_nobody_in_need() {
    let (mut camp, _) = camp_of(3);
    camp.casks.push(crate::core::tonic_casks::Cask { pos: STOCK, count: 1, ready: NOW + 30_000 });
    camp.colonists[0].tonics = hooked(Tonic::HearthAle, NOW - MC_DAY + 2_000);
    camp.colonists[1].tonics = hooked(Tonic::HearthAle, NOW - 2 * MC_DAY);
    camp.colonists[2].tonics = hooked(Tonic::EverflameElixir, NOW - MC_DAY);
    let held = camp.colonists[0].tonics.habits[0].tolerance;
    camp.skip_night(10_000, NOW, MC_DAY);
    assert_eq!(camp.casks[0].ready, NOW + 20_000);
    let [due, withdrawn, bound] = [0, 1, 2].map(|i| camp.colonists[i].tonics.habits[0]);
    assert!(!due.withdrawn(NOW) && due.last < NOW - MC_DAY + 2_000 && due.tolerance < held);
    assert_eq!(withdrawn.clean, 10_000);
    assert_eq!(bound.last, NOW - MC_DAY, "the everflame does not burn faster");
}

// ---- traits and binges

#[test]
fn an_abstainer_only_takes_medicine() {
    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].traits = vec![Trait::Abstainer];
    camp.colonists[0].recreation.level = 0.0;
    give(&camp, &mut m, 0, Tonic::HearthAle, 1);
    camp.tonic_pass(&mut m, NOW);
    assert_eq!(holds(&camp, &m, 0, Tonic::HearthAle), 1);
    stock(&mut m, Tonic::HearthAle.item(), 1);
    stock(&mut m, Tonic::Feverbane.item(), 1);
    camp.tonic_pass(&mut m, NOW + PASS);
    let id = camp.colonists[0].id;
    assert_eq!(camp.order_tonic(id, Tonic::HearthAle, NOW), Err(Refusal::Abstains));
    assert_eq!(camp.order_tonic(id, Tonic::Feverbane, NOW), Ok(()));
}

#[test]
fn a_craver_goes_on_a_binge_now_and_then_and_others_do_not() {
    let binges = |traits: Vec<Trait>, stocked: bool| {
        let (mut camp, mut m) = camp_of(1);
        follow(&mut camp, "no_tonics");
        camp.colonists[0].traits = traits;
        if stocked {
            stock(&mut m, Tonic::HearthAle.item(), 5);
        }
        (0..20_000).filter(|k| {
            camp.tonic_pass(&mut m, NOW + k * PASS);
            camp.colonists[0].mind.active.take().is_some_and(|b| b.kind == BreakKind::TonicBinge)
        }).count()
    };
    let craver = binges(vec![Trait::TonicCraver], true);
    // 20,000 passes are 167 days; one in 20 days for a craver.
    assert!((3..=16).contains(&craver), "{craver}");
    assert_eq!(binges(vec![], true), 0);
    assert_eq!(binges(vec![Trait::TonicCraver], false), 0, "nothing to drink");
}

#[test]
fn a_binge_empties_the_stores_whatever_the_policy() {
    let (mut camp, mut m) = camp_of(1);
    follow(&mut camp, "no_tonics");
    stock(&mut m, Tonic::HearthAle.item(), 1);
    stock(&mut m, Tonic::Feverbane.item(), 1);
    stock(&mut m, Tonic::EverflameElixir.item(), 1);
    camp.plan(&m);
    let near = [10.0, 64.0, 9.0];
    m.pos.insert(camp.colonists[0].id, near);
    camp.tonic_binge(0, &mut m, near, NOW);
    camp.tonic_binge(0, &mut m, near, NOW + 20);
    assert!(camp.colonists[0].tonics.active(Tonic::HearthAle, NOW + 20));
    camp.tonic_binge(0, &mut m, near, NOW + 10_000);
    assert_eq!((total(&m, Tonic::Feverbane.item()), total(&m, Tonic::EverflameElixir.item())), (1, 1), "medicine and the elixir are left alone");
}

#[test]
fn a_binge_takes_from_a_network_terminal() {
    let (mut camp, mut m) = camp_of(1);
    let terminal: Pos = [4, 64, 6];
    let id = networked_hut(&mut camp, &mut m, [3, 64, 6], terminal);
    add(&mut m.net_items, Tonic::HearthAle.item(), 2);
    camp.refresh_network(&mut m, NOW + 10 * PASS);
    let near = [4.0, 64.0, 5.0];
    m.pos.insert(id, near);
    camp.tonic_binge(0, &mut m, near, NOW);
    camp.tonic_binge(0, &mut m, near, NOW + 20);
    assert!(camp.colonists[0].tonics.active(Tonic::HearthAle, NOW + 20));
    assert_eq!(m.net_items.get(Tonic::HearthAle.item()), Some(&1));
}

#[test]
fn the_everflame_alone_tempts_nobody_to_a_binge() {
    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].traits = vec![Trait::TonicCraver];
    stock(&mut m, Tonic::EverflameElixir.item(), 1);
    camp.tonic_pass(&mut m, NOW);
    assert!(!camp.tonics_tempt(0, NOW));
    stock(&mut m, Tonic::HazeRoll.item(), 1);
    camp.tonic_pass(&mut m, NOW + PASS);
    assert!(camp.tonics_tempt(0, NOW + PASS));
}

#[test]
fn an_unsteady_hand_loses_no_shot_of_a_weapon_without_a_curve() {
    let fly = |steady: f64, seed: u64| crate::core::ranged::loose([0.0, 65.0, 0.0], [10.0, 65.0, 0.0], 1.6, 0.0, &[], steady, seed)[1];
    assert!((0..500).all(|s| fly(0.5, s) == fly(1.0, 0)));
}

#[test]
fn a_refused_order_is_told_to_who_clicked() {
    let (mut camp, _) = camp_of(1);
    let id = camp.colonists[0].id;
    screens::apply(&mut camp, Screen::Colonist(id), &Click::Tonic(TonicClick::Take { id, kind: Tonic::HearthAle }), false);
    assert_eq!(camp.rt.click_reply.take(), Some(Refusal::NoStock.line()));
    assert!(camp.rt.jail.notes.is_empty());
}

// ---- DRUGS3: the policies

#[test]
fn the_presets_decide_who_takes_what() {
    let book = PolicyBook::default();
    let fresh = TonicState::default();
    let why = |word: &str, kind: Tonic, set: fn(&mut Look)| {
        let mut l = look(&fresh);
        set(&mut l);
        book.find(word).unwrap().wants(kind, &l)
    };
    for kind in Tonic::ALL {
        assert_eq!(why("no_tonics", kind, |_| {}), None, "{kind:?}");
        let social = (kind.class() == Class::Social).then_some(Why::Recreation);
        assert_eq!(why("social_only", kind, |_| {}), social, "{kind:?}");
        assert_eq!(why("preventive_only", kind, |_| {}), (kind == Tonic::Feverbane).then_some(Why::Schedule), "{kind:?}");
    }
    assert_eq!(why("social_only", Tonic::HearthAle, |l| l.working = true), None, "not on the job");
    assert_eq!(why("social_only", Tonic::HearthAle, |l| l.fun = 70.0), None, "having fun already");
    assert_eq!(why("social_only", Tonic::HearthAle, |l| (l.fun, l.drawn) = (70.0, true)), Some(Why::Recreation));
    assert_eq!(why("scheduled", Tonic::HearthAle, |_| {}), Some(Why::Schedule));
    assert_eq!(why("scheduled", Tonic::BrimleafTea, |_| {}), None);
    assert_eq!(why("scheduled", Tonic::BrimleafTea, |l| l.mood = 44), Some(Why::Schedule));
    assert_eq!(why("scheduled", Tonic::BrimleafTea, |l| l.mood = 45), None);
    assert_eq!(why("scheduled", Tonic::HazeRoll, |l| l.mood = 34), Some(Why::Schedule));
}

#[test]
fn children_never_take_more_than_medicine_under_any_policy() {
    let mut book = PolicyBook::default();
    let id = book.add("anything_goes").unwrap();
    for kind in Tonic::ALL {
        let rule = book.list.iter_mut().find(|p| p.id == id).unwrap().rules.entry(kind).or_default();
        (rule.recreation, rule.dependence, rule.every) = (true, true, 1);
    }
    let used = hooked(Tonic::HearthAle, NOW - 5 * MC_DAY);
    for p in &book.list {
        for kind in Tonic::ALL.into_iter().filter(|k| k.class() != Class::Medical) {
            let mut l = look(&used);
            l.child = true;
            assert_eq!(p.wants(kind, &l), None, "{} {kind:?}", p.word());
        }
    }
    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].child_until = Some(NOW + MC_DAY);
    stock(&mut m, Tonic::HearthAle.item(), 1);
    camp.tonic_pass(&mut m, NOW);
    let id = camp.colonists[0].id;
    assert_eq!(camp.order_tonic(id, Tonic::HearthAle, NOW), Err(Refusal::Child));
}

#[test]
fn a_schedule_keeps_its_days_and_both_limits() {
    let mut book = PolicyBook::default();
    let id = book.add("guards").unwrap();
    let rule = book.list.iter_mut().find(|p| p.id == id).unwrap().rules.entry(Tonic::SparkTonic).or_default();
    (rule.every, rule.mood_below, rule.rest_below) = (3, 40, 30);
    let wants = |since: u64, mood: u8, rest: u8| {
        let mut s = TonicState::default();
        s.dose(Tonic::SparkTonic, 1.0, LUCK, NOW - since);
        let mut l = look(&s);
        (l.mood, l.rest) = (mood, rest);
        book.get(id).unwrap().wants(Tonic::SparkTonic, &l)
    };
    assert_eq!(wants(3 * MC_DAY, 39, 29), Some(Why::Schedule));
    assert_eq!(wants(3 * MC_DAY - 1, 39, 29), None);
    assert_eq!(wants(3 * MC_DAY, 40, 29), None);
    assert_eq!(wants(3 * MC_DAY, 39, 30), None);
}

#[test]
fn the_dependent_are_served_before_withdrawal_only_where_allowed() {
    let book = PolicyBook::default();
    let s = hooked(Tonic::HearthAle, NOW - MC_DAY / 10 * 9);
    let mut l = look(&s);
    l.working = true;
    assert_eq!(book.find("social_only").unwrap().wants(Tonic::HearthAle, &l), Some(Why::Dependence));
    assert_eq!(book.find("no_tonics").unwrap().wants(Tonic::HearthAle, &l), None);
}

#[test]
fn recreational_doses_keep_the_safe_interval() {
    let (mut camp, mut m) = camp_of(1);
    give(&camp, &mut m, 0, Tonic::HearthAle, 64);
    let mut taken = Vec::new();
    for k in 0..(6 * MC_DAY / PASS) {
        let now = NOW + k * PASS;
        camp.colonists[0].recreation.level = 10.0;
        let before = holds(&camp, &m, 0, Tonic::HearthAle);
        camp.tonic_pass(&mut m, now);
        if holds(&camp, &m, 0, Tonic::HearthAle) < before {
            taken.push(now);
        }
    }
    assert!(taken.len() >= 6, "{taken:?}");
    assert!(taken.windows(2).all(|w| w[1] - w[0] >= MC_DAY / 2), "{taken:?}");
}

#[test]
fn nobody_drinks_for_fun_in_a_planned_work_hour() {
    let (mut camp, mut m) = camp_of(1);
    camp.colonists[0].recreation.level = 0.0;
    camp.colonists[0].day_plan = DayPlan([HourKind::Work; HOURS]);
    give(&camp, &mut m, 0, Tonic::HearthAle, 1);
    camp.tonic_pass(&mut m, NOW);
    assert_eq!(holds(&camp, &m, 0, Tonic::HearthAle), 1);
    camp.colonists[0].day_plan = DayPlan([HourKind::Leisure; HOURS]);
    camp.tonic_pass(&mut m, NOW + PASS);
    assert_eq!(holds(&camp, &m, 0, Tonic::HearthAle), 0);
}

#[test]
fn a_colonist_fetches_a_dose_and_takes_it() {
    let (mut camp, mut m) = camp_of(1);
    for w in Work::ALL {
        camp.colonists[0].priorities.set(w, 0);
    }
    for x in -2..=14 {
        for z in -2..=14 {
            m.blocks.insert([x, 63, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    follow(&mut camp, "preventive_only");
    stock(&mut m, Tonic::Feverbane.item(), 3);
    assert!(run(&mut camp, &mut m, 6_000, |c, m| c.colonists[0].tonics.active(Tonic::Feverbane, m.time)), "{}", camp.colonists[0].status);
    run(&mut camp, &mut m, 2_000, |_, _| false);
    assert_eq!(total(&m, Tonic::Feverbane.item()), 2, "one dose, not all of them");
}

#[test]
fn the_pack_keeps_what_the_policy_says_and_the_elixir_of_the_dependent() {
    let (mut camp, m) = camp_of(1);
    let kept = |camp: &Camp| {
        let mut cargo: Counts = [(Tonic::HearthAle.item().to_owned(), 5), (Tonic::EverflameElixir.item().to_owned(), 5)].into();
        camp.keep_tonics(0, &m, &mut cargo);
        let left = |k: Tonic| cargo.get(k.item()).copied().unwrap_or(0);
        (5 - left(Tonic::HearthAle), 5 - left(Tonic::EverflameElixir))
    };
    camp.colonists[0].recreation.level = 100.0;
    assert_eq!(kept(&camp), (0, 0));
    camp.tonic_policies.list.iter_mut().find(|p| p.id == 2).unwrap().rules.get_mut(&Tonic::HearthAle).unwrap().carry = 3;
    camp.colonists[0].tonics = hooked(Tonic::EverflameElixir, NOW);
    assert_eq!(kept(&camp), (3, 1));
}

#[test]
fn an_order_is_taken_once_whatever_the_policy_and_lapses_without_stock() {
    let (mut camp, mut m) = camp_of(1);
    let id = camp.colonists[0].id;
    follow(&mut camp, "no_tonics");
    assert_eq!(camp.order_tonic(id, Tonic::SparkTonic, NOW), Err(Refusal::NoStock));
    assert_eq!(camp.order_tonic(ColonistId(99), Tonic::SparkTonic, NOW), Err(Refusal::Gone));
    stock(&mut m, Tonic::SparkTonic.item(), 1);
    camp.tonic_pass(&mut m, NOW);
    assert_eq!(camp.order_tonic(id, Tonic::SparkTonic, NOW), Ok(()));
    give(&camp, &mut m, 0, Tonic::SparkTonic, 2);
    camp.tonic_pass(&mut m, NOW + PASS);
    camp.tonic_pass(&mut m, NOW + 2 * PASS);
    assert_eq!((holds(&camp, &m, 0, Tonic::SparkTonic), camp.colonists[0].tonics.ordered), (1, None));
    camp.colonists[0].tonics.ordered = Some(Tonic::GlimmerDust);
    camp.tonic_pass(&mut m, NOW + 3 * PASS);
    assert_eq!(camp.colonists[0].tonics.ordered, None);
    camp.colonists[0].prisoner = Some(jailed());
    assert_eq!(camp.order_tonic(id, Tonic::SparkTonic, NOW), Err(Refusal::Prisoner));
}

#[test]
fn policies_are_added_changed_reset_and_deleted_in_the_window() {
    let (mut camp, _) = camp_of(1);
    let id = camp.colonists[0].id;
    let press = |c: &mut Camp, click: TonicClick, right: bool| screens::apply(c, Screen::Tonics, &Click::Tonic(click), right);
    let Some(Screen::TonicPolicy(own)) = press(&mut camp, TonicClick::Add, false) else { panic!("no new policy") };
    let rule = |field| TonicClick::Rule { policy: own, kind: Tonic::SparkTonic, field };
    for field in [Field::Dependence, Field::Every, Field::Every, Field::Carry] {
        press(&mut camp, rule(field), false);
    }
    for field in [Field::Every, Field::MoodBelow, Field::RestBelow, Field::RestBelow] {
        press(&mut camp, rule(field), true);
    }
    let r = camp.tonic_policies.get(own).unwrap().rule(Tonic::SparkTonic);
    assert_eq!((r.dependence, r.recreation, r.every, r.mood_below, r.rest_below, r.carry), (true, false, 1, 95, 90, 1));
    press(&mut camp, TonicClick::Policy { id }, true);
    assert_eq!(camp.colonists[0].tonics.policy, Some(own), "right click goes back to the last");
    assert_eq!(press(&mut camp, TonicClick::Delete { policy: own }, false), Some(Screen::Tonics));
    assert_eq!((camp.colonists[0].tonics.policy, camp.tonic_policies.get(own)), (None, None));

    press(&mut camp, TonicClick::Rule { policy: 1, kind: Tonic::HearthAle, field: Field::Recreation }, false);
    assert!(!camp.tonic_policies.is_stock());
    press(&mut camp, TonicClick::Reset { policy: 1 }, false);
    camp.tonic_policies.next = PolicyBook::default().next;
    assert!(camp.tonic_policies.is_stock());
    assert!(!camp.delete_tonic_policy(1), "a preset stays");
    press(&mut camp, TonicClick::Default { policy: 3 }, false);
    assert_eq!(camp.tonic_policy_of(&camp.colonists[0]).word(), "scheduled");
}

#[test]
fn a_policy_name_is_one_plain_new_word() {
    let mut book = PolicyBook::default();
    for bad in ["", "two words", "scheduled", "Default", "a§b", &"x".repeat(25)] {
        assert_eq!(book.add(bad), None, "{bad:?}");
    }
    while book.list.len() < MAX_POLICIES {
        assert!(book.add(&format!("p{}", book.list.len())).is_some());
    }
    assert_eq!(book.add("one_more"), None);
}

#[test]
fn each_settlement_member_needs_the_right_to_change_policies() {
    let (mut camp, _) = camp_of(1);
    for click in [TonicClick::Add, TonicClick::Default { policy: 1 }, TonicClick::Policy { id: ColonistId(1) }, TonicClick::Take { id: ColonistId(1), kind: Tonic::HearthAle }] {
        assert_eq!(screens::click_needs(&Click::Tonic(click)), Some(Right::ManageDrugs));
    }
    assert_eq!(screens::click_needs(&Click::Open(Screen::Tonics)), None, "anyone let in may look");
    for (player, rank) in [(1, Rank::Officer), (2, Rank::Member), (3, Rank::Friend), (4, Rank::Visitor)] {
        camp.permissions.set_rank(player, rank);
    }
    let may = [camp.owner, 1, 3, 4, 99].map(|p| camp.can(p, Right::ManageDrugs));
    assert_eq!(may, [true, true, false, false, false]);
}

// ---- saves

#[test]
fn tonics_are_saved_and_an_old_save_has_none() {
    let (mut camp, _) = camp_of(1);
    let old = serde_json::to_value(&camp).unwrap();
    for key in ["tonic_policies", "casks"] {
        assert!(old.get(key).is_none(), "{key} is written only when used");
    }
    assert!(old["colonists"][0].get("tonics").is_none());
    let loaded: Camp = serde_json::from_value(old).unwrap();
    assert!(loaded.tonic_policies.is_stock() && loaded.casks.is_empty() && loaded.colonists[0].tonics.is_clear());
    assert_eq!((loaded.colonists[0].body.numb, loaded.colonists[0].body.stupor), (0.0, 0.0));

    let own = camp.tonic_policies.add("miners").unwrap();
    camp.colonists[0].tonics.dose(Tonic::GlimmerDust, 1.0, UNLUCK, NOW);
    camp.colonists[0].tonics.policy = Some(own);
    camp.colonists[0].tonics.ordered = Some(Tonic::HearthAle);
    camp.casks.push(crate::core::tonic_casks::Cask { pos: STOCK, count: 4, ready: NOW + 5 });
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!((back.tonic_policies, back.casks, &back.colonists[0].tonics), (camp.tonic_policies.clone(), camp.casks.clone(), &camp.colonists[0].tonics));

    let habit: crate::core::tonic_dependence::Habit = serde_json::from_str(r#"{"kind":"hearth_ale","last":5}"#).unwrap();
    assert!(!habit.dependent && habit.tolerance == 0.0 && habit.clean == 0);
}
