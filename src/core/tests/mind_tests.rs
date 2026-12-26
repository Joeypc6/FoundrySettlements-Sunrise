//! Mental breaks (MB1): the rules in `mind.rs` and how a camp plays them out against the mock world.

use super::*;
use crate::core::mind::{self, ActiveBreak, BreakKind, BuffKind, Cause, Mind, PickCtx, Target, Tier};
use crate::core::people::Trait;
use crate::core::prison::{Kind, Order, Prisoner};

/// Runs `ticks` ticks with colonist `who`'s mood held at `mood` (the social pass would reset it).
fn hold(camp: &mut Camp, m: &mut Mock, ticks: u64, who: usize, mood: i32, until: impl Fn(&Camp, &Mock) -> bool) -> bool {
    for _ in 0..ticks {
        camp.colonists[who].mood = mood;
        camp.tick(m);
        if until(camp, m) {
            return true;
        }
        m.advance();
    }
    false
}

fn healthy(camp: &Camp, m: &mut Mock) {
    for c in &camp.colonists {
        m.health.insert(c.id, (20.0, 20.0));
    }
}

fn force(camp: &mut Camp, i: usize, kind: BreakKind, target: Option<Target>) {
    let id = camp.colonists[i].id;
    camp.rt.force_break.push((id, kind, target));
}

fn active(camp: &Camp, i: usize) -> Option<BreakKind> {
    camp.colonists[i].mind.active.as_ref().map(|a| a.kind)
}

fn notes(camp: &Camp) -> String {
    camp.rt.jail.notes.iter().map(|n| n.to_english()).collect::<Vec<_>>().join(" | ")
}

#[test]
fn thresholds_follow_references_ratios_and_the_traits() {
    assert_eq!(mind::thresholds(&[]), [-50, -71, -93]);
    let iron = mind::thresholds(&[Trait::IronWilled]);
    assert!(iron[0] < -50 && iron[2] < -93 + 1, "{iron:?}");
    let volatile = mind::thresholds(&[Trait::Volatile]);
    assert!(volatile[0] > -50, "{volatile:?}");
    // Kept between 1% and 50%.
    assert!(mind::thresholds(&[Trait::IronWilled, Trait::Steadfast, Trait::IronWilled])[0] >= -98);
    assert!(mind::thresholds(&[Trait::Volatile, Trait::VeryNeurotic, Trait::Neurotic, Trait::TooSmart])[0] <= 0);
    // The deepest tier reached.
    let th = mind::thresholds(&[]);
    assert_eq!(mind::tier_for(-49, th), None);
    assert_eq!(mind::tier_for(-50, th), Some(Tier::Minor));
    assert_eq!(mind::tier_for(-71, th), Some(Tier::Major));
    assert_eq!(mind::tier_for(-93, th), Some(Tier::Extreme));
    assert_eq!(mind::tier_for(-100, th), Some(Tier::Extreme));
}

#[test]
fn risk_rises_with_depth_and_with_time_under_the_threshold() {
    let at = |t, under| mind::risk_per_check(t, under);
    assert!(at(Tier::Extreme, 0) > at(Tier::Major, 0) && at(Tier::Major, 0) > at(Tier::Minor, 0));
    assert!(at(Tier::Minor, mind::DAY) > at(Tier::Minor, 0));
    assert!(at(Tier::Minor, 4 * mind::DAY) > 4.0 * at(Tier::Minor, 0));
    // The rise stops after RISE_DAYS.
    assert_eq!(at(Tier::Major, 4 * mind::DAY), at(Tier::Major, 40 * mind::DAY));
    // The mean wait is the tier's days: major breaks come about every 0.8 days at the threshold.
    let samples = 200_000u64;
    let hits = (0..samples).filter(|s| mind::unit(*s * 7 + 1) < at(Tier::Major, 0)).count() as f32;
    let expected = samples as f32 * at(Tier::Major, 0);
    assert!((hits - expected).abs() < expected * 0.2, "{hits} vs {expected}");
    let mean_checks = 1.0 / at(Tier::Major, 0);
    let days = mean_checks * mind::CHECK_EVERY as f32 / mind::DAY as f32;
    assert!((days - 0.8).abs() < 0.05, "{days}");
}

#[test]
fn each_tier_offers_its_own_break_types() {
    use BreakKind::*;
    let full = PickCtx { others: 3, drinks: true, tonics: true, pyromaniac: true, colony: 6, min_leave: 4, rage_target: true, prisoner: false };
    let minor = mind::candidates(Tier::Minor, &full);
    assert_eq!(minor, vec![SadWander, HideInRoom, FoodBinge, InsultingSpree]);
    let major = mind::candidates(Tier::Major, &full);
    assert_eq!(major, vec![Tantrum, DazedWander, HideInRoom, Bender, TonicBinge]);
    let extreme = mind::candidates(Tier::Extreme, &full);
    assert_eq!(extreme, vec![Catatonic, Berserk, FireStarting, MurderousRage, RunWild, GiveUp]);
    // Conditions: insulting needs two others, a bender drinks, fire a pyromaniac, leaving a big enough camp.
    let lone = PickCtx { others: 1, drinks: false, tonics: false, pyromaniac: false, colony: 2, min_leave: 4, rage_target: false, prisoner: false };
    assert!(!mind::candidates(Tier::Minor, &lone).contains(&InsultingSpree));
    assert!(!mind::candidates(Tier::Major, &lone).contains(&Bender));
    let e = mind::candidates(Tier::Extreme, &lone);
    assert_eq!(e, vec![Catatonic, Berserk]);
    // A prisoner has no free movement: it can only sulk, rage in its cell or go catatonic.
    let cell = PickCtx { prisoner: true, others: 1, ..PickCtx::default() };
    for t in Tier::ALL {
        assert!(mind::candidates(t, &cell).iter().all(|k| matches!(k, SadWander | HideInRoom | Tantrum | DazedWander | Berserk | Catatonic)));
    }
    // Every kind belongs to the tier it is offered in.
    for k in BreakKind::ALL {
        assert!(mind::candidates(k.tier(), &full).contains(&k), "{k:?}");
    }
}

#[test]
fn the_tier_pick_is_seeded_and_covers_every_candidate() {
    let ctx = PickCtx { others: 3, drinks: true, tonics: true, pyromaniac: true, colony: 6, min_leave: 4, rage_target: true, prisoner: false };
    assert_eq!(mind::pick(Tier::Extreme, &ctx, 5), mind::pick(Tier::Extreme, &ctx, 5));
    for t in Tier::ALL {
        let all = mind::candidates(t, &ctx);
        let seen: std::collections::HashSet<BreakKind> = (0..400).filter_map(|s| mind::pick(t, &ctx, s)).collect();
        assert_eq!(seen.len(), all.len(), "{t:?}");
    }
    assert_eq!(mind::pick(Tier::Minor, &PickCtx::default(), 1).map(BreakKind::tier), Some(Tier::Minor));
}

#[test]
fn durations_fit_their_type() {
    for s in 0..50 {
        assert!((16_000..=24_000).contains(&BreakKind::SadWander.duration(s)));
        assert!((10_000..=18_000).contains(&BreakKind::FoodBinge.duration(s)));
        assert!((3_200..=4_800).contains(&BreakKind::Tantrum.duration(s)));
        assert!((28_000..=36_000).contains(&BreakKind::DazedWander.duration(s)));
        assert!((2_400..=4_000).contains(&BreakKind::FireStarting.duration(s)));
        assert!((40_000..=120_000).contains(&BreakKind::Catatonic.duration(s)));
        assert_eq!(BreakKind::MurderousRage.duration(s), 40_000);
    }
    for k in BreakKind::ALL {
        assert_eq!(BreakKind::parse(k.word()), Some(k));
    }
}

#[test]
fn a_colonist_under_the_threshold_eventually_breaks_and_a_happy_one_never_does() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    let broke = hold(&mut camp, &mut m, 120_000, 0, -60, |c, _| c.colonists[0].mind.active.is_some());
    assert!(broke, "major mood for five days breaks");
    let a = camp.colonists[0].mind.active.clone().unwrap();
    assert!(a.tier <= Tier::Major, "{a:?}");
    assert_eq!(camp.colonists[0].status, mind::status_line(a.kind));
    assert!(camp.colonists[0].status.to_english().starts_with("Mental break: "));
    assert!(notes(&camp).contains("has a mental break"), "{}", notes(&camp));
    assert!(camp.colonists[0].memory.count("mental breaks") >= 1);

    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let never = hold(&mut camp, &mut m, 120_000, 0, -49, |c, _| c.colonists[0].mind.active.is_some());
    assert!(!never, "just above the minor threshold nothing happens");
}

#[test]
fn the_longer_under_the_threshold_the_sooner_it_breaks() {
    // The same seeds break sooner once the colonist has been low a long while.
    let (mut fresh, mut worn) = (0, 0);
    for s in 0..4000u64 {
        let seed = s * 31 + 3;
        if mind::unit(seed) < mind::risk_per_check(Tier::Minor, 0) {
            fresh += 1;
        }
        if mind::unit(seed) < mind::risk_per_check(Tier::Minor, 3 * mind::DAY) {
            worn += 1;
        }
    }
    assert!(worn > fresh * 2, "{worn} vs {fresh}");
}

#[test]
fn a_break_ignores_work_orders_and_ends_with_catharsis() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    let id = camp.colonists[0].id;
    camp.command(id, Some(DirectOrder::MoveTo([8, 64, 8])));
    force(&mut camp, 0, BreakKind::HideInRoom, None);
    camp.colonists[0].bed = Some([2, 64, 2]);
    // Mood is normal: the break was asked for. The order is not taken up while it lasts.
    let busy = hold(&mut camp, &mut m, 3000, 0, 20, |c, _| c.colonists[0].task.is_some());
    assert!(!busy, "no task during the break");
    assert_eq!(active(&camp, 0), Some(BreakKind::HideInRoom));
    assert_eq!(camp.colonists[0].status, mind::status_line(BreakKind::HideInRoom));
    assert_eq!(mind::view(&camp.colonists[0]).map(|v| v.kind), Some(BreakKind::HideInRoom));
    assert_eq!(mind::visual_name(&camp.colonists[0]), "hiding");
    assert_eq!(m.target.get(&id), Some(&[2, 64, 2]), "it goes to its bed");
    // The break runs out: the colonist calms down, gets a catharsis and picks the order up again.
    let until = camp.colonists[0].mind.active.as_ref().unwrap().until;
    m.time = until - 5;
    let ended = hold(&mut camp, &mut m, 100, 0, 20, |c, _| c.colonists[0].mind.active.is_none());
    assert!(ended);
    assert!(notes(&camp).contains("calmed down"));
    let now = m.time;
    assert_eq!(camp.colonists[0].mind.mood_effect(now), 80);
    assert_eq!(mind::visual_name(&camp.colonists[0]), "none");
    let back = hold(&mut camp, &mut m, 300, 0, 20, |c, _| c.colonists[0].task.is_some());
    assert!(back, "{}", camp.colonists[0].status);
}

#[test]
fn catharsis_stacks_with_diminishing_returns() {
    assert_eq!(mind::catharsis_total(0), 0);
    assert_eq!(mind::catharsis_total(1), 80);
    assert_eq!(mind::catharsis_total(2), 140); // 80 + 60
    assert_eq!(mind::catharsis_total(5), 80 + 60 + 45 + 34 + 25); // 0.75 per stack, rounded as a sum
    assert_eq!(mind::catharsis_total(9), mind::catharsis_total(5));
    let mut mi = Mind::default();
    mi.add_buff(BuffKind::Catharsis, 0, 100, mind::CATHARSIS_FOR);
    assert_eq!(mi.mood_effect(101), 80);
    // It wears off after three days.
    assert_eq!(mi.mood_effect(100 + mind::CATHARSIS_FOR + 1), 0);
    mi.add_buff(BuffKind::Insulted, -6, 100, mind::INSULT_FOR);
    assert_eq!(mi.mood_effect(101), 74);
}

#[test]
fn an_insulting_spree_costs_the_victim_mood_and_opinion() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    force(&mut camp, 0, BreakKind::InsultingSpree, None);
    let victim = |c: &Camp| (1..3).map(|k| c.colonists[k].mind.buffs.iter().filter(|b| b.kind == BuffKind::Insulted).count()).sum::<usize>();
    let hit = hold(&mut camp, &mut m, 4000, 0, 20, |c, _| victim(c) >= 2);
    assert!(hit, "{}", notes(&camp));
    let id0 = camp.colonists[0].id.0;
    let insulted = (1..3).find(|k| !camp.colonists[*k].mind.buffs.is_empty()).unwrap();
    assert!(camp.colonists[insulted].mind.mood_effect(m.time) < 0);
    assert!(camp.colonists[insulted].bonds.colonist(id0) < 0, "its opinion of the insulter fell");
    assert!(camp.colonists[0].bonds.colonist(camp.colonists[insulted].id.0) == 0, "the insulter's own view is unchanged");
}

#[test]
fn a_berserk_colonist_with_a_bionic_arm_hits_harder() {
    use crate::core::body::{Kind, Side, State};
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    let body = &mut camp.colonists[0].body;
    let arm = body.find(Kind::Arm, Side::Left).unwrap();
    body.force_state(arm, State::Fitted { item: "foundry_settlements:bionic_arm".into(), efficiency: 1.25 });
    force(&mut camp, 0, BreakKind::Berserk, None);
    let hit = hold(&mut camp, &mut m, 600, 0, 20, |_, m| !m.struck.is_empty());
    assert!(hit, "{}", notes(&camp));
    assert!(m.struck[0].2 > mind::BERSERK_DAMAGE);
}

#[test]
fn berserk_hits_people_and_they_resent_it() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    force(&mut camp, 0, BreakKind::Berserk, None);
    let hit = hold(&mut camp, &mut m, 600, 0, 20, |_, m| m.struck.len() >= 2);
    assert!(hit, "{}", notes(&camp));
    let (by, victim, dmg) = m.struck[0];
    assert_eq!(by, camp.colonists[0].id);
    assert_eq!(dmg, mind::BERSERK_DAMAGE);
    let vi = camp.index(victim).unwrap();
    assert!(camp.colonists[vi].mind.buffs.iter().any(|b| b.kind == BuffKind::Attacked && b.amount < 0));
    assert!(camp.colonists[vi].bonds.colonist(by.0) <= mind::ATTACKED_OPINION);
    assert!(camp.colonists[vi].memory.count("attacks") >= 1);
}

#[test]
fn a_tantrum_breaks_only_loose_objects_never_the_hall_a_zone_or_a_foundry_block() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.pos.insert(camp.colonists[0].id, [1.5, 64.0, 1.5]);
    let torch = [2, 64, 1];
    let guarded = [1, 64, 2];
    let hall = [2, 64, 2];
    let own = [0, 64, 2];
    let wall = [1, 65, 1];
    for (p, id) in [(torch, "minecraft:wall_torch"), (guarded, "minecraft:red_carpet"), (hall, "minecraft:torch"), (own, "foundry_settlements:hut_cook"), (wall, "minecraft:stone_bricks")] {
        m.blocks.insert(p, BlockView::Block { id: id.into(), mature: false });
    }
    camp.hall = Some(hall);
    camp.add_zone(ZoneKind::Stockpile, [1, 64, 2], [1, 64, 2]).unwrap();
    force(&mut camp, 0, BreakKind::Tantrum, None);
    hold(&mut camp, &mut m, 800, 0, 20, |_, m| m.broken.contains(&torch));
    // Mock's harvest only takes ripe crops; what matters is what the tantrum asked for.
    assert!(!m.broken.contains(&hall) && !m.broken.contains(&guarded) && !m.broken.contains(&own) && !m.broken.contains(&wall));
    assert!(mind::tantrum_target("minecraft:wall_torch") && mind::tantrum_target("minecraft:white_carpet"));
    assert!(!mind::tantrum_target("minecraft:stone_bricks") && !mind::tantrum_target("minecraft:oak_planks"));
    assert!(!mind::tantrum_target("foundry_settlements:hut_cook") && !mind::tantrum_target("foundry_settlements:town_hall"));
}

#[test]
fn the_pyromaniac_starts_fires_and_only_it_is_offered_the_spree() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].traits = vec![Trait::Pyromaniac];
    let ctx = camp_ctx(&camp, &m, 0);
    assert!(mind::candidates(Tier::Extreme, &ctx).contains(&BreakKind::FireStarting));
    assert!(!mind::candidates(Tier::Extreme, &camp_ctx(&camp, &m, 1)).contains(&BreakKind::FireStarting));
    force(&mut camp, 0, BreakKind::FireStarting, None);
    let lit = hold(&mut camp, &mut m, 600, 0, 20, |_, m| m.fires.len() >= 2);
    assert!(lit, "{}", camp.colonists[0].status);
    assert!(m.fires.len() <= 9);
}

fn camp_ctx(camp: &Camp, _m: &Mock, i: usize) -> PickCtx {
    PickCtx {
        others: camp.colonists.len() - 1,
        drinks: false,
        tonics: false,
        pyromaniac: camp.colonists[i].has(Trait::Pyromaniac),
        colony: camp.colonists.len(),
        min_leave: camp.mind_rules.min_leave,
        rage_target: true,
        prisoner: false,
    }
}

#[test]
fn a_bender_needs_drinks_in_the_stockpile_and_drinks_them() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    camp.plan(&m);
    assert!(!camp.mind_ctx(0, &m).drinks);
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:honey_bottle".into(), 2);
    camp.plan(&m);
    assert!(camp.mind_ctx(0, &m).drinks);
    force(&mut camp, 0, BreakKind::Bender, None);
    let drank = hold(&mut camp, &mut m, 2000, 0, 20, |_, m| m.containers[&STOCK].get("minecraft:honey_bottle").copied().unwrap_or(0) < 2);
    assert!(drank, "{}", camp.colonists[0].status);
}

#[test]
fn a_food_binge_eats_whatever_the_hunger() {
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:bread".into(), 5);
    camp.plan(&m);
    force(&mut camp, 0, BreakKind::FoodBinge, None);
    let ate = hold(&mut camp, &mut m, 2000, 0, 20, |_, m| m.eaten >= 2);
    assert!(ate, "full colonist binges: {}", camp.colonists[0].status);
}

#[test]
fn giving_up_and_running_wild_leave_the_camp_but_never_a_tiny_one() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let gone = camp.colonists[2].id;
    force(&mut camp, 2, BreakKind::GiveUp, None);
    hold(&mut camp, &mut m, 5, 0, 20, |_, _| false);
    assert!(camp.index(gone).is_none() && m.dismissed.contains(&gone));
    assert!(notes(&camp).contains("gave up"), "{}", notes(&camp));
    let wild = camp.colonists[1].id;
    force(&mut camp, 1, BreakKind::RunWild, None);
    hold(&mut camp, &mut m, 5, 0, 20, |_, _| false);
    assert!(camp.index(wild).is_none());
    assert!(notes(&camp).contains("ran off into the wild"));
    // Three colonists are left: by mood alone nobody gives up (below the camp-size rule).
    let ctx = camp_ctx(&camp, &m, 0);
    assert!(!mind::candidates(Tier::Extreme, &ctx).contains(&BreakKind::GiveUp));
}

#[test]
fn catatonic_stays_put_for_long() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    force(&mut camp, 0, BreakKind::Catatonic, None);
    hold(&mut camp, &mut m, 200, 0, 20, |_, _| false);
    assert_eq!(active(&camp, 0), Some(BreakKind::Catatonic));
    assert!(m.target.get(&camp.colonists[0].id).is_none());
    let a = camp.colonists[0].mind.active.as_ref().unwrap();
    assert!(a.until - a.started >= 40_000);
    assert_eq!(mind::visual_name(&camp.colonists[0]), "catatonic");
}

#[test]
fn murderous_rage_goes_for_one_colonist_until_it_is_down() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    force(&mut camp, 0, BreakKind::MurderousRage, None);
    hold(&mut camp, &mut m, 5, 0, 20, |_, _| false);
    let target = match camp.colonists[0].mind.active.as_ref().and_then(|a| a.target) {
        Some(Target::Colonist(t)) => ColonistId(t),
        other => panic!("{other:?}"),
    };
    let done = hold(&mut camp, &mut m, 2000, 0, 20, |c, _| c.colonists[0].mind.active.is_none());
    assert!(done, "ends when the victim is down: {}", camp.colonists[0].status);
    assert!(m.struck.iter().all(|(_, v, d)| *v == target && *d == mind::RAGE_DAMAGE), "{:?}", m.struck);
    assert!(m.health[&target].0 <= m.health[&target].1 / 3.0);
}

#[test]
fn resentment_grows_with_many_orders_in_a_bad_mood_and_fades_with_rest() {
    let mut mi = Mind::default();
    // A few orders, or orders in a good mood, cost nothing.
    for k in 0..5 {
        mind::after_order(&mut mi, 30, 100 + k);
    }
    assert_eq!(mi.resentment, 0.0);
    let mut mi = Mind::default();
    for k in 0..3 {
        mind::after_order(&mut mi, -20, 100 + k);
    }
    assert_eq!(mi.resentment, 0.0, "three are free");
    mind::after_order(&mut mi, -20, 104);
    mind::after_order(&mut mi, -20, 105);
    assert_eq!(mi.resentment, 2.0 * mind::ORDER_RESENT);
    // Orders spread over a long time do not pile up.
    let mut spaced = Mind::default();
    for k in 0..10u64 {
        mind::after_order(&mut spaced, -20, k * 2 * mind::ORDER_WINDOW);
    }
    assert_eq!(spaced.resentment, 0.0);
    // It fades: faster in a good mood, with recreation, and asleep.
    let base = mind::decay(50.0, 1000.0, 0, 0.0, false);
    assert!(base < 50.0);
    assert!(mind::decay(50.0, 1000.0, 50, 0.0, false) < base);
    assert!(mind::decay(50.0, 1000.0, 0, 80.0, false) < base);
    assert!(mind::decay(50.0, 1000.0, 0, 0.0, true) < base);
    assert_eq!(mind::decay(1.0, 10_000.0, 0, 0.0, false), 0.0);
    // The camp counts the commands it is given.
    let mut m = Mock::default();
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    camp.colonists[0].mood = -30;
    camp.rt.last_tick = Some(500);
    for k in 0..6 {
        camp.command(id, Some(DirectOrder::MoveTo([k, 64, 0])));
    }
    assert_eq!(camp.colonists[0].mind.resentment, 3.0 * mind::ORDER_RESENT);
}

#[test]
fn a_resentful_rage_picks_the_leader_over_a_colonist() {
    let others = [7, 8];
    assert_eq!(mind::rage_target(80.0, 60.0, true, &others, 1), Some(Target::Leader));
    assert!(matches!(mind::rage_target(40.0, 60.0, true, &others, 1), Some(Target::Colonist(7 | 8))));
    assert!(matches!(mind::rage_target(80.0, 60.0, false, &others, 1), Some(Target::Colonist(_))), "no leader around");
    assert_eq!(mind::rage_target(80.0, 60.0, false, &[], 1), None);
    // In a camp: a started rage takes the leader once resentment passes the (tunable) threshold.
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([30.5, 64.0, 0.5]);
    camp.colonists[0].mind.resentment = 70.0;
    force(&mut camp, 0, BreakKind::MurderousRage, None);
    hold(&mut camp, &mut m, 3, 0, 20, |_, _| false);
    assert_eq!(camp.colonists[0].mind.active.as_ref().unwrap().target, Some(Target::Leader));
    assert!(notes(&camp).contains("coming for you"), "{}", notes(&camp));
    assert!(mind::view(&camp.colonists[0]).unwrap().leader);
    // Raise the threshold: the same resentment now goes for a colonist.
    let mut m2 = Mock::default();
    let mut camp2 = camp_with(3, &mut m2);
    healthy(&camp2, &mut m2);
    m2.leader = Some([30.5, 64.0, 0.5]);
    camp2.mind_rules.resentment_threshold = 90.0;
    camp2.colonists[0].mind.resentment = 70.0;
    force(&mut camp2, 0, BreakKind::MurderousRage, None);
    hold(&mut camp2, &mut m2, 3, 0, 20, |_, _| false);
    assert!(matches!(camp2.colonists[0].mind.active.as_ref().unwrap().target, Some(Target::Colonist(_))));
}

#[test]
fn the_leader_rage_chases_hits_and_ends_when_down_far_or_timed_out() {
    // It walks to the leader and hits with real damage.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([6.5, 64.0, 0.5]);
    force(&mut camp, 0, BreakKind::MurderousRage, Some(Target::Leader));
    let hit = hold(&mut camp, &mut m, 800, 0, 20, |_, m| m.player_hits.len() >= 2);
    assert!(hit, "{}", camp.colonists[0].status);
    assert!(m.player_hits.iter().all(|d| *d == mind::LEADER_DAMAGE));
    assert!(m.struck.is_empty(), "colonists are left alone");
    // Downed: it stops.
    m.health.insert(camp.colonists[0].id, (5.0, 20.0));
    let stopped = hold(&mut camp, &mut m, 100, 0, 20, |c, _| c.colonists[0].mind.active.is_none());
    assert!(stopped, "a colonist at a third of its health stops");
    // Far away: it stops.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([6.5, 64.0, 0.5]);
    force(&mut camp, 0, BreakKind::MurderousRage, Some(Target::Leader));
    hold(&mut camp, &mut m, 20, 0, 20, |_, _| false);
    assert!(camp.colonists[0].mind.active.is_some());
    m.leader = Some([500.0, 64.0, 0.5]);
    assert!(hold(&mut camp, &mut m, 100, 0, 20, |c, _| c.colonists[0].mind.active.is_none()), "the leader is far away");
    // Gone offline: it stops too.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([6.5, 64.0, 0.5]);
    force(&mut camp, 0, BreakKind::MurderousRage, Some(Target::Leader));
    hold(&mut camp, &mut m, 10, 0, 20, |_, _| false);
    m.leader = None;
    assert!(hold(&mut camp, &mut m, 100, 0, 20, |c, _| c.colonists[0].mind.active.is_none()));
    // Timeout: the break's own 40 hours.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([6.5, 64.0, 0.5]);
    m.peaceful = true;
    force(&mut camp, 0, BreakKind::MurderousRage, Some(Target::Leader));
    hold(&mut camp, &mut m, 10, 0, 20, |_, _| false);
    let until = camp.colonists[0].mind.active.as_ref().unwrap().until;
    m.time = until - 3;
    assert!(hold(&mut camp, &mut m, 200, 0, 20, |c, _| c.colonists[0].mind.active.is_none()), "times out");
}

#[test]
fn peaceful_means_the_leader_rage_does_no_damage() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    healthy(&camp, &mut m);
    m.leader = Some([3.5, 64.0, 0.5]);
    m.peaceful = true;
    force(&mut camp, 0, BreakKind::MurderousRage, Some(Target::Leader));
    hold(&mut camp, &mut m, 600, 0, 20, |_, _| false);
    assert!(m.player_hits.is_empty(), "peaceful: no damage");
    assert!(camp.colonists[0].mind.active.is_some(), "it is still chasing");
    // The same scene on a hard world hurts.
    m.peaceful = false;
    hold(&mut camp, &mut m, 200, 0, 20, |_, _| false);
    assert!(!m.player_hits.is_empty());
}

#[test]
fn a_prisoner_breaks_and_the_prison_break_timer_feeds_on_it() {
    assert_eq!(mind::prisoner_break_in(1000.0, Tier::Minor), 900.0);
    assert_eq!(mind::prisoner_break_in(1000.0, Tier::Major), 700.0);
    assert_eq!(mind::prisoner_break_in(1000.0, Tier::Extreme), 0.0);
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let mut p = Prisoner { id: 9, kind: Kind::Raider, resistance: 10.0, order: Order::Recruit, mood: -60, food: 0.5, cot: [4, 64, 4], break_in: 100_000.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false };
    camp.colonists[1].prisoner = Some(p.clone());
    camp.colonists[1].mood = -60;
    let mut now = 0;
    while camp.colonists[1].mind.active.is_none() && now < 200_000 {
        now += 150;
        camp.prisoner_mind(1, &mut p, now);
    }
    let a = camp.colonists[1].mind.active.clone().expect("a prisoner with a bad mood breaks in the end");
    assert!(p.break_in < 100_000.0, "the timer is shorter now");
    assert!(matches!(a.kind, BreakKind::SadWander | BreakKind::HideInRoom | BreakKind::Tantrum | BreakKind::DazedWander | BreakKind::Berserk | BreakKind::Catatonic));
    assert_eq!(camp.colonists[1].status, mind::status_line(a.kind));
    // It ends after its time.
    camp.prisoner_mind(1, &mut p, a.until + 1);
    assert!(camp.colonists[1].mind.active.is_none());
    // An extreme break sets the timer off at once (`prison::break_tick` then reports a break-out).
    let mut p2 = p.clone();
    camp.begin_prisoner_break(1, &mut p2, BreakKind::Berserk, Tier::Extreme, Cause::Debug, now);
    assert_eq!(p2.break_in, 0.0);
    assert!(crate::core::prison::break_tick(&mut p2, 1, true, true));
}

#[test]
fn recreation_running_out_is_one_input_of_the_same_system() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let mut r = camp.colonists[0].recreation.clone();
    r.level = 0.0;
    let empty = rec::mood_input(&r);
    assert_eq!(empty, rec::mood_bonus(0.0));
    r.breakdown = Some(Breakdown::Refuse);
    assert_eq!(rec::mood_input(&r), empty + rec::BREAKDOWN_MOOD);
    // The meter at 0 still starts the old breakdown, and a mind break that starts meanwhile says so.
    camp.colonists[0].recreation.level = 0.0;
    camp.tick(&mut m);
    assert_eq!(camp.colonists[0].recreation.breakdown, Some(Breakdown::Refuse));
    let mut broke = false;
    for _ in 0..60_000 {
        camp.colonists[0].recreation.level = 0.0;
        camp.colonists[0].mood = -100;
        camp.tick(&mut m);
        m.advance();
        if camp.colonists[0].mind.active.is_some() {
            broke = true;
            break;
        }
    }
    assert!(broke);
    assert_eq!(camp.colonists[0].mind.active.as_ref().unwrap().cause, Cause::Recreation);
}

#[test]
fn old_saves_load_without_a_mind_and_keep_their_recreation_breakdown() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].recreation.breakdown = Some(Breakdown::Destructive);
    camp.colonists[1].mind = Mind { active: Some(ActiveBreak { kind: BreakKind::Tantrum, tier: Tier::Major, cause: Cause::Mood, started: 5, until: 50, target: Some(Target::Leader), acts: 2, next: 9 }), resentment: 33.0, ..Mind::default() };
    let mut v = serde_json::to_value(&camp).unwrap();
    // The new save round-trips.
    let back: Camp = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back.colonists[1].mind, camp.colonists[1].mind);
    // An old one has no `mind` on colonists and no `mind_rules` on the camp.
    v.as_object_mut().unwrap().remove("mind_rules");
    for c in v["colonists"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("mind");
    }
    let old: Camp = serde_json::from_value(v).unwrap();
    assert!(old.colonists.iter().all(|c| c.mind == Mind::default()));
    assert_eq!(old.colonists[0].recreation.breakdown, Some(Breakdown::Destructive));
    assert_eq!(old.mind_rules, mind::MindRules::default());
}
