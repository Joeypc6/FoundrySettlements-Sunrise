use super::*;
use crate::core::camp::TaskKind;
use crate::core::defence;
use crate::core::fire;
use crate::core::jobs::JobKey;
use crate::core::permissions::Rank;
use crate::core::pvp::{
    Ask, ColonyPvpState, PvpPhase, PvpRaid, TICKS_PER_MINUTE, camp_tick, launch, tick,
};
use crate::core::pvp_battle::{self, Battle, SACK_TICKS};
use crate::core::raid_move;
use crate::core::rules::Rules;

const HOME: u128 = 7;
const THERE: u128 = 8;
const AWAY: Pos = [640, 64, 0];
const STORE: Pos = [641, 64, 0];
const IRON: &str = "minecraft:iron_ingot";
/// Ten blocks west of the store, far from the defenders.
const WEST: Vec3 = [630.5, 64.0, 0.5];
const AT_STORE: Vec3 = [641.5, 64.0, 1.5];

fn rules() -> Rules {
    Rules {
        pvp_raids_enabled: true,
        ..Rules::default()
    }
}

fn everyone(_: &[u128]) -> bool {
    true
}

fn raid(camps: &[Camp]) -> &PvpRaid {
    camps[0].pvp.outgoing.as_ref().unwrap()
}

fn battle(camps: &[Camp]) -> Battle {
    raid(camps).battle
}

fn noted(camp: &Camp, key: &str) -> usize {
    camp.rt.jail.notes.iter().filter(|l| l.key == key).count()
}

/// Stands attacker `k` at `at`, as its own colony's colonist and as the entity the defender sees.
fn stand(camps: &[Camp], m: &mut Mock, k: usize, at: Vec3) {
    m.pos.insert(camps[0].colonists[k].id, at);
    m.raid.raiders.insert(
        camps[0].colonists[k].uuid,
        ("foundry_settlements:colonist", at),
    );
}

fn brief_at(camps: &mut [Camp], m: &mut Mock, now: u64) {
    m.time = now;
    tick(camps, &rules(), &everyone, now);
}

/// A party of `n` guards has landed at "Brook", which has iron in its store, a guard and a civilian.
fn field(n: usize) -> (Vec<Camp>, Mock) {
    let mut m = Mock {
        time: 100,
        ..Mock::default()
    };
    let mut attacker = camp_with(n, &mut m);
    for c in &mut attacker.colonists {
        c.hired = Some(Work::Guard);
    }
    attacker.pvp.pvp_opt_in = true;
    let mut defender = Camp::new(THERE, "Brook", AWAY);
    defender.pvp.pvp_opt_in = true;
    defender.hall = Some(AWAY);
    // Ids are per colony in the game; the mock keys positions by id alone.
    defender.next_id = 100;
    let guard = defender.recruit(500, "Gale", 0).unwrap();
    defender.colonists[0].hired = Some(Work::Guard);
    let civilian = defender.recruit(501, "Vera", 0).unwrap();
    defender.colonists[1].priorities = Priorities([0; WORKS]);
    m.pos.insert(guard, [660.5, 64.0, 0.5]);
    m.pos.insert(civilian, [661.5, 64.0, 0.5]);
    defender.rt.stockpiles = vec![STORE];
    m.containers
        .insert(STORE, Counts::from([(IRON.to_owned(), 200)]));
    let mut camps = vec![attacker, defender];
    let party: Vec<ColonistId> = camps[0].colonists.iter().map(|c| c.id).collect();
    for id in party {
        camps[0].pvp_toggle_member(id);
    }
    launch(&mut camps, 0, 1, &rules(), &everyone, 100).unwrap();
    let eta = raid(&camps).until;
    brief_at(&mut camps, &mut m, eta);
    camps[0].pvp.outgoing.as_mut().unwrap().landed = true;
    for k in 0..n {
        stand(&camps, &mut m, k, WEST);
    }
    brief_at(&mut camps, &mut m, eta + 1);
    (camps, m)
}

/// Runs the world tick at `now`, then both colonies' PvP ticks.
fn settle(camps: &mut [Camp], m: &mut Mock, now: u64) {
    brief_at(camps, m, now);
    for camp in camps.iter_mut() {
        camp_tick(camp, m);
    }
}

fn assert_nothing_taken(camps: &[Camp], m: &Mock) {
    assert_eq!(m.containers[&STORE][IRON], 200);
    assert_eq!(camps[1].colonists.len(), 2);
    assert!(camps[1].kidnapped.is_empty() && camps[1].rt.pvp.seized.is_empty());
    assert!(raid(camps).loot.is_empty());
}

#[test]
fn holding_the_stores_sacks_them_and_only_then_is_anything_taken() {
    let (mut camps, mut m) = field(2);
    let ready = battle(&camps).ready_at;
    stand(&camps, &mut m, 0, AT_STORE);
    brief_at(&mut camps, &mut m, ready);
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(battle(&camps).breach_since, Some(ready));

    stand(&camps, &mut m, 0, WEST);
    m.time = ready + 100;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(
        battle(&camps).breach_since,
        None,
        "stepping away loses the hold"
    );

    stand(&camps, &mut m, 0, AT_STORE);
    let since = ready + 200;
    m.time = since;
    camp_tick(&mut camps[0], &mut m);
    m.time = since + SACK_TICKS - 1;
    camp_tick(&mut camps[0], &mut m);
    assert!(!battle(&camps).won);
    m.time = since + SACK_TICKS;
    camp_tick(&mut camps[0], &mut m);
    assert!(battle(&camps).won);
    assert_eq!(m.containers[&STORE][IRON], 200);

    settle(&mut camps, &mut m, since + SACK_TICKS + 20);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    assert_eq!(
        noted(&camps[0], "message.foundry_settlements.pvp_sacked"),
        1
    );
    brief_at(&mut camps, &mut m, since + SACK_TICKS + 40);
    assert_eq!(raid(&camps).loot[IRON], 200);
    assert_eq!(m.containers[&STORE].get(IRON).copied().unwrap_or(0), 0);
}

#[test]
fn a_party_with_nobody_left_standing_retreats_with_nothing() {
    let (mut camps, mut m) = field(3);
    let ready = battle(&camps).ready_at;
    for k in 0..2 {
        let id = camps[0].colonists[k].id;
        camps[0].rt.downed.push(id);
    }
    settle(&mut camps, &mut m, ready);
    assert_eq!(raid(&camps).phase, PvpPhase::Arrived, "one still stands");
    let last = camps[0].colonists[2].id;
    camps[0].rt.downed.push(last);
    brief_at(&mut camps, &mut m, ready + 20);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    assert_nothing_taken(&camps, &m);
    assert_eq!(
        noted(&camps[0], "message.foundry_settlements.pvp_beaten"),
        1
    );
    assert_eq!(
        noted(&camps[1], "message.foundry_settlements.pvp_driven_off"),
        1
    );
    camp_tick(&mut camps[0], &mut m);
    assert!(camps[0].pvp.outgoing.is_none(), "the downed stay behind");
}

#[test]
fn a_large_party_gives_up_under_a_tenth_standing() {
    let (mut camps, _) = field(2);
    camps[0].pvp.outgoing.as_mut().unwrap().battle.initial = 20;
    assert!(!pvp_battle::beaten(&camps[0]), "two of twenty are a tenth");
    let id = camps[0].colonists[0].id;
    camps[0].rt.downed.push(id);
    assert!(pvp_battle::beaten(&camps[0]));
}

#[test]
fn a_recall_in_the_middle_of_the_fight_takes_nothing() {
    let (mut camps, mut m) = field(2);
    let ready = battle(&camps).ready_at;
    stand(&camps, &mut m, 0, AT_STORE);
    settle(&mut camps, &mut m, ready);
    camps[0].rt.pvp.asks.push(Ask::Recall);
    settle(&mut camps, &mut m, ready + 20);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    settle(&mut camps, &mut m, ready + 40);
    assert_nothing_taken(&camps, &m);
}

#[test]
fn a_party_out_of_time_leaves_with_nothing() {
    let (mut camps, mut m) = field(2);
    let end = raid(&camps).until;
    settle(&mut camps, &mut m, end);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    settle(&mut camps, &mut m, end + 20);
    assert_nothing_taken(&camps, &m);
    assert_eq!(
        noted(&camps[0], "message.foundry_settlements.pvp_turned_back"),
        1
    );
}

#[test]
fn protection_that_starts_mid_way_sends_the_party_home_even_from_sacked_stores() {
    for allied in [false, true] {
        let (mut camps, mut m) = field(2);
        let rules = Rules {
            pvp_offline_grace_minutes: 1,
            ..rules()
        };
        camps[0].pvp.outgoing.as_mut().unwrap().battle.won = true;
        let now = m.time + 2 * TICKS_PER_MINUTE;
        m.time = now;
        if allied {
            assert!(camps[1].permissions.set_rank(HOME, Rank::Friend));
            tick(&mut camps, &rules, &everyone, now);
        } else {
            tick(
                &mut camps,
                &rules,
                &|players: &[u128]| !players.contains(&THERE),
                now,
            );
        }
        assert_eq!(raid(&camps).phase, PvpPhase::Returning, "allied {allied}");
        camp_tick(&mut camps[1], &mut m);
        tick(&mut camps, &rules, &everyone, now + 20);
        assert_nothing_taken(&camps, &m);
        assert_eq!(
            noted(&camps[0], "message.foundry_settlements.pvp_protected"),
            1
        );
    }
}

#[test]
fn a_world_turned_peaceful_sends_the_party_home() {
    let (mut camps, mut m) = field(2);
    m.peaceful = true;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(raid(&camps).phase, PvpPhase::Returning);
    assert_eq!(
        noted(&camps[0], "message.foundry_settlements.pvp_peaceful"),
        1
    );
}

#[test]
fn the_defender_sees_a_raid_until_the_party_leaves() {
    let (mut camps, mut m) = field(2);
    assert!(camps[1].under_attack());
    defence::threats(&mut camps[1], &m);
    assert_eq!(camps[1].rt.defence.raiders, [100, 101]);
    assert!(defence::guard_up(&camps[1], 0));
    let now = m.time;
    assert!(defence::shelter(&mut camps[1], 1, &mut m, now));
    assert_eq!(
        camps[1].colonists[1].status.key,
        "status.foundry_settlements.sheltering"
    );

    m.raid.on = true;
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(m.raid.bars.len(), 1);
    let fire = camps[1].pvp.camp_fires[0].pos;
    assert_eq!(m.block(fire).id(), Some("minecraft:campfire"));
    let saved: Camp = serde_json::from_str(&serde_json::to_string(&camps[1]).unwrap()).unwrap();
    assert_eq!(saved.pvp.camp_fires, camps[1].pvp.camp_fires);
    // That horn told of the arrival; the next one tells of the attack.
    m.raid.horns.clear();
    camp_tick(&mut camps[1], &mut m);
    assert!(
        m.raid.horns.is_empty(),
        "no attack horn while the party still waits"
    );
    let ready = battle(&camps).ready_at;
    brief_at(&mut camps, &mut m, ready);
    camp_tick(&mut camps[1], &mut m);
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(m.raid.horns, ["foundry_settlements:raid.raid_alert"]);
    assert_eq!(
        noted(&camps[1], "message.foundry_settlements.pvp_marching_in"),
        1
    );

    camps[0].rt.pvp.asks.push(Ask::Recall);
    brief_at(&mut camps, &mut m, ready + 20);
    camp_tick(&mut camps[1], &mut m);
    assert!(m.raid.bars.is_empty());
    assert!(camps[1].pvp.camp_fires.is_empty());
    assert_eq!(m.block(fire), BlockView::Air);
    assert!(!camps[1].under_attack());
}

fn goal(camp: &Camp) -> Pos {
    camp.colonists[0]
        .task
        .as_ref()
        .unwrap()
        .stages
        .front()
        .unwrap()
        .at
}

fn flat(a: Pos, b: Pos) -> f64 {
    f64::from(a[0] - b[0]).hypot(f64::from(a[2] - b[2]))
}

#[test]
fn the_party_waits_at_its_approach_and_then_marches_on_the_stores() {
    let (mut camps, mut m) = field(2);
    let approach = raid(&camps).approach;
    let start = [
        f64::from(approach[0]) + 0.5,
        64.0,
        f64::from(approach[2]) + 0.5,
    ];
    stand(&camps, &mut m, 0, start);
    let now = m.time;
    pvp_battle::step(&mut camps[0], 0, &mut m, now);
    assert!(
        flat(goal(&camps[0]), approach) <= 3.0,
        "{:?}",
        goal(&camps[0])
    );

    let ready = battle(&camps).ready_at;
    brief_at(&mut camps, &mut m, ready);
    pvp_battle::step(&mut camps[0], 0, &mut m, ready);
    assert!(
        flat(goal(&camps[0]), STORE) < flat(approach, STORE) - 5.0,
        "{:?}",
        goal(&camps[0])
    );
    assert_eq!(
        camps[0].colonists[0].status.key,
        "status.foundry_settlements.on_pvp_raid"
    );
}

#[test]
fn an_attacker_turns_on_a_guard_in_its_way_and_the_waiting_ends() {
    let (mut camps, mut m) = field(2);
    let beside = [631.5, 64.0, 0.5];
    m.pos.insert(camps[1].colonists[0].id, beside);
    m.raid
        .raiders
        .insert(500, ("foundry_settlements:colonist", beside));
    pvp_battle::sight(&mut camps[0], &m);
    let now = m.time;
    assert!(battle(&camps).preparing(now));
    pvp_battle::step(&mut camps[0], 0, &mut m, now);
    let kind = camps[0].colonists[0].task.as_ref().map(|t| &t.kind);
    assert!(
        matches!(kind, Some(TaskKind::Job(JobKey::Defend { target: 500 }))),
        "{kind:?}"
    );
    assert!(!battle(&camps).preparing(now));
}

#[test]
fn a_save_and_load_in_the_middle_keeps_the_fight_and_the_colonists() {
    let (mut camps, mut m) = field(2);
    let ready = battle(&camps).ready_at;
    stand(&camps, &mut m, 0, AT_STORE);
    brief_at(&mut camps, &mut m, ready);
    camp_tick(&mut camps[0], &mut m);
    let mut restored: Vec<Camp> = camps
        .iter()
        .map(|c| serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap())
        .collect();
    assert_eq!(restored[0].pvp, camps[0].pvp);
    for i in 0..2 {
        assert_eq!(restored[i].colonists.len(), camps[i].colonists.len());
    }
    restored[1].rt.stockpiles = vec![STORE];
    brief_at(&mut restored, &mut m, ready + SACK_TICKS);
    camp_tick(&mut restored[0], &mut m);
    assert!(battle(&restored).won);
}

#[test]
fn a_party_saved_before_battles_existed_loads_and_stays() {
    let (mut camps, mut m) = field(2);
    let mut saved = serde_json::to_value(&camps[0].pvp).unwrap();
    assert!(
        saved["outgoing"]
            .as_object_mut()
            .unwrap()
            .remove("battle")
            .is_some()
    );
    let old: ColonyPvpState = serde_json::from_value(saved).unwrap();
    camps[0].pvp = old;
    assert_eq!(battle(&camps), Battle::default());
    let now = m.time + 20;
    settle(&mut camps, &mut m, now);
    assert_eq!(raid(&camps).phase, PvpPhase::Arrived);
}

#[test]
fn raiders_set_fire_only_with_the_pvp_arson_rule() {
    let wall: Pos = [631, 64, 0];
    for allow in [false, true] {
        let (mut camps, mut m) = field(2);
        m.blocks.insert(
            wall,
            BlockView::Block {
                id: "minecraft:bookshelf".into(),
                mature: false,
            },
        );
        // The mob-raid arson rule is off in both runs: only the PvP rule decides.
        camps[1].rt.blaze.settings = fire::Settings {
            arson: false,
            ..fire::Settings::default()
        };
        camps[1].rt.rules.pvp_allow_arson = allow;
        let ready = battle(&camps).ready_at;
        brief_at(&mut camps, &mut m, ready);
        for k in 0..400 {
            m.time = ready + k * 40;
            camp_tick(&mut camps[1], &mut m);
        }
        assert_eq!(camps[1].fires.at(wall).is_some(), allow, "allow {allow}");
    }
}

#[test]
fn raiders_break_a_closed_door_in_their_way_when_raids_may() {
    let door: Pos = [631, 64, 0];
    for breaks in [false, true] {
        let (mut camps, mut m) = field(2);
        m.blocks.insert(
            door,
            BlockView::Block {
                id: "minecraft:test_door".into(),
                mature: false,
            },
        );
        camps[1].rt.raid_settings.break_doors = breaks;
        camps[1].rt.raid_settings.break_blocks = false;
        let ready = battle(&camps).ready_at;
        brief_at(&mut camps, &mut m, ready);
        for k in 0..2_000 {
            m.time = ready + k;
            camp_tick(&mut camps[1], &mut m);
        }
        assert_eq!(m.raid.broken.contains(&door), breaks, "breaks {breaks}");
        // Its walk is told to leave that door shut, or it would open it and never break it.
        assert_eq!(m.raid.left_shut.iter().any(|&(_, p)| p == door), breaks, "left shut {breaks}");
    }
}

#[test]
fn only_a_landed_party_wears_its_home_badge() {
    let (mut camps, mut m) = field(2);
    let (name, colour) = camps[0].pvp_badge(&camps[0].colonists[0]).unwrap();
    assert_eq!(name, "Test");
    assert_eq!(
        camps[0].pvp_badge(&camps[0].colonists[1]).unwrap().1,
        colour
    );
    assert_eq!(camps[1].pvp_badge(&camps[1].colonists[0]), None);
    camps[0].pvp.outgoing.as_mut().unwrap().landed = false;
    assert_eq!(camps[0].pvp_badge(&camps[0].colonists[0]), None);
    camps[0].pvp.outgoing.as_mut().unwrap().landed = true;
    camps[0].rt.pvp.asks.push(Ask::Recall);
    let now = m.time + 20;
    brief_at(&mut camps, &mut m, now);
    m.time = raid(&camps).until;
    camp_tick(&mut camps[0], &mut m);
    assert_eq!(camps[0].pvp_badge(&camps[0].colonists[0]), None);
}

fn player_at(m: &mut Mock, player: u128, at: Vec3) {
    m.raid.raiders.insert(player, ("minecraft:player", at));
}

fn foes(camps: &mut [Camp], m: &Mock) -> Vec<u64> {
    pvp_battle::sight(&mut camps[0], m);
    camps[0].rt.pvp.foes.iter().map(|c| c.handle).collect()
}

#[test]
fn the_party_fights_the_defending_colonys_players_and_nobody_else() {
    let (mut camps, mut m) = field(1);
    let beside = [631.5, 64.0, 0.5];
    let (friend, stranger, both) = (41, 42, 43);
    for player in [friend, stranger, both] {
        player_at(&mut m, player, beside);
    }
    assert!(camps[1].permissions.set_rank(friend, Rank::Friend));
    assert!(camps[1].permissions.set_rank(both, Rank::Friend));
    assert!(camps[0].permissions.set_rank(both, Rank::Officer));
    let now = m.time;
    pvp_battle::brief(&mut camps, now);
    assert_eq!(foes(&mut camps, &m), [friend as u64]);

    m.raid.raiders.remove(&friend);
    player_at(&mut m, THERE, beside);
    assert_eq!(foes(&mut camps, &m), [THERE as u64]);
    pvp_battle::step(&mut camps[0], 0, &mut m, now);
    let kind = camps[0].colonists[0].task.as_ref().map(|t| &t.kind);
    assert!(
        matches!(kind, Some(TaskKind::Job(JobKey::Defend { target })) if *target == THERE as u64),
        "{kind:?}"
    );
    assert!(!battle(&camps).preparing(now), "the fight ends the waiting");
}

/// A stone wall right east of the party's one fighter, and `checks` stuck checks while it stands there.
fn stuck_at_a_wall(breaks: bool, checks: u64) -> (Vec<Camp>, Mock, Option<Pos>) {
    let (mut camps, mut m) = field(1);
    m.raid.on = true;
    camps[1].rt.raid_settings.break_blocks = breaks;
    for y in 64..=66 {
        m.blocks.insert(
            [631, y, 0],
            BlockView::Block {
                id: "minecraft:stone".into(),
                mature: false,
            },
        );
    }
    let uuid = camps[0].colonists[0].uuid;
    let ready = battle(&camps).ready_at;
    let mut detour = None;
    for k in 0..checks {
        m.time = ready + k * 100;
        pvp_battle::brief(&mut camps, m.time);
        camp_tick(&mut camps[1], &mut m);
        pvp_battle::brief(&mut camps, m.time);
        let assault = camps[0].rt.pvp.assault.as_ref().unwrap();
        if detour.is_none() {
            detour = assault.detours.get(&uuid).copied();
            if detour.is_some() {
                pvp_battle::step(&mut camps[0], 0, &mut m, ready + k * 100);
                assert_eq!(Some(goal(&camps[0])), detour, "the fighter walks round");
            }
        }
    }
    (camps, m, detour)
}

#[test]
fn a_stuck_attacker_takes_the_raid_stuck_ladder() {
    let ladder = |camps: &[Camp]| {
        camps[1]
            .pvp
            .camp_fires
            .iter()
            .any(|r| r.placed == raid_move::LADDER)
    };
    let (mut camps, mut m, detour) = stuck_at_a_wall(false, 60);
    assert!(detour.is_some());
    assert!(ladder(&camps), "{:?}", camps[1].pvp.camp_fires);
    assert_eq!(m.block([630, 64, 0]).id(), Some(raid_move::LADDER));
    assert!(m.raid.broken.is_empty(), "breaking is off");

    camps[0].rt.pvp.asks.push(Ask::Recall);
    let now = m.time + 20;
    brief_at(&mut camps, &mut m, now);
    camp_tick(&mut camps[1], &mut m);
    assert_eq!(m.block([630, 64, 0]), BlockView::Air, "gone with the party");
    assert!(camps[1].pvp.camp_fires.is_empty());

    let (_, m, _) = stuck_at_a_wall(true, 60);
    assert!(m.raid.broken.contains(&[631, 64, 0]), "{:?}", m.raid.broken);
}

#[test]
fn an_attacker_that_keeps_moving_is_not_stuck() {
    let (mut camps, mut m) = field(1);
    m.raid.on = true;
    let ready = battle(&camps).ready_at;
    for k in 0..30 {
        m.time = ready + k * 100;
        stand(&camps, &mut m, 0, [600.5 + 2.5 * k as f64 % 20.0, 64.0, 0.5]);
        pvp_battle::brief(&mut camps, m.time);
        camp_tick(&mut camps[1], &mut m);
    }
    assert!(camps[1].pvp.camp_fires.is_empty() && m.raid.broken.is_empty());
    pvp_battle::brief(&mut camps, m.time);
    assert!(camps[0].rt.pvp.assault.as_ref().unwrap().detours.is_empty());
}

#[test]
fn the_debug_raid_opts_both_in_and_sends_every_colonist() {
    let (mut camps, mut m) = field(2);
    for camp in &mut camps {
        camp.pvp.pvp_opt_in = false;
    }
    camps[0].pvp.outgoing = None;
    camps[0].pvp.last_launched_raid_at = None;
    camps[1].pvp.last_raided_at = None;
    for c in &mut camps[0].colonists {
        c.hired = None;
    }
    crate::core::pvp::debug_raid(&mut camps, 0, 1);
    let now = m.time + 20;
    brief_at(&mut camps, &mut m, now);
    assert_eq!(raid(&camps).party.len(), 2);
    assert!(camps[1].pvp.pvp_opt_in);
}
