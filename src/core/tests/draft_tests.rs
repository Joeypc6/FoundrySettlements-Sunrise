//! #192: drafting, archers and rescue in the camp tick.

use super::*;
use crate::core::draft::{OrderGate, Refusal};
use crate::core::hostility::Response;
use crate::core::jobs::Action;
use crate::core::permissions::Rank;

const OWNER: u128 = 7;
const BED: Pos = [3, 64, 3];
const FAR_BED: Pos = [20, 64, 20];
const ARROW: &str = "minecraft:arrow";

fn camp(n: usize) -> (Camp, Mock) {
    let mut m = Mock::default();
    let camp = camp_with(n, &mut m);
    (camp, m)
}

fn zombie(m: &mut Mock, at: Vec3) {
    m.creatures.retain(|c| c.handle != 9);
    m.creatures.push(creature(9, "minecraft:zombie", at, true));
    m.raid.raiders.insert(9, ("minecraft:zombie", at));
}

fn kind(camp: &Camp, i: usize) -> Option<TaskKind> {
    camp.colonists[i].task.as_ref().map(|t| t.kind.clone())
}

fn stage_at(camp: &Camp, i: usize) -> Option<Pos> {
    camp.colonists[i].task.as_ref().and_then(|t| t.stages.front()).map(|s| s.at)
}

fn defending(camp: &Camp, i: usize) -> bool {
    matches!(kind(camp, i), Some(TaskKind::Job(JobKey::Defend { target: 9 })))
}

fn step(camp: &mut Camp, m: &mut Mock, ticks: u32) {
    for _ in 0..ticks {
        camp.tick(m);
        m.advance();
    }
}

fn draft(camp: &mut Camp, i: usize) {
    let id = camp.colonists[i].id;
    camp.draft(OWNER, id, true, false).unwrap();
}

#[test]
fn the_drafted_stop_working_and_hold_where_they_are() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    m.containers.get_mut(&STOCK).unwrap().insert("minecraft:bread".into(), 4);
    camp.colonists[0].hunger = 1.0;
    draft(&mut camp, 0);
    step(&mut camp, &mut m, 60);
    assert_eq!(kind(&camp, 0), Some(TaskKind::Draft), "no eating and no work");
    assert_eq!(stage_at(&camp, 0), Some([0, 64, 0]));
    assert!(camp.ready_to_throw(0), "the persistent hold permits a potion throw");
    camp.draft(OWNER, id, false, false).unwrap();
    step(&mut camp, &mut m, 60);
    assert!(!camp.colonists[0].drafted);
    assert!(!camp.ready_to_throw(0));
    assert_ne!(kind(&camp, 0), Some(TaskKind::Draft), "undrafting restores normal behaviour");
}

#[test]
fn a_move_order_walks_them_there_and_a_far_one_is_not_taken() {
    let (mut camp, mut m) = camp(1);
    draft(&mut camp, 0);
    step(&mut camp, &mut m, 2);
    assert_eq!(camp.order_move(&m, OWNER, [200, 64, 0], false), Err(Refusal::NobodyDrafted));
    assert_eq!(camp.order_move(&m, OWNER, [8, 64, 0], false), Ok(1));
    step(&mut camp, &mut m, 200);
    assert!(dist2(m.pos[&camp.colonists[0].id], [8, 64, 0]) <= 2.0, "{:?}", m.pos[&camp.colonists[0].id]);
    assert_eq!(kind(&camp, 0), Some(TaskKind::Draft));
}

#[test]
fn a_drafted_move_sprints_and_stops_on_arrival() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    draft(&mut camp, 0);
    step(&mut camp, &mut m, 2);
    assert_eq!(camp.order_move(&m, OWNER, [8, 64, 0], false), Ok(1));
    camp.tick(&mut m);
    assert_eq!(m.sprinting.get(&id), Some(&true));
    step(&mut camp, &mut m, 200);
    assert_eq!(m.sprinting.get(&id), Some(&false));
}

#[test]
fn leg_injury_interrupts_a_drafted_sprint_until_healed() {
    use crate::core::body::{Damage, Kind};
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    draft(&mut camp, 0);
    step(&mut camp, &mut m, 2);
    camp.order_move(&m, OWNER, [20, 64, 0], false).unwrap();
    camp.tick(&mut m);
    let pos = m.pos[&id];
    camp.run_stage(0, &mut m, pos, 2);
    assert_eq!(m.sprinting.get(&id), Some(&true));
    let leg = camp.colonists[0].body.all(Kind::Leg)[0];
    camp.colonists[0].body.hurt(leg, 18.0, Damage::Stab);
    camp.run_stage(0, &mut m, pos, 3);
    assert_eq!(m.sprinting.get(&id), Some(&false));
    assert_eq!(m.walk_speeds[&id], crate::core::camp::SPEED * crate::core::traits::move_mult(&camp.colonists[0].traits) * f64::from(crate::core::research_effects::walk_mult(&camp)));
    camp.colonists[0].body.parts[leg].injuries.clear();
    camp.run_stage(0, &mut m, pos, 4);
    assert_eq!(m.sprinting.get(&id), Some(&true));
}

#[test]
fn injured_archer_walks_to_the_same_tactical_target_and_sprints_after_healing() {
    use crate::core::body::{Damage, Kind};
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    let foe = [4.5, 64.0, 0.5];
    zombie(&mut m, foe);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", foe, true), 0);
    let pos = m.pos[&id];
    camp.run_stage(0, &mut m, pos, 0);
    assert_eq!(m.sprinting.get(&id), Some(&true));
    let target = m.target[&id];
    let leg = camp.colonists[0].body.all(Kind::Leg)[0];
    camp.colonists[0].body.hurt(leg, 18.0, Damage::Stab);
    camp.run_stage(0, &mut m, pos, 1);
    assert_eq!(m.sprinting.get(&id), Some(&false));
    assert_eq!(m.target[&id], target);
    assert_eq!(m.walk_speeds[&id], crate::core::camp::SPEED);
    camp.colonists[0].body.parts[leg].injuries.clear();
    camp.run_stage(0, &mut m, pos, 2);
    assert_eq!(m.sprinting.get(&id), Some(&true));
}

#[test]
fn only_a_nearby_drafted_colonist_makes_a_click_a_move_order() {
    let (mut camp, m) = camp(1);
    let id = camp.colonists[0].id;
    let takes = |camp: &Camp, who: u128, at: Vec3, block: Pos| camp.takes_move_click(who, false, at, block, |_| m.colonist_pos(id));
    let near = [2.0, 64.0, 0.0];
    assert!(!takes(&camp, OWNER, near, [8, 64, 0]), "nobody is drafted");
    draft(&mut camp, 0);
    assert!(takes(&camp, OWNER, near, [8, 64, 0]));
    assert!(!takes(&camp, OWNER, [200.0, 64.0, 0.0], [200, 64, 2]), "the drafted are far from the player");
    assert!(!takes(&camp, OWNER, near, [100, 64, 0]), "the block is far from the player");
    assert!(!takes(&camp, OWNER + 1, near, [8, 64, 0]), "a stranger commands nobody");
    assert!(!camp.takes_move_click(OWNER, false, near, [8, 64, 0], |_| None), "an unloaded colonist hears nothing");
    assert_eq!(camp.order_move(&m, OWNER, [8, 65, 0], false), Ok(1));
}

#[test]
fn an_attack_order_overrides_ignore_and_ends_with_the_target() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    camp.set_response(id, Some(Response::Ignore));
    draft(&mut camp, 0);
    assert_eq!(camp.response_of(&camp.colonists[0]), Response::Attack);
    zombie(&mut m, [20.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 2);
    assert!(!defending(&camp, 0), "out of reach of its post");
    assert_eq!(camp.order_attack(&m, OWNER, 9, false), Ok(1));
    step(&mut camp, &mut m, 2);
    assert!(defending(&camp, 0), "{:?}", kind(&camp, 0));
    m.creatures.clear();
    m.raid.raiders.clear();
    step(&mut camp, &mut m, 60);
    assert_eq!(kind(&camp, 0), Some(TaskKind::Draft));
}

#[test]
fn drafting_follows_the_rank_rule() {
    let (mut camp, m) = camp(1);
    let id = camp.colonists[0].id;
    let (friend, officer) = (21, 22);
    camp.permissions.set_rank(friend, Rank::Friend);
    camp.permissions.set_rank(officer, Rank::Officer);
    assert_eq!(camp.draft(99, id, true, false), Err(Refusal::NotAllowed));
    assert_eq!(camp.draft(friend, id, true, false), Err(Refusal::NotAllowed));
    assert_eq!(camp.draft(officer, id, true, false), Ok(()));
    assert_eq!(camp.order_move(&m, friend, [1, 64, 0], false), Err(Refusal::NotAllowed));
    camp.rt.rules.draft_permission_rank = "owner".into();
    assert_eq!(camp.draft(officer, id, false, false), Err(Refusal::NotAllowed));
    assert_eq!(camp.draft(99, id, false, true), Ok(()), "an operator bypasses");
    camp.rt.rules.draft_permission_rank = "friend".into();
    assert_eq!(camp.draft(friend, id, true, false), Ok(()));
}

#[test]
fn a_member_drafts_where_the_rule_trusts_members_or_anyone_less() {
    let (mut camp, _) = camp(1);
    let ranks = [Rank::Officer, Rank::Member, Rank::Friend, Rank::Visitor, Rank::Neutral, Rank::Hostile];
    for (player, rank) in (30..).zip(ranks) {
        camp.permissions.set_rank(player, rank);
    }
    for (rule, trusted) in [("owner", 0), ("officer", 1), ("member", 2), ("friend", 3), ("nonsense", 1)] {
        camp.rt.rules.draft_permission_rank = rule.into();
        assert!(camp.may_draft(OWNER, false), "{rule}");
        for (i, rank) in ranks.into_iter().enumerate() {
            assert_eq!(camp.may_draft(30 + i as u128, false), i < trusted, "{rank:?} under {rule}");
        }
    }
    for rule in ["owner", "officer", "member", "friend"] {
        assert!(camp.rt.rules.set("draft_permission_rank", rule).is_ok(), "{rule}");
    }
    assert!(camp.rt.rules.set("draft_permission_rank", "hostile").is_err());
}

#[test]
fn going_down_ends_the_draft_and_the_downed_cannot_be_drafted() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    draft(&mut camp, 0);
    camp.colonists[0].body.blood = 0.15;
    camp.update_downed(0, &mut m, 0);
    assert!(!camp.colonists[0].drafted);
    assert_eq!(camp.draft(OWNER, id, true, false), Err(Refusal::CannotDraft));
}

#[test]
fn a_player_gets_one_request_every_few_ticks() {
    let mut gate = OrderGate::default();
    assert!(gate.pass(1, 100));
    assert!(!gate.pass(1, 101));
    assert!(gate.pass(2, 101), "each player has its own");
    assert!(gate.pass(1, 104));
}

fn archer(m: &mut Mock, camp: &Camp, arrows: u32) -> ColonistId {
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:bow".into());
    if arrows > 0 {
        m.cargo.entry(id).or_default().insert(ARROW.into(), arrows);
    }
    id
}

#[test]
fn an_archer_backs_off_and_spends_arrows() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 3);
    zombie(&mut m, [4.5, 64.0, 0.5]);
    let before = m.pos[&id];
    step(&mut camp, &mut m, 40);
    assert!(!m.shots.is_empty(), "it shot");
    assert_eq!(m.cargo[&id].get(ARROW).copied().unwrap_or(0), 3 - m.shots.len() as u32);
    assert!(m.pos[&id][0] < before[0], "away from the zombie: {:?}", m.pos[&id]);
}

#[test]
fn an_archer_shoots_from_range_without_closing_and_holds_fire_behind_a_colonist() {
    let (mut camp, mut m) = camp(2);
    let id = archer(&mut m, &camp, 16);
    let friend = camp.colonists[1].id;
    camp.set_response(friend, Some(Response::Ignore));
    m.frozen.push(friend);
    m.pos.insert(friend, [5.0, 64.0, 0.5]);
    m.pos.insert(id, [0.0, 64.0, 0.5]);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 0);
    camp.rt.threats = m.creatures.clone();
    camp.run_stage(0, &mut m, [0.0, 64.0, 0.5], 0);
    assert!(m.shots.is_empty(), "a colonist is in the line");
    m.pos.insert(friend, [5.0, 64.0, 8.0]);
    camp.run_stage(0, &mut m, [0.0, 64.0, 0.5], 1);
    assert!(m.shots.is_empty());
    camp.run_stage(0, &mut m, [0.0, 64.0, 0.5], 21);
    assert_eq!(m.shots.len(), 1);
}

#[test]
fn ranged_planning_and_attack_follow_live_threshold_changes() {
    use crate::core::body::{Kind, Side};
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 16);
    camp.colonists[0].hired = Some(Work::Hunt);
    let arm = camp.colonists[0].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[0].body.parts[arm].scar = 0.7;
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    let at = m.pos[&id];
    assert!(camp.shoot_stage(0, &mut m, at, 9, 0));
    assert!(camp.bow_draw_cue(id, 0).is_some());
    camp.rt.rules.set("hand_min_efficiency_percent", "40").unwrap();
    assert!(camp.plan_bow(0, &m, 0).is_none());
    assert!(!camp.shoot_stage(0, &mut m, at, 9, 1));
    assert!(camp.bow_draw_cue(id, 1).is_none());
    camp.rt.rules.set("hand_min_efficiency_percent", "20").unwrap();
    assert!(camp.shoot_stage(0, &mut m, at, 9, 2));
    assert!(camp.bow_draw_cue(id, 2).is_some());
}

#[test]
fn ranged_action_and_planning_follow_current_working_hands() {
    use crate::core::body::{Kind, Side, State};

    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 16);
    camp.colonists[0].hired = Some(Work::Hunt);
    m.cargo.get_mut(&id).unwrap().remove(ARROW);
    m.containers.get_mut(&STOCK).unwrap().insert(ARROW.into(), 16);
    camp.rt.stockpiles = vec![STOCK];
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    let at = m.pos[&id];
    let left = camp.colonists[0].body.find(Kind::Hand, Side::Left).unwrap();
    let right = camp.colonists[0].body.find(Kind::Hand, Side::Right).unwrap();
    assert!(crate::core::ranged::weapon_for(&m, id, &camp.colonists[0].body, crate::core::hand_use::MIN_HAND_EFFICIENCY).is_some());
    camp.colonists[0].body.force_state(left, State::Missing);
    assert!(crate::core::ranged::weapon_for(&m, id, &camp.colonists[0].body, crate::core::hand_use::MIN_HAND_EFFICIENCY).is_none());
    assert!(camp.plan_bow(0, &m, 0).is_none());
    assert!(!camp.shoot_stage(0, &mut m, at, 9, 0));
    camp.colonists[0].body.force_state(right, State::Missing);
    assert!(!camp.shoot_stage(0, &mut m, at, 9, 0));
    assert!(m.shots.is_empty());
    camp.colonists[0].body.force_state(left, State::Fitted { item: "prosthetic_hand".into(), efficiency: 1.0 });
    assert!(!camp.shoot_stage(0, &mut m, at, 9, 0));
    camp.colonists[0].body.force_state(right, State::Fitted { item: "prosthetic_hand".into(), efficiency: 1.0 });
    assert!(crate::core::ranged::weapon_for(&m, id, &camp.colonists[0].body, crate::core::hand_use::MIN_HAND_EFFICIENCY).is_some());
    assert!(camp.plan_bow(0, &m, 0).is_some());
    m.cargo.get_mut(&id).unwrap().insert(ARROW.into(), 16);
    assert!(camp.shoot_stage(0, &mut m, at, 9, 0));
    assert!(camp.bow_draw_cue(id, 0).is_some());
    assert!(m.shots.is_empty());

    camp.colonists[0].body.force_state(left, State::Missing);
    assert!(!camp.shoot_stage(0, &mut m, at, 9, 20));
    assert!(camp.bow_draw_cue(id, 20).is_none());
    assert!(m.shots.is_empty());

    camp.colonists[0].body.force_state(left, State::Fitted { item: "prosthetic_hand".into(), efficiency: 1.0 });
    assert!(camp.shoot_stage(0, &mut m, at, 9, 21));
    assert!(m.shots.is_empty());
    assert!(camp.shoot_stage(0, &mut m, at, 9, 41));
    assert_eq!(m.shots.len(), 1);
}

#[test]
fn archer_switches_at_close_range_and_draws_afresh_after_retreat() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    m.cargo.entry(id).or_default().insert("minecraft:iron_sword".into(), 1);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    let threat = camp.rt.threats[0].clone();
    camp.engage(0, &threat, 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    assert!(camp.bow_draw_cue(id, 0).is_some());
    camp.rt.threats[0].pos = [2.0, 64.0, 0.5];
    camp.run_stage(0, &mut m, at, 1);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:iron_sword");
    assert!(camp.bow_draw_cue(id, 1).is_none());
    camp.rt.threats[0].pos = [4.0, 64.0, 0.5];
    camp.run_stage(0, &mut m, at, 2);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:iron_sword");
    camp.rt.threats[0].pos = [10.0, 64.0, 0.5];
    camp.run_stage(0, &mut m, at, 3);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:bow");
    assert!(camp.bow_draw_cue(id, 3).is_some());
    camp.run_stage(0, &mut m, at, 20);
    assert!(m.shots.is_empty());
    camp.run_stage(0, &mut m, at, 23);
    assert_eq!(m.shots.len(), 1);
}

#[test]
fn archer_failed_switch_keeps_the_ranged_policy() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    m.cargo.entry(id).or_default().insert("minecraft:iron_sword".into(), 1);
    m.refuse_ranged_switch = true;
    zombie(&mut m, [2.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    let threat = camp.rt.threats[0].clone();
    camp.engage(0, &threat, 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:bow");
    assert!(m.target.contains_key(&id));
}

#[test]
fn archer_waits_for_two_hands_and_a_successful_restore() {
    use crate::core::body::{Kind, Side, State};
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    m.cargo.entry(id).or_default().insert("minecraft:iron_sword".into(), 1);
    zombie(&mut m, [2.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    let threat = camp.rt.threats[0].clone();
    camp.engage(0, &threat, 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    let left = camp.colonists[0].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[0].body.force_state(left, State::Missing);
    camp.rt.threats[0].pos = [10.0, 64.0, 0.5];
    camp.run_stage(0, &mut m, at, 1);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:iron_sword");
    camp.colonists[0].body.force_state(left, State::Fitted { item: "prosthetic_hand".into(), efficiency: 1.0 });
    m.refuse_ranged_switch = true;
    camp.run_stage(0, &mut m, at, 2);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:iron_sword");
    assert!(camp.bow_draw_cue(id, 2).is_none());
    m.refuse_ranged_switch = false;
    camp.run_stage(0, &mut m, at, 3);
    assert_eq!(m.equipment[&id][&Slot::MainHand], "minecraft:bow");
    assert!(camp.bow_draw_cue(id, 3).is_some());
}

#[test]
fn an_archer_with_no_arrows_takes_them_from_stock_when_the_foe_is_far() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 0);
    m.containers.get_mut(&STOCK).unwrap().insert(ARROW.into(), 40);
    camp.rt.stockpiles = vec![STOCK];
    zombie(&mut m, [12.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [12.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    assert_eq!(stage_at(&camp, 0), Some(STOCK));
}

#[test]
fn bow_wears_durability_and_breaks_after_last_shot() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    m.tool_damage.insert((id, "minecraft:bow".into()), 382);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    camp.run_stage(0, &mut m, at, 20);
    assert_eq!(m.shots.len(), 1);
    assert_eq!(m.tool_damage.get(&(id, "minecraft:bow".into())).copied(), Some(383));
    assert!(m.equipment[&id].contains_key(&Slot::MainHand));
    camp.run_stage(0, &mut m, at, 20 + crate::core::ranged::SHOT_EVERY);
    camp.run_stage(0, &mut m, at, 40 + crate::core::ranged::SHOT_EVERY);
    assert_eq!(m.shots.len(), 2);
    assert_eq!(m.worn_out, vec!["minecraft:bow".to_owned()]);
    assert!(!m.equipment[&id].contains_key(&Slot::MainHand), "broken bow is removed");
}

#[test]
fn a_queued_shot_that_is_refused_frees_the_cooldown_and_says_why() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    camp.run_stage(0, &mut m, at, 20);
    assert!(camp.rt.shots.contains_key(&id));
    camp.shot_resolved(id, Err(crate::core::Reason::Refused("no arrow".into())));
    assert!(!camp.rt.shots.contains_key(&id));
    assert_eq!(camp.bow_last_release(id), Some("refused: Refused(\"no arrow\")"));
    camp.shot_resolved(id, Ok(()));
    assert_eq!(camp.bow_last_release(id), Some("fired"));
}

#[test]
fn logical_bow_uses_loaded_range_warmup_and_cooldown() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 8);
    let bow = "foundry_settlements:short_bow";
    m.equipment.entry(id).or_default().insert(Slot::MainHand, bow.into());
    let mut profiles = crate::core::weapon_profiles::Registry::default();
    profiles.insert_json(bow, include_str!("../../../data/foundry_settlements/foundry_weapons/short_bow.json"), |_| true).unwrap();
    m.ranged_profiles.insert(bow.into(), profiles.get(bow).unwrap().clone());
    zombie(&mut m, [20.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [20.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    camp.run_stage(0, &mut m, at, 80);
    assert!(m.shots.is_empty());
    camp.run_stage(0, &mut m, at, 81);
    assert_eq!(m.shot_meta[0], (ARROW.into(), bow.into()));
    camp.run_stage(0, &mut m, at, 179);
    assert_eq!(m.shots.len(), 1);
    camp.run_stage(0, &mut m, at, 180);
    camp.run_stage(0, &mut m, at, 261);
    assert_eq!(m.shots.len(), 2);
}

fn crossbow_fight(arrows: u32) -> (Camp, Mock, ColonistId, Vec3) {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:crossbow".into());
    m.cargo.entry(id).or_default().insert(ARROW.into(), arrows);
    zombie(&mut m, [17.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [17.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    (camp, m, id, at)
}

fn run_to(camp: &mut Camp, m: &mut Mock, at: Vec3, from: u64, to: u64) {
    for t in from..=to {
        camp.run_stage(0, m, at, t);
    }
}

#[test]
fn crossbow_is_drawn_for_the_charge_time_then_loaded_once_and_shot() {
    let (mut camp, mut m, id, at) = crossbow_fight(8);
    let charge = crate::core::ranged::CROSSBOW_CHARGE;
    run_to(&mut camp, &mut m, at, 0, charge - 1);
    assert!(!m.crossbow_loaded.contains(&id), "still drawing");
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(8), "no arrow taken before the draw ends");
    camp.run_stage(0, &mut m, at, charge);
    assert!(m.crossbow_loaded.contains(&id));
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(7), "one arrow taken, once");
    camp.run_stage(0, &mut m, at, charge + 1);
    assert_eq!(m.shots.len(), 1, "crossbow shoots at 17 blocks once loaded");
    assert_eq!(m.shot_meta[0], (ARROW.into(), "minecraft:crossbow".into()));
    assert_eq!(m.tool_damage.get(&(id, "minecraft:crossbow".into())).copied(), Some(1));
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(7), "the shot takes no second arrow");
    camp.run_stage(0, &mut m, at, charge + 2);
    assert_eq!(m.shots.len(), 1, "drawing again");
    run_to(&mut camp, &mut m, at, charge + 3, 2 * charge + 3);
    assert_eq!(m.shots.len(), 2);
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(6));
}

#[test]
fn quick_charge_shortens_the_draw() {
    assert_eq!(crate::core::ranged::crossbow_charge_ticks(0), 25);
    assert_eq!(crate::core::ranged::crossbow_charge_ticks(3), 10);
    assert_eq!(crate::core::ranged::crossbow_charge_ticks(9), 0);
    let (mut camp, mut m, id, at) = crossbow_fight(4);
    m.quick_charge = 3;
    run_to(&mut camp, &mut m, at, 0, 9);
    assert!(!m.crossbow_loaded.contains(&id));
    camp.run_stage(0, &mut m, at, 10);
    assert!(m.crossbow_loaded.contains(&id));
}

#[test]
fn a_swap_mid_draw_keeps_every_arrow_and_restarts_the_draw() {
    let (mut camp, mut m, id, at) = crossbow_fight(4);
    run_to(&mut camp, &mut m, at, 0, 20);
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    camp.run_stage(0, &mut m, at, 21);
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(4), "a swap mid-draw loses no arrow");
    assert!(!m.crossbow_loaded.contains(&id));
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:crossbow".into());
    run_to(&mut camp, &mut m, at, 30, 40);
    assert!(!m.crossbow_loaded.contains(&id), "a new draw starts after the swap back");
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(4));
}

#[test]
fn research_tool_durability_wears_the_crossbow_less() {
    let (mut camp, mut m, id, at) = crossbow_fight(100);
    camp.research.grant(super::research_tests::node_with("TOOL_DURABILITY", 5));
    run_to(&mut camp, &mut m, at, 0, 2000);
    let shots = m.shots.len() as i32;
    assert!(shots > 40, "{shots}");
    let worn = m.tool_damage.get(&(id, "minecraft:crossbow".into())).copied().unwrap_or(0);
    assert!(worn < shots / 2, "{worn} wear for {shots} shots");
}

#[test]
fn a_colonist_that_leaves_the_fight_drops_its_crossbow_draw() {
    let (mut camp, mut m, id, at) = crossbow_fight(4);
    run_to(&mut camp, &mut m, at, 0, 5);
    let uuid = camp.colonists[0].uuid;
    assert!(camp.rt.crossbow_loads.contains_key(&uuid));
    camp.abort(0);
    assert!(camp.rt.crossbow_loads.is_empty());
    run_to(&mut camp, &mut m, at, 6, 8);
    camp.remove(id);
    assert!(camp.rt.crossbow_loads.is_empty());
}

#[test]
fn a_loaded_crossbow_still_fires_with_no_arrows_left() {
    let (mut camp, mut m, id, at) = crossbow_fight(1);
    run_to(&mut camp, &mut m, at, 0, 25);
    assert_eq!(m.cargo[&id].get(ARROW).copied().unwrap_or(0), 0);
    camp.run_stage(0, &mut m, at, 26);
    assert_eq!(m.shots.len(), 1);
}

#[test]
fn a_refused_crossbow_shot_leaves_the_loaded_state_alone() {
    let (mut camp, mut m, id, at) = crossbow_fight(2);
    m.crossbow_loaded.insert(id);
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:crossbow".into());
    camp.run_stage(0, &mut m, at, 0);
    assert_eq!(m.shots.len(), 1);
    assert!(m.crossbow_loaded.is_empty());
    camp.shot_resolved(id, Err(Reason::Refused("did not fire".into())));
    assert_eq!(m.cargo[&id].get(ARROW).copied(), Some(2));
}

#[test]
fn a_refused_crossbow_shot_is_retried_with_a_growing_wait() {
    for queued in [false, true] {
        let (mut camp, mut m, id, at) = crossbow_fight(2);
        m.crossbow_loaded.insert(id);
        m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:crossbow".into());
        m.crossbow_refuses = !queued;
        m.crossbow_queues = queued;
        for t in 0..=279 {
            let before = m.crossbow_tries;
            camp.run_stage(0, &mut m, at, t);
            if queued && m.crossbow_tries > before {
                camp.shot_resolved(id, Err(Reason::Refused("did not fire".into())));
            }
        }
        assert_eq!(m.crossbow_tries, 3, "tries at 0, 40 and 120 (queued: {queued})");
        assert!(m.crossbow_loaded.contains(&id));
        m.crossbow_refuses = false;
        m.crossbow_queues = false;
        camp.run_stage(0, &mut m, at, 280);
        assert_eq!(m.shots.len(), 1);
        camp.run_stage(0, &mut m, at, 281);
        assert!(camp.rt.crossbow_refusals.is_empty(), "a fired shot ends the backoff");
    }
}

#[test]
fn another_loaded_crossbow_fires_without_the_old_retry_wait() {
    let (mut camp, mut m, id, at) = crossbow_fight(2);
    m.crossbow_loaded.insert(id);
    m.crossbow_refuses = true;
    run_to(&mut camp, &mut m, at, 0, 131);
    assert_eq!(m.crossbow_tries, 3, "the first crossbow waits until tick 280");
    m.crossbow_stamp = 1;
    camp.run_stage(0, &mut m, at, 132);
    assert_eq!(m.crossbow_tries, 4, "the other crossbow is tried at once");
    run_to(&mut camp, &mut m, at, 133, 171);
    assert_eq!(m.crossbow_tries, 4);
    camp.run_stage(0, &mut m, at, 172);
    assert_eq!(m.crossbow_tries, 5, "its wait starts short again");
    m.crossbow_refuses = false;
    m.crossbow_stamp = 2;
    camp.run_stage(0, &mut m, at, 173);
    assert_eq!(m.shots.len(), 1);
}

#[test]
fn a_loaded_crossbow_counts_as_able_to_shoot_without_arrows() {
    let (camp, mut m, id, _) = crossbow_fight(0);
    let target = creature(9, "minecraft:zombie", [17.0, 64.0, 0.5], true);
    assert!(!camp.shootable(0, &m, &target));
    m.crossbow_loaded.insert(id);
    assert!(camp.shootable(0, &m, &target));
}

#[test]
fn archer_shoots_and_fetches_tipped_arrows() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 0);
    let tipped = "minecraft:tipped_arrow";
    m.containers.get_mut(&STOCK).unwrap().insert(tipped.into(), 6);
    camp.rt.stockpiles = vec![STOCK];
    zombie(&mut m, [12.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [12.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    assert_eq!(stage_at(&camp, 0), Some(STOCK), "fetches tipped arrows from stock");
    m.cargo.entry(id).or_default().insert(tipped.into(), 3);
    camp.engage(0, &creature(9, "minecraft:zombie", [12.0, 64.0, 0.5], true), 1);
    camp.run_stage(0, &mut m, at, 1);
    camp.run_stage(0, &mut m, at, 21);
    assert_eq!(m.shots.len(), 1);
    assert_eq!(m.shot_meta[0].0, tipped);
    assert_eq!(m.cargo[&id].get(tipped).copied(), Some(2));
}

/// Colonist 0 downed at the origin, colonist 1 ten blocks off, a near bed and a far one.
fn rescue_scene() -> (Camp, Mock, ColonistId) {
    let (mut camp, mut m) = camp(2);
    let patient = camp.colonists[0].id;
    m.pos.insert(camp.colonists[1].id, [10.0, 64.0, 0.0]);
    for at in [FAR_BED, BED] {
        m.blocks.insert(at, BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
        m.blocks.insert([at[0], at[1], at[2] + 1], BlockView::Block { id: "minecraft:red_bed".into(), mature: false });
        camp.rt.beds.push(at);
    }
    camp.colonists[0].body.blood = 0.15;
    camp.update_downed(0, &mut m, 0);
    (camp, m, patient)
}

fn rescuing(camp: &Camp, patient: ColonistId) -> Option<Pos> {
    let t = camp.colonists[1].task.as_ref()?;
    if t.kind != TaskKind::Job(JobKey::Rescue { patient: patient.0 }) {
        return None;
    }
    t.stages.iter().find_map(|s| match s.action {
        Action::Carry { to, .. } => Some(to),
        _ => None,
    })
}

#[test]
fn a_drafted_colonist_carries_to_the_nearest_bed_when_told() {
    let (mut camp, m, patient) = rescue_scene();
    draft(&mut camp, 1);
    assert_eq!(camp.order_rescue(&m, OWNER, patient, false), Ok(camp.colonists[1].id));
    let mut m = m;
    step(&mut camp, &mut m, 2);
    assert_eq!(rescuing(&camp, patient), Some(BED));
}

#[test]
fn no_rescue_starts_while_a_hostile_is_near_the_downed() {
    let (mut camp, mut m, patient) = rescue_scene();
    let helper = camp.colonists[1].id;
    camp.set_response(helper, Some(Response::Ignore));
    zombie(&mut m, [2.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 45);
    assert_eq!(rescuing(&camp, patient), None);
    assert!(camp.rt.carrying.is_empty());
    m.creatures.clear();
    m.raid.raiders.clear();
    assert!(run(&mut camp, &mut m, 2000, |_, m| m.laid.iter().any(|(p, _)| *p == patient)), "carried once it is safe");
}

#[test]
fn rescue_downed_off_leaves_them_unless_a_drafted_colonist_is_told() {
    let (mut camp, mut m, patient) = rescue_scene();
    camp.rt.rules.rescue_downed = false;
    step(&mut camp, &mut m, 60);
    assert_eq!(rescuing(&camp, patient), None);
    draft(&mut camp, 1);
    camp.order_rescue(&m, OWNER, patient, false).unwrap();
    step(&mut camp, &mut m, 2);
    assert_eq!(rescuing(&camp, patient), Some(BED));
}

#[test]
fn only_a_nearby_drafted_colonist_makes_an_entity_click_an_order() {
    let (mut camp, mut m) = camp(2);
    let soldier = camp.colonists[0].id;
    let patient_uuid = camp.colonists[1].uuid;
    let near = [2.0, 64.0, 0.0];
    let target = [6.0, 64.0, 0.0];
    assert!(!camp.takes_entity_click(OWNER, false, near, target, None, |_| m.colonist_pos(soldier)), "nobody is drafted");
    draft(&mut camp, 0);
    assert!(camp.takes_entity_click(OWNER, false, near, target, None, |_| m.colonist_pos(soldier)));
    assert!(!camp.takes_entity_click(OWNER, false, [200.0, 64.0, 0.0], [202.0, 64.0, 0.0], None, |_| m.colonist_pos(soldier)), "drafted too far");
    assert!(!camp.takes_entity_click(OWNER, false, near, [100.0, 64.0, 0.0], None, |_| m.colonist_pos(soldier)), "target too far");
    assert!(!camp.takes_entity_click(OWNER + 1, false, near, target, None, |_| m.colonist_pos(soldier)), "stranger commands nobody");
    assert!(!camp.takes_entity_click(OWNER, false, near, target, None, |_| None), "unloaded colonist hears nothing");
    assert!(!camp.takes_entity_click(OWNER, false, near, target, Some(patient_uuid), |_| m.colonist_pos(soldier)), "standing colonist is not rescued");
    camp.colonists[1].body.blood = 0.15;
    camp.update_downed(1, &mut m, 0);
    assert!(camp.takes_entity_click(OWNER, false, near, target, Some(patient_uuid), |_| m.colonist_pos(soldier)), "downed colonist is rescued");
}

#[test]
fn attack_order_works_on_non_monster_mobs() {
    let (mut camp, mut m) = camp(1);
    draft(&mut camp, 0);
    let wolf_at = [14.5, 64.0, 0.5];
    m.creatures.push(creature(12, "minecraft:wolf", wolf_at, false));
    m.raid.raiders.insert(12, ("minecraft:wolf", wolf_at));
    assert_eq!(camp.order_attack(&m, OWNER, 12, false), Ok(1));
    step(&mut camp, &mut m, 2);
    assert_eq!(kind(&camp, 0), Some(TaskKind::Job(JobKey::Defend { target: 12 })));
}

#[test]
fn draft_orders_survive_save_and_reload() {
    let (mut camp, mut m) = camp(1);
    draft(&mut camp, 0);
    assert_eq!(camp.order_move(&m, OWNER, [8, 64, 0], false), Ok(1));
    let json = serde_json::to_string(&camp).unwrap();
    let mut reloaded: Camp = serde_json::from_str(&json).unwrap();
    assert!(reloaded.colonists[0].drafted);
    assert_eq!(reloaded.colonists[0].draft_order, Some(crate::core::draft::DraftOrder::Hold([8, 64, 0])));
    step(&mut reloaded, &mut m, 200);
    assert!(dist2(m.pos[&reloaded.colonists[0].id], [8, 64, 0]) <= 2.0);

    zombie(&mut m, [16.5, 64.0, 0.5]);
    assert_eq!(reloaded.order_attack(&m, OWNER, 9, false), Ok(1));
    let json = serde_json::to_string(&reloaded).unwrap();
    let mut reloaded_attack: Camp = serde_json::from_str(&json).unwrap();
    step(&mut reloaded_attack, &mut m, 2);
    assert!(defending(&reloaded_attack, 0), "resumes attack order after reload");

    let (mut rcamp, mut rm, patient) = rescue_scene();
    draft(&mut rcamp, 1);
    rcamp.order_rescue(&rm, OWNER, patient, false).unwrap();
    let json = serde_json::to_string(&rcamp).unwrap();
    let mut reloaded_rescue: Camp = serde_json::from_str(&json).unwrap();
    reloaded_rescue.rt.beds = vec![FAR_BED, BED];
    reloaded_rescue.update_downed(0, &mut rm, 0);
    step(&mut reloaded_rescue, &mut rm, 2);
    assert_eq!(rescuing(&reloaded_rescue, patient), Some(BED), "resumes rescue order after reload");
}

#[test]
fn command_baton_and_empty_hand_are_order_items() {
    use crate::core::draft::{COMMAND_BATON, is_baton, is_order_item};
    assert!(is_order_item(None));
    assert!(is_order_item(Some(COMMAND_BATON)));
    assert!(!is_order_item(Some("minecraft:iron_sword")));
    assert!(is_baton(Some(COMMAND_BATON)));
    assert!(!is_baton(None));
    assert!(!is_baton(Some("minecraft:stick")));
}

#[test]
fn command_baton_data_assets_and_lang_exist() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "data/foundry_settlements/sunrise/item/command_baton.json",
        "data/foundry_settlements/recipe/command_baton.json",
        "assets/foundry_settlements/items/command_baton.json",
        "assets/foundry_settlements/models/item/command_baton.json",
        "assets/foundry_settlements/textures/item/command_baton.png",
    ] {
        assert!(root.join(rel).is_file(), "missing {rel}");
    }
    let tab = std::fs::read_to_string(root.join("data/foundry_settlements/sunrise/creative_tab/main.json")).unwrap();
    assert!(tab.contains("foundry_settlements:command_baton"));
    for lang in ["assets/foundry_settlements/lang/en_us.json", "assets/foundry_settlements/lang/de_de.json"] {
        let text = std::fs::read_to_string(root.join(lang)).unwrap();
        assert!(text.contains("\"item.foundry_settlements.command_baton\""), "missing lang key in {lang}");
    }
}

#[test]
fn draw_requires_identity_and_cancels_on_abort_and_ammo_loss() {
    let (mut camp, mut m) = camp(2);
    let id = archer(&mut m, &camp, 3);
    let other = camp.colonists[1].id;
    m.pos.insert(other, [0.0, 64.0, 8.0]);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    m.missing_ranged_identity = true;
    camp.run_stage(0, &mut m, at, 0);
    assert!(camp.bow_draw_cue(id, 0).is_none());
    camp.run_stage(0, &mut m, at, 30);
    assert!(m.shots.is_empty());
    m.missing_ranged_identity = false;
    camp.run_stage(0, &mut m, at, 31);
    assert_eq!(camp.bow_draw_cue(id, 31).unwrap().started_at, 31);
    camp.rt.bow_draws.start(camp.colonists[1].uuid, 31, 20, "minecraft:bow", 9, [0.0; 3]);
    camp.abort(0);
    assert!(camp.bow_draw_cue(id, 31).is_none());
    assert!(camp.bow_draw_cue(other, 31).is_some());
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 32);
    camp.run_stage(0, &mut m, at, 32);
    m.cargo.get_mut(&id).unwrap().remove(ARROW);
    camp.run_stage(0, &mut m, at, 52);
    assert!(camp.bow_draw_cue(id, 52).is_none());
    assert!(m.shots.is_empty());
}

#[test]
fn draw_restarts_for_changed_identity_and_cancels_on_hand_loss() {
    let (mut camp, mut m) = camp(1);
    let id = archer(&mut m, &camp, 3);
    zombie(&mut m, [10.0, 64.0, 0.5]);
    camp.rt.threats = m.creatures.clone();
    camp.engage(0, &creature(9, "minecraft:zombie", [10.0, 64.0, 0.5], true), 0);
    let at = m.pos[&id];
    camp.run_stage(0, &mut m, at, 0);
    m.ranged_identity_offset = 1;
    camp.run_stage(0, &mut m, at, 20);
    assert!(m.shots.is_empty());
    assert_eq!(camp.bow_draw_cue(id, 20).unwrap().started_at, 20);
    let body = &mut camp.colonists[0].body;
    let hand = body.find(crate::core::body::Kind::Hand, crate::core::body::Side::Left).unwrap();
    body.force_state(hand, crate::core::body::State::Missing);
    camp.run_stage(0, &mut m, at, 40);
    assert!(camp.bow_draw_cue(id, 40).is_none());
    assert!(m.shots.is_empty());
}

fn lose(camp: &mut Camp, kind: crate::core::body::Kind, side: crate::core::body::Side) {
    let body = &mut camp.colonists[0].body;
    let part = body.find(kind, side).unwrap();
    body.force_state(part, crate::core::body::State::Missing);
}

fn holding(m: &mut Mock, id: ColonistId, main: &str) {
    let worn = m.equipment.entry(id).or_default();
    worn.insert(Slot::MainHand, main.into());
    worn.insert(Slot::OffHand, "minecraft:shield".into());
}

fn carried(m: &Mock, id: ColonistId, item: &str) -> u32 {
    m.cargo.get(&id).and_then(|cargo| cargo.get(item)).copied().unwrap_or(0)
}

#[test]
fn losing_a_hand_puts_the_bow_and_shield_in_the_inventory_once() {
    use crate::core::body::{Kind, Side};
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    holding(&mut m, id, "minecraft:bow");
    camp.tick(&mut m);
    assert_eq!(m.equipment[&id].len(), 2, "two good hands keep both");
    lose(&mut camp, Kind::Hand, Side::Left);
    for _ in 0..3 {
        m.advance();
        camp.tick(&mut m);
    }
    assert!(!m.equipment[&id].contains_key(&Slot::MainHand));
    assert!(!m.equipment[&id].contains_key(&Slot::OffHand));
    assert_eq!((carried(&m, id, "minecraft:bow"), carried(&m, id, "minecraft:shield")), (1, 1));
}

#[test]
fn one_hand_keeps_a_one_handed_weapon_and_no_hand_keeps_nothing() {
    use crate::core::body::{Kind, Side};
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    holding(&mut m, id, "minecraft:iron_sword");
    lose(&mut camp, Kind::Arm, Side::Right);
    camp.release_lost_hands(0, &mut m);
    assert_eq!(m.equipment[&id].get(&Slot::MainHand).map(String::as_str), Some("minecraft:iron_sword"));
    assert_eq!(carried(&m, id, "minecraft:shield"), 1);
    lose(&mut camp, Kind::Arm, Side::Left);
    camp.release_lost_hands(0, &mut m);
    assert!(m.equipment[&id].is_empty());
    assert_eq!((carried(&m, id, "minecraft:iron_sword"), carried(&m, id, "minecraft:shield")), (1, 1));
}

#[test]
fn the_light_shown_in_a_lost_hand_never_becomes_an_item() {
    use crate::core::body::{Kind, Side};
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    // A guard at night: by day no torch is lit.
    camp.colonists[0].hired = Some(Work::Guard);
    m.night = true;
    m.equipment.entry(id).or_default().insert(Slot::OffHand, "minecraft:torch".into());
    lose(&mut camp, Kind::Arm, Side::Left);
    camp.release_lost_hands(0, &mut m);
    assert_eq!(carried(&m, id, "minecraft:torch"), 0);
    let light = crate::core::lights::colonist_carried_light(&camp, &camp.colonists[0], &m).expect("the torch still shines");
    assert_eq!(light.offhand_item, None, "the lights pass takes the torch away");
}

#[test]
fn one_hand_takes_up_a_sword_but_not_a_bow() {
    use crate::core::body::{Kind, Side};
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    let carried_now = m.cargo.entry(id).or_default();
    carried_now.insert("minecraft:bow".into(), 1);
    carried_now.insert("minecraft:iron_sword".into(), 1);
    lose(&mut camp, Kind::Hand, Side::Left);
    let body = &camp.colonists[0].body;
    let min = crate::core::hand_use::MIN_HAND_EFFICIENCY;
    assert!(crate::core::hand_use::equip(body, &mut m, id, Slot::MainHand, Some("minecraft:bow"), min).is_err());
    assert!(crate::core::hand_use::equip(body, &mut m, id, Slot::MainHand, Some("minecraft:iron_sword"), min).is_ok());
    assert_eq!(carried(&m, id, "minecraft:bow"), 1);
}

#[test]
fn a_bows_accuracy_curve_reads_between_its_points() {
    use crate::core::ranged::hit_chance;
    use crate::core::weapon_profiles::AccuracyPoint;
    let curve = [AccuracyPoint { distance: 3.0, chance: 0.8 }, AccuracyPoint { distance: 13.0, chance: 0.4 }];
    assert_eq!(hit_chance(&curve, 1.0), 0.8);
    assert!((hit_chance(&curve, 8.0) - 0.6).abs() < 1e-9);
    assert_eq!(hit_chance(&curve, 40.0), 0.4);
    assert_eq!(hit_chance(&[], 40.0), 1.0);
}

#[test]
fn a_shot_lost_to_accuracy_flies_over_the_target_and_more_are_lost_far_away() {
    use crate::core::ranged::{loose, ShotSpec};
    use crate::core::weapon_profiles::AccuracyPoint;
    let curve = [AccuracyPoint { distance: 4.0, chance: 1.0 }, AccuracyPoint { distance: 20.0, chance: 0.3 }];
    let over = |distance: f64| {
        let (eye, chest) = ([0.0, 65.5, 0.0], [distance, 65.0, 0.0]);
        (0..400u64).filter(|&seed| {
            let v = loose(eye, chest, ShotSpec::for_weapon(false).speed, 1.0, &curve, 1.0, seed);
            let ticks = distance / v[0].hypot(v[2]);
            eye[1] + v[1] * ticks - 0.025 * ticks * ticks > chest[1] + 1.5
        }).count()
    };
    assert_eq!(over(3.0), 0);
    assert!((230..330).contains(&over(20.0)), "{}", over(20.0));
}

#[test]
fn an_archer_shoots_with_its_bows_accuracy() {
    let loosed = |chance: f64| {
        let (mut camp, mut m) = camp(1);
        let id = archer(&mut m, &camp, 8);
        let bow = "foundry_settlements:short_bow";
        m.equipment.entry(id).or_default().insert(Slot::MainHand, bow.into());
        let mut profiles = crate::core::weapon_profiles::Registry::default();
        profiles.insert_json(bow, include_str!("../../../data/foundry_settlements/foundry_weapons/short_bow.json"), |_| true).unwrap();
        let mut profile = profiles.get(bow).unwrap().clone();
        profile.accuracy = vec![crate::core::weapon_profiles::AccuracyPoint { distance: 0.0, chance }];
        m.ranged_profiles.insert(bow.into(), profile);
        zombie(&mut m, [20.0, 64.0, 0.5]);
        camp.rt.threats = m.creatures.clone();
        camp.engage(0, &creature(9, "minecraft:zombie", [20.0, 64.0, 0.5], true), 0);
        let at = m.pos[&id];
        camp.run_stage(0, &mut m, at, 0);
        camp.run_stage(0, &mut m, at, 81);
        m.shots[0].1[1]
    };
    assert!(loosed(0.0) > loosed(1.0) + 0.1);
}

#[test]
fn only_a_colonist_in_no_rush_and_not_building_may_crouch() {
    use crate::core::camp::may_crouch;
    use crate::core::jobs::Stage;
    let (mut camp, _) = camp(1);
    let mut with = |kind: TaskKind, action: Action| {
        camp.colonists[0].task = Some(Task::new(kind, vec![Stage::new([0, 64, 0], action)], vec![], 0));
        may_crouch(&camp.colonists[0])
    };
    assert!(with(TaskKind::Order, Action::Hold));
    assert!(with(TaskKind::Job(JobKey::Collect { handle: 1 }), Action::PickUp { handle: 1 }));
    assert!(!with(TaskKind::Flee, Action::Watch));
    assert!(!with(TaskKind::Draft, Action::Hold));
    assert!(!with(TaskKind::Job(JobKey::Place { order: 1, part: 0 }), Action::Hold));
    assert!(!with(TaskKind::Order, Action::Attack { target: 9 }));
    camp.colonists[0].task = None;
    assert!(may_crouch(&camp.colonists[0]));
    let leave = |escape| Some(crate::core::jail::Leave { to: [0, 64, 0], escape, armed: false, since: 0 });
    camp.colonists[0].leaving = leave(true);
    assert!(!may_crouch(&camp.colonists[0]), "a prisoner running away");
    camp.colonists[0].leaving = leave(false);
    assert!(may_crouch(&camp.colonists[0]), "one released walks out");
}

#[test]
fn the_camp_tells_the_world_who_may_crouch() {
    let (mut camp, mut m) = camp(3);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    draft(&mut camp, 0);
    camp.rt.downed_seen = true;
    camp.rt.downed.push(ids[1]);
    // The draft's task is taken up in the first tick, after the world was told.
    step(&mut camp, &mut m, 2);
    assert_eq!(ids.iter().map(|id| m.careful.get(id).copied()).collect::<Vec<_>>(), [Some(false), Some(false), Some(true)]);
}
