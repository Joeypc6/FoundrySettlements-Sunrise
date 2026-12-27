use super::*;
use crate::core::camp::Known;
use crate::core::diplomacy::{LEADER_SUCCESSION_DAYS, Precept, Roster};
use crate::core::factions::{DAY, FactionKind, Status};
use crate::core::sites::{Site, SiteKey, SiteState};

fn test_camp(owner: u128, roster: &Roster) -> Camp {
    let mut camp = Camp::new(owner, "Home", [0, 64, 0]);
    roster.apply(&mut camp.factions, 50);
    camp
}

fn colony_site(faction: FactionKind, pop: f32, tier: u8) -> Site {
    Site {
        key: SiteKey::Seed { set: 0, cx: 10, cz: 10 },
        pos: [168, 168],
        y: Some(64),
        faction: faction.slot(),
        state: SiteState::Inhabited,
        name: "Oakhaven".into(),
        style: "medieval_oak".into(),
        population: pop,
        wealth: 500.0,
        tier,
        last_tick: 0,
        ruined_at: None,
        built: 0,
        looted: Vec::new(),
        rechecked: 0,
    }
}

fn camp_site(faction: FactionKind, set: u8, pop: f32, tier: u8) -> Site {
    Site {
        key: SiteKey::Seed { set, cx: 20, cz: 20 },
        pos: [328, 328],
        y: Some(64),
        faction: faction.slot(),
        state: SiteState::Inhabited,
        name: "Skull Axe Camp".into(),
        style: "barbarian_camp".into(),
        population: pop,
        wealth: 200.0,
        tier,
        last_tick: 0,
        ruined_at: None,
        built: 0,
        looted: Vec::new(),
        rechecked: 0,
    }
}

#[test]
fn plan_colony_npcs_respects_cap_guards_and_leader_seat() {
    let mut roster = Roster::new(42);
    let site = colony_site(FactionKind::CivilSettlement, 20.0, 2);
    assert!(roster.assign_seat(FactionKind::CivilSettlement.slot(), site.key));
    // Re-assigning a seat when one already exists is a no-op.
    assert!(!roster.assign_seat(FactionKind::CivilSettlement.slot(), SiteKey::Seed { set: 0, cx: 99, cz: 99 }));

    let npcs = plan_npcs(&site, &roster, 12);
    assert_eq!(npcs.len(), 12);
    assert_eq!(npcs[0].role, NpcRole::Leader);
    assert_eq!(npcs[0].kind, COLONIST_KIND);
    assert!(npcs[0].name.as_ref().is_some_and(|n| n.starts_with("Mayor ")));
    assert_eq!(npcs[0].colour, "blue");

    let row = roster.get(FactionKind::CivilSettlement.slot()).unwrap();
    let expected_guards = guard_count(12, 2, &row.beliefs);
    // Slot 0 is Leader (counts within the guard slice when leader spawns); remaining guards are 1..expected_guards.
    let guard_or_leader = npcs.iter().filter(|n| matches!(n.role, NpcRole::Guard | NpcRole::Leader)).count();
    assert_eq!(guard_or_leader, expected_guards);
    assert!(npcs.iter().any(|n| n.role == NpcRole::Civilian));

    // When cap is 0, no NPCs are planned.
    assert!(plan_npcs(&site, &roster, 0).is_empty());
    // When Warlike, extra_defenders adds +2 guards.
    assert_eq!(guard_count(12, 1, &[]), 2);
    assert_eq!(guard_count(12, 1, &[Precept::Warlike]), 4);
}

#[test]
fn plan_camp_npcs_uses_culture_raider_mobs() {
    let mut roster = Roster::new(99);
    let site = camp_site(FactionKind::Barbarians, 2, 10.0, 3);
    roster.assign_seat(FactionKind::Barbarians.slot(), site.key);

    let npcs = plan_npcs(&site, &roster, 12);
    assert_eq!(npcs.len(), 10);
    assert_eq!(npcs[0].role, NpcRole::Leader);
    assert_eq!(npcs[0].kind, "foundry_settlements:chiefbarbarian");
    assert!(npcs[0].name.as_ref().is_some_and(|n| n.starts_with("Chieftain ")));
    assert!(npcs.iter().any(|n| n.kind == "foundry_settlements:archerbarbarian"));
    assert!(npcs.iter().any(|n| n.kind == "foundry_settlements:barbarian"));
    assert!(npcs.iter().all(|n| !n.is_colony && n.tier == 3));
}

#[test]
fn damage_goodwill_distinguishes_melee_and_ranged() {
    let roster = Roster::new(7);
    let mut camps = vec![test_camp(1, &roster)];
    let f = FactionKind::CivilSettlement.slot();
    let proud = camps[0].factions.get(f).unwrap().has(Precept::Proud);
    let mult = if proud { 1.25 } else { 1.0 };

    let start = camps[0].factions.get(f).unwrap().goodwill;
    assert!(apply_damage(&mut camps, f, Killer::Player(1), false, 4.0, 100));
    let after_melee = camps[0].factions.get(f).unwrap().goodwill;
    assert!((after_melee - (start - 8.0 * mult)).abs() < 1e-4);

    assert!(apply_damage(&mut camps, f, Killer::Player(1), true, 4.0, 200));
    let after_ranged = camps[0].factions.get(f).unwrap().goodwill;
    assert!((after_ranged - (after_melee - 6.0 * mult)).abs() < 1e-4);

    assert!(is_ranged_damage("minecraft:arrow"));
    assert!(is_ranged_damage("trident"));
    assert!(!is_ranged_damage("minecraft:player_attack"));
}

#[test]
fn chest_looting_applies_once_per_chest_in_inhabited_colony() {
    let roster = Roster::new(11);
    let mut camps = vec![test_camp(1, &roster)];
    let mut site = colony_site(FactionKind::CivilGuild, 6.0, 0);
    let f = FactionKind::CivilGuild.slot();
    let start = camps[0].factions.get(f).unwrap().goodwill;

    assert!(apply_chest_loot(&mut site, &mut camps, 1, [170, 65, 170], 1000));
    assert!((camps[0].factions.get(f).unwrap().goodwill - (start - 5.0)).abs() < 1e-4);
    // Same chest opened again does not penalize twice.
    assert!(!apply_chest_loot(&mut site, &mut camps, 1, [170, 65, 170], 1200));
    assert!((camps[0].factions.get(f).unwrap().goodwill - (start - 5.0)).abs() < 1e-4);
    // Different chest penalizes again.
    assert!(apply_chest_loot(&mut site, &mut camps, 1, [172, 65, 170], 1400));
    assert!((camps[0].factions.get(f).unwrap().goodwill - (start - 10.0)).abs() < 1e-4);

    // Raider camps do not trigger colony chest-loot penalty.
    let mut raider_site = camp_site(FactionKind::Barbarians, 2, 6.0, 0);
    assert!(!apply_chest_loot(&mut raider_site, &mut camps, 1, [330, 65, 330], 1500));
}

#[test]
fn kill_member_decrements_population_and_ruins_site_below_one() {
    let mut roster = Roster::new(13);
    let mut camps = vec![test_camp(1, &roster)];
    let mut evo = EvoState::default();
    let rules = Rules::default();
    let mut site = colony_site(FactionKind::CivilSettlement, 2.0, 1);
    let f = FactionKind::CivilSettlement.slot();
    roster.assign_seat(f, site.key);
    camps[0].remember_site(Known {
        key: site.key,
        pos: site.pos,
        faction: f,
        name: site.name.clone(),
        state: SiteState::Inhabited,
        seen_day: 1,
    });

    // First kill drops population from 2.0 to 1.0 (not destroyed yet).
    let out1 = apply_member_kill(&mut site, &mut roster, &mut camps, &mut evo, &rules, false, Some(Killer::Player(1)), true, 5000, 5000);
    assert!(!out1.site_destroyed);
    assert!(out1.counted_evolution_kill);
    assert_eq!(site.state, SiteState::Inhabited);
    assert!((site.population - 1.0).abs() < 1e-4);
    assert_eq!(evo.today.kills, 1);
    assert_eq!(evo.today.destroyed, 0);

    // Second kill drops population to 0.0 -> site ruined, seat cleared, goodwill <= -76 - 25 = -100, evolution destroyed +1.
    let out2 = apply_member_kill(&mut site, &mut roster, &mut camps, &mut evo, &rules, false, Some(Killer::Player(1)), true, 6000, 6000);
    assert!(out2.site_destroyed);
    assert_eq!(site.state, SiteState::Ruined);
    assert_eq!(site.ruined_at, Some(6000));
    assert_eq!(roster.get(f).unwrap().seat, None);
    assert_eq!(evo.today.kills, 2);
    assert_eq!(evo.today.destroyed, 1);
    assert_eq!(camps[0].factions.get(f).unwrap().status, Status::Hostile);
    assert_eq!(camps[0].factions.get(f).unwrap().goodwill, -100.0);
    assert_eq!(camps[0].known[0].state, SiteState::Ruined);
}

#[test]
fn killing_leader_penalizes_goodwill_and_succeeds_after_three_days() {
    let mut roster = Roster::new(21);
    let mut camps = vec![test_camp(1, &roster)];
    let mut evo = EvoState::default();
    let rules = Rules::default();
    let f = FactionKind::CivilGuild.slot();
    let mut site = colony_site(FactionKind::CivilGuild, 5.0, 0);
    roster.assign_seat(f, site.key);
    let old_leader = roster.get(f).unwrap().leader.clone();
    let start_gw = camps[0].factions.get(f).unwrap().goodwill;
    let proud = camps[0].factions.get(f).unwrap().has(Precept::Proud);
    let expected_loss = if proud { 25.0 * 1.25 } else { 25.0 };

    let out = apply_member_kill(&mut site, &mut roster, &mut camps, &mut evo, &rules, true, Some(Killer::Player(1)), true, 1000, 1000);
    assert!(out.leader_killed);
    assert!(!out.site_destroyed);
    assert!((camps[0].factions.get(f).unwrap().goodwill - (start_gw - expected_loss)).abs() < 1e-4);
    assert_eq!(roster.get(f).unwrap().leader_dead_at, Some(1000));
    // While leader is dead, no leader NPC is planned.
    assert!(plan_npcs(&site, &roster, 12).iter().all(|n| n.role != NpcRole::Leader));

    // Before 3 days: no succession yet.
    assert!(roster.tick_succession(1000 + LEADER_SUCCESSION_DAYS * DAY - 1).is_empty());
    // At 3 days: successor is named and leader_dead_at clears.
    let named = roster.tick_succession(1000 + LEADER_SUCCESSION_DAYS * DAY);
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].0, f);
    assert_ne!(named[0].1, old_leader);
    assert_eq!(roster.get(f).unwrap().leader_dead_at, None);
    assert!(plan_npcs(&site, &roster, 12).iter().any(|n| n.role == NpcRole::Leader));
}

#[test]
fn destroying_raider_camp_or_enemy_colony_rewards_nearby_non_hostile_enemies() {
    let mut roster = Roster::new(55);
    let mut camps = vec![test_camp(1, &roster)];
    let mut evo = EvoState::default();
    let rules = Rules::default();

    // CivilSettlement (0) is non-hostile to player and hostile to Barbarians (6).
    let friend = FactionKind::CivilSettlement.slot();
    let guild = FactionKind::CivilGuild.slot();
    assert_eq!(roster.relation(friend, FactionKind::Barbarians.slot()), Status::Hostile);

    // Known colony of CivilSettlement within 4096 blocks of the barbarian camp; CivilGuild too far (> 4096).
    camps[0].remember_site(Known {
        key: SiteKey::Seed { set: 0, cx: 30, cz: 30 },
        pos: [500, 500],
        faction: friend,
        name: "NearTown".into(),
        state: SiteState::Inhabited,
        seen_day: 1,
    });
    camps[0].remember_site(Known {
        key: SiteKey::Seed { set: 0, cx: 400, cz: 400 },
        pos: [6400, 6400],
        faction: guild,
        name: "FarGuild".into(),
        state: SiteState::Inhabited,
        seen_day: 1,
    });

    let start_friend = camps[0].factions.get(friend).unwrap().goodwill;
    let start_guild = camps[0].factions.get(guild).unwrap().goodwill;

    let mut barb_camp = camp_site(FactionKind::Barbarians, 2, 4.0, 1);
    let out = destroy_site(&mut barb_camp, &mut roster, &mut camps, &mut evo, &rules, Some(Killer::Player(1)), 2000, 2000);
    assert!(out.destroyed);
    assert_eq!(out.rewarded_factions, vec![friend]);
    assert!((camps[0].factions.get(friend).unwrap().goodwill - (start_friend + 8.0)).abs() < 1e-4);
    assert!((camps[0].factions.get(guild).unwrap().goodwill - start_guild).abs() < 1e-4);
    assert_eq!(evo.today.destroyed, 1);

    // Destroying a colony of a faction at war with CivilSettlement gives +20.
    // Find a colony faction hostile to CivilSettlement under this seed, or pick RoughUnion and ensure hostility.
    let mut enemy_colony = colony_site(FactionKind::RoughUnion, 5.0, 1);
    if roster.relation(friend, FactionKind::RoughUnion.slot()) == Status::Hostile {
        let before = camps[0].factions.get(friend).unwrap().goodwill;
        let out2 = destroy_site(&mut enemy_colony, &mut roster, &mut camps, &mut evo, &rules, Some(Killer::Player(1)), 3000, 3000);
        assert!(out2.destroyed);
        assert!(out2.rewarded_factions.contains(&friend));
        assert!((camps[0].factions.get(friend).unwrap().goodwill - (before + 20.0)).abs() < 1e-4);
    }
}

#[test]
fn old_roster_json_without_seat_or_leader_dead_at_loads_cleanly() {
    let old = r#"{"seed":42,"rows":[{"id":0,"name":"Oakhaven","leader":"Edda Thorn","generation":0,"beliefs":["Mercantile","Forgiving"]}]}"#;
    let roster: Roster = serde_json::from_str(old).unwrap();
    assert_eq!(roster.rows.len(), 1);
    assert_eq!(roster.rows[0].seat, None);
    assert_eq!(roster.rows[0].leader_dead_at, None);
}
