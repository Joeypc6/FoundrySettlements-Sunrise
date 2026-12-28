//! HAZARDS (#923, #924, #925): the settlement-wide hazards, the crashed relics and the ruin vaults.

use super::*;
use crate::core::animals::{AnimalData, Owner};
use crate::core::ash_fall;
use crate::core::hazards::{AshStage, Hum, HumKind, HumTier, ash_line, hum_mood, solar_light};
use crate::core::ruin_vaults::{self, Sleeper, Vault, Vaults};
use crate::core::war_machine::{Hull, TIER_TICKS, WAKE_RANGE, WarMachine};
use crate::core::world_file::WorldFile;

const AT: u64 = 1_000;

fn span(event: &str) -> [u64; 2] {
    let def = EventRegistry::shipped().get(event).cloned().unwrap();
    let rolls: Vec<u64> = (0..200).map(|s| def.duration.unwrap().roll_ticks(crate::core::recreation::roll(s))).collect();
    [*rolls.iter().min().unwrap(), *rolls.iter().max().unwrap()]
}

fn moods(camp: &Camp, key: &str) -> Vec<i32> {
    camp.colonists.iter().flat_map(|c| c.thoughts.list.iter().filter(|t| t.key == key).map(|t| t.raw)).collect()
}

// ---- HAZARDS1

#[test]
fn hazard_durations_stay_within_a_few_minecraft_days() {
    for (event, lo, hi) in [
        ("ash_fall", 36_000, 72_000),
        ("long_winter", 48_000, 96_000),
        ("lightning_storm", 6_000, 12_000),
        ("eerie_hum", 12_000, 36_000),
        ("calm_wind", 12_000, 36_000),
        ("power_storm", 3_600, 12_000),
    ] {
        let [a, b] = span(event);
        assert!(lo <= a && b <= hi, "{event}: {a}..{b}");
        assert!(b - a > (hi - lo) / 2, "{event} hardly varies: {a}..{b}");
    }
}

fn ash_for(w: &mut EventMockWorld, camp: &mut Camp, passes: std::ops::RangeInclusive<u64>) {
    camp.trade.events.ash.until = u64::MAX;
    for n in passes {
        camp.ash_pass(w, AT + n * 200);
    }
}

#[test]
fn hazard_ash_builds_from_mild_to_lethal_and_kills_once() {
    let mut w = EventMockWorld::default();
    let mut camp = test_camp(1);
    camp.trade.events.ash.start(AT, 72_000);
    let mut stages = Vec::new();
    let mut n = 0;
    while camp.colonists[0].ash_sickness < 1.0 {
        n += 1;
        ash_for(&mut w, &mut camp, n..=n);
        let stage = AshStage::of(camp.colonists[0].ash_sickness);
        if stages.last() != Some(&stage) {
            stages.push(stage);
        }
        assert!(w.killed.is_empty() || camp.colonists[0].ash_sickness >= 1.0);
    }
    assert_eq!(stages, [None, Some(AshStage::Mild), Some(AshStage::Moderate), Some(AshStage::Serious), Some(AshStage::Extreme)]);
    assert!((46_000..=50_000).contains(&(n * 200)), "two days in the open: {}", n * 200);
    ash_for(&mut w, &mut camp, n + 1..=n + 5);
    assert_eq!(w.killed, [camp.colonists[0].id]);
    let warned = camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ash_serious").count();
    assert_eq!(warned, 1);
}

#[test]
fn hazard_ash_spares_the_roofed_and_lets_them_recover() {
    let mut w = EventMockWorld { roofed: true, ..Default::default() };
    let mut camp = test_camp(1);
    ash_for(&mut w, &mut camp, 1..=400);
    assert_eq!(camp.colonists[0].ash_sickness, 0.0);
    camp.colonists[0].ash_sickness = 0.9;
    ash_for(&mut w, &mut camp, 401..=641);
    assert_eq!(camp.colonists[0].ash_sickness, 0.0);
    assert!(w.killed.is_empty());
}

#[test]
fn hazard_ash_stops_at_the_border() {
    for w in [EventMockWorld { far_off: true, ..Default::default() }, EventMockWorld { foreign_from_x: Some(0), ..Default::default() }] {
        let (mut w, mut camp) = (w, test_camp(1));
        ash_for(&mut w, &mut camp, 1..=50);
        assert_eq!(camp.colonists[0].ash_sickness, 0.0, "abroad or on a neighbour's land");
    }
}

#[test]
fn hazard_ash_downs_an_extreme_case_and_names_every_stage() {
    let mut camp = test_camp(1);
    let c = &mut camp.colonists[0];
    let mut last = c.capacities().consciousness;
    for (severity, word) in [(0.25, "mild"), (0.45, "moderate"), (0.65, "serious"), (0.85, "extreme")] {
        c.ash_sickness = severity;
        let now = c.capacities().consciousness;
        assert!(now < last, "{word}");
        last = now;
        assert!(ash_line(severity).unwrap().to_english().contains(word));
        assert!(crate::core::exposure::lines(c).iter().any(|l| l.to_english().contains(word)));
    }
    assert!(last < crate::core::body::DOWNED_BELOW);
    assert!(ash_line(0.1).is_none());
}

#[test]
fn hazard_ash_hangs_over_the_targets_land_only() {
    let mut camp = test_camp(1);
    camp.trade.events.ash.start(AT, 5_000);
    let mut other = test_camp(1);
    other.center = [160, 64, 0];
    let camps = [camp, other];
    let scope = EventScope::of(&camps, AT, |_| None);
    assert!(scope.sky_at([0, 64, 0]).unwrap().ash.is_some());
    assert!(scope.sky_at([160, 64, 0]).unwrap().ash.is_none());
    assert!(scope.sky_at([2_000, 64, 0]).is_none());
    assert!(EventScope::of(&camps, AT + 5_000, |_| None).sky_at([0, 64, 0]).unwrap().ash.is_none());
}

#[test]
fn hazard_ash_spares_the_animals_of_strangers() {
    use crate::core::permissions::Rank;
    let (mut camp, mut other) = (test_camp(1), test_camp(1));
    (camp.colony_id, camp.owner) = (1, 10);
    camp.permissions.players.extend([(11, Rank::Member), (12, Rank::Friend)]);
    camp.trade.events.ash.start(AT, 5_000);
    (other.colony_id, other.owner, other.center) = (2, 20, [160, 64, 0]);
    let scope = EventScope::of(&[camp, other], AT, |_| None);
    let (home, wilds, abroad) = ([0, 64, 0], [-100, 64, 0], [160, 64, 0]);
    for ours in [Owner::Colony(1), Owner::Player(10), Owner::Player(11)] {
        assert!(scope.ash_sickens(home, Some(ours)) && scope.ash_sickens(wilds, Some(ours)), "{ours:?}");
        assert!(!scope.ash_sickens(abroad, Some(ours)), "{ours:?} is out of the ash there");
    }
    for spared in [Some(Owner::Colony(2)), Some(Owner::Player(20)), Some(Owner::Player(12)), Some(Owner::Player(99)), None] {
        assert!([home, wilds, abroad].iter().all(|&p| !scope.ash_sickens(p, spared)), "{spared:?}");
    }
}

#[test]
fn hazard_ash_death_lifts_the_protection_first() {
    let mut w = EventMockWorld::default();
    let mut camp = test_camp(1);
    let id = camp.colonists[0].id;
    w.protect_from_death(id, true);
    camp.colonists[0].ash_sickness = 0.999;
    ash_for(&mut w, &mut camp, 1..=1);
    assert!(w.unprotected.contains(&id));
    assert_eq!(w.killed, [id]);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.died_ash").count(), 1);
}

#[test]
fn hazard_ash_does_not_touch_an_unloaded_colonist() {
    let mut w = EventMockWorld::default();
    let mut camp = test_camp(2);
    let gone = camp.colonists[1].id;
    camp.colonists[1].ash_sickness = 0.5;
    w.away.insert(gone);
    ash_for(&mut w, &mut camp, 1..=300);
    assert_eq!(w.killed, [camp.colonists[0].id]);
    assert_eq!(camp.colonists[1].ash_sickness, 0.5);
    w.away.clear();
    ash_for(&mut w, &mut camp, 301..=301);
    let back = camp.colonists[1].ash_sickness;
    assert!((0.5..0.51).contains(&back), "one pass, not all the time away: {back}");
}

#[test]
fn hazard_revived_colonist_is_free_of_what_the_weather_did() {
    let mut w = EventMockWorld::default();
    let mut camp = test_camp(2);
    let id = camp.colonists[0].id;
    camp.colonists[0].ash_sickness = 0.999;
    camp.colonists[0].exposure.hypo = 1.0;
    ash_for(&mut w, &mut camp, 1..=1);
    assert_eq!(w.killed, [id]);
    let corpse = camp.died(id, "generic_kill", [2, 64, 2], AT + 200).unwrap();
    camp.revive_corpse(corpse, 0xBEEF, AT + 400, &mut w).unwrap();
    let back = camp.colonists.iter().find(|c| c.id == id).unwrap();
    assert_eq!((back.ash_sickness, back.exposure.hypo), (0.0, 0.0));
    assert!(ash_line(back.ash_sickness).is_none());
    ash_for(&mut w, &mut camp, 3..=10);
    assert_eq!(w.killed, [id], "not killed again by the old sickness");
}

#[test]
fn hazard_ash_sickens_animals_alike_and_old_animals_load() {
    let mut severity = 0.0;
    for _ in 0..240 {
        severity = ash_fall::advance(severity, true, 200.0);
    }
    assert!(severity > 0.999, "{severity}");
    assert!((ash_fall::advance(1.0, false, 24_000.0) - 0.5).abs() < 1e-3);
    let old: AnimalData = serde_json::from_str(r#"{"food":0.5}"#).unwrap();
    assert_eq!(old.ash, 0.0);
    assert!(!serde_json::to_string(&old).unwrap().contains("ash"));
    let sick = AnimalData { ash: 0.5, ..old };
    assert_eq!(serde_json::from_str::<AnimalData>(&serde_json::to_string(&sick).unwrap()).unwrap(), sick);
}

#[test]
fn hazard_haze_dims_solar_panels_without_stopping_them() {
    let mut w = EventMockWorld::default();
    let mut camp = test_camp(2);
    camp.fire_event_by_id(&mut w, AT, "long_winter", None).unwrap();
    let mild = Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 2_000, dim: Dim::Overworld, y: 64, season_c: 0.0 };
    let sky = Sky::of(&camp, AT, Some(mild));
    assert!(sky.hazy() && !sky.eclipse);
    assert_eq!(sky.outdoor_c, Some(outdoor_c(&mild) - 7.0));
    assert_eq!(solar_light(true, false, Some(&sky)), (true, true));
    assert_eq!(solar_light(false, false, Some(&sky)), (false, true));
    assert_eq!(solar_light(true, false, None), (true, false));
    let clear = Sky::of(&test_camp(1), AT, None);
    assert_eq!(solar_light(true, false, Some(&clear)), (true, false));
    let dark = Sky { eclipse: true, light_offset: -15, ..Sky::default() };
    assert_eq!(solar_light(true, false, Some(&dark)), (false, false));
}

#[test]
fn hazard_lightning_never_strikes_by_a_foreign_claim() {
    let beside = storm(EventMockWorld { foreign_from_x: Some(20), ..Default::default() });
    assert!(!beside.is_empty());
    assert!(beside.iter().all(|[x, _]| *x < 12), "{beside:?}");
    let diagonal = storm(EventMockWorld { foreign_corner: Some([12, 12]), ..Default::default() });
    assert!(!diagonal.is_empty());
    assert!(diagonal.iter().all(|[x, z]| *x < 4 || *z < 4), "{diagonal:?}");
}

/// Where a whole lightning storm at 10, 10 strikes.
fn storm(mut w: EventMockWorld) -> Vec<[i32; 2]> {
    let mut camp = test_camp(2);
    (camp.colony_id, camp.owner) = (1, 10);
    camp.rt.rules.set("events_enabled", "false").unwrap();
    camp.fire_event_by_id(&mut w, AT, "lightning_storm", Some([10, 64, 10])).unwrap();
    for now in (AT..AT + 12_000).step_by(20) {
        camp.events_step(&mut w, now);
    }
    w.strikes
}

#[test]
fn hazard_lightning_drawn_away_by_a_rod_spares_neighbours_and_strangers() {
    let rod = |at: Pos| EventMockWorld { rod: Some(at), ..Default::default() };
    let own = storm(rod([90, 70, 0]));
    assert!(!own.is_empty() && own.iter().all(|s| *s == [90, 0]), "a rod nobody minds still draws it");
    assert!(storm(EventMockWorld { foreign_from_x: Some(80), ..rod([90, 70, 0]) }).is_empty(), "a rod on a neighbour's claim");
    assert!(storm(EventMockWorld { foreign_corner: Some([98, 8]), ..rod([90, 70, 0]) }).is_empty(), "a claim across the corner");
    assert!(!storm(EventMockWorld { foreign_corner: Some([99, 9]), ..rod([90, 70, 0]) }).is_empty());
    let beside = |owner| storm(EventMockWorld { owned: vec![(owner, [93, 70, 2])], ..rod([90, 70, 0]) });
    for stranger in [Owner::Player(99), Owner::Colony(2)] {
        assert!(beside(stranger).is_empty(), "{stranger:?}");
    }
    for ours in [Owner::Player(10), Owner::Colony(1)] {
        assert!(!beside(ours).is_empty(), "{ours:?}");
    }
}

#[test]
fn hazard_hums_have_tiers_reach_the_settlement_only_and_fade() {
    let tiers = [HumTier::Low, HumTier::Medium, HumTier::High];
    assert!(tiers.windows(2).all(|t| hum_mood(HumKind::Dread, t[1]) < hum_mood(HumKind::Dread, t[0]) && hum_mood(HumKind::Soothe, t[1]) > hum_mood(HumKind::Soothe, t[0])));
    let rolled: Vec<HumTier> = (0..100).map(HumTier::rolled).collect();
    assert!(tiers.iter().all(|t| rolled.contains(t)));

    let mut w = EventMockWorld::default();
    let mut camp = test_camp(2);
    camp.rt.rules.set("events_enabled", "false").unwrap();
    w.away.insert(camp.colonists[1].id);
    camp.start_hum(&w, HumKind::Dread, HumTier::Medium, AT, 1_000);
    assert_eq!(moods(&camp, "eerie_hum"), [-22], "the one who is away hears nothing");
    camp.events_step(&mut w, AT + 990);
    assert_eq!(moods(&camp, "eerie_hum"), [-22], "one thought, however often it is renewed");
    assert!(camp.colonists[0].thoughts.list.iter().filter(|t| t.key == "eerie_hum").all(|t| t.until <= AT + 1_000));
    camp.events_step(&mut w, AT + 1_000);
    assert!(camp.trade.events.hums.is_empty());

    for mut w in [EventMockWorld { far_off: true, ..Default::default() }, EventMockWorld { foreign_from_x: Some(0), ..Default::default() }] {
        let mut camp = test_camp(1);
        camp.fire_event_by_id(&mut w, AT, "calm_wind", None).unwrap();
        assert!(moods(&camp, "calm_wind").is_empty());
        assert_eq!(camp.trade.events.hums.len(), 1);
    }
}

#[test]
fn hazard_state_survives_a_save_and_old_saves_load() {
    let mut camp = test_camp(1);
    camp.trade.events.hums.push(Hum { kind: HumKind::Soothe, tier: HumTier::High, until: 9 });
    camp.trade.events.sleepers = 2;
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded, camp.trade.events);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.hums.is_empty() && old.sleepers == 0);
    let saved = serde_json::to_string(&old).unwrap();
    assert!(!saved.contains("hums") && !saved.contains("sleepers"));
}

#[test]
fn hazard_time_passes_in_a_night_slept_through() {
    let mut camp = test_camp(1);
    camp.trade.events.ash.start(AT, 40_000);
    camp.trade.events.hums.push(Hum { kind: HumKind::Dread, tier: HumTier::Low, until: AT + 300 });
    camp.skip_night(10_000, AT, 24_000);
    assert_eq!(camp.trade.events.ash.until, AT + 30_000);
    assert_eq!(camp.trade.events.hums[0].until, AT + 300, "never later, and not over at once");
    assert_eq!(camp.colonists[0].ash_sickness, 0.0);
}

// ---- HAZARDS2

fn relic(affliction: Affliction) -> (Camp, EventMockWorld, WarMachine) {
    for start in 0..64 {
        let mut camp = test_camp(3);
        camp.rt.rules.set("events_enabled", "false").unwrap();
        let mut w = EventMockWorld { live: true, ..Default::default() };
        camp.fire_event_by_id(&mut w, AT + start, "war_machine", None).unwrap();
        let machine = camp.trade.events.war_machine.as_mut().unwrap();
        if machine.affliction == affliction {
            machine.landed = AT;
            let machine = machine.clone();
            return (camp, w, machine);
        }
    }
    panic!("no {affliction:?} relic in 64 tries");
}

#[test]
fn hazard_relics_have_their_own_hull_and_name() {
    for (affliction, hull, name) in [(Affliction::Dread, Hull::Spire, "Crashed Dread Spire"), (Affliction::Wither, Hull::Hulk, "Crashed Blight Hulk")] {
        let (camp, w, machine) = relic(affliction);
        assert_eq!(machine.hull, hull);
        assert_eq!(camp.trade.events.markers.iter().find(|m| m.id == war_machine::MARKER_ID).unwrap().label_fallback, name);
        let size = hull.size();
        for (i, (o, id)) in hull.parts().iter().enumerate() {
            assert!((0..3).all(|k| (0..size[k]).contains(&o[k])), "{o:?}");
            assert_eq!(w.blocks[&machine.part_pos(i)], *id);
            assert!(!id.contains("copper") || id.contains("waxed"), "{id} would weather");
        }
        let cells: std::collections::BTreeSet<Pos> = hull.parts().iter().map(|p| p.0).collect();
        assert_eq!(cells.len(), hull.parts().len());
    }
}

#[test]
fn hazard_dread_spire_drones_louder_every_half_day() {
    let (mut camp, mut w, _) = relic(Affliction::Dread);
    for (tier, mood) in war_machine::DREAD_MOODS.into_iter().enumerate() {
        camp.events_step(&mut w, AT + 60 + tier as u64 * TIER_TICKS);
        assert_eq!(moods(&camp, "war_machine_dread"), [mood; 3]);
    }
    camp.events_step(&mut w, AT + 60 + 20 * TIER_TICKS);
    assert_eq!(moods(&camp, "war_machine_dread"), [*war_machine::DREAD_MOODS.last().unwrap(); 3]);
    let louder = camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.dread_spire_louder").count();
    assert_eq!(louder, war_machine::DREAD_MOODS.len() - 1);
}

#[test]
fn hazard_dread_spire_leaves_people_on_foreign_land_alone() {
    let (mut camp, mut w, _) = relic(Affliction::Dread);
    w.foreign_from_x = Some(0);
    camp.events_step(&mut w, AT + 60);
    assert!(moods(&camp, "war_machine_dread").is_empty());
}

#[test]
fn hazard_blight_ring_widens_over_two_days() {
    let (mut camp, mut w, machine) = relic(Affliction::Wither);
    assert_eq!(machine.blight_radius(AT), war_machine::BLIGHT_START);
    assert_eq!(machine.blight_radius(AT + war_machine::BLIGHT_TICKS), war_machine::AURA_RADIUS);
    let c = machine.centre();
    let (near, far) = ([c[0] - 10, c[1], c[2]], [c[0] - 60, c[1], c[2]]);
    for p in [near, far] {
        w.blocks.insert(p, "minecraft:poppy".into());
    }
    for i in 0..60 {
        camp.events_step(&mut w, AT + 60 + i * 20);
    }
    assert_eq!(w.blocks[&near], "minecraft:air");
    assert_eq!(w.blocks[&far], "minecraft:poppy", "out of the ring so far");
    for i in 0..300 {
        camp.events_step(&mut w, AT + war_machine::BLIGHT_TICKS + i * 20);
    }
    assert_eq!(w.blocks[&far], "minecraft:air");
}

#[test]
fn hazard_relic_wakes_for_a_player_close_by() {
    let (mut camp, mut w, machine) = relic(Affliction::Dread);
    let [x, y, z] = machine.centre();
    w.players = vec![[x, y + 40, z], [x, y - 30, z], [x + 7, y, z]];
    w.watched = true;
    camp.events_step(&mut w, AT + 60);
    assert_eq!(camp.trade.events.war_machine.as_ref().unwrap().phase, Phase::Dormant, "nobody overhead or far below wakes it");
    w.players.push([x + 3, y + 3, z]);
    camp.events_step(&mut w, AT + 80);
    let woken = camp.trade.events.war_machine.as_ref().unwrap();
    assert_eq!((woken.phase, woken.intact.len()), (Phase::Awake, woken.hull.parts().len()), "nothing was damaged");
    assert_eq!(w.spawned_mobs.len(), war_machine::GUARDS as usize);
    camp.events_step(&mut w, AT + 400);
    assert_eq!(w.spawned_mobs.len(), war_machine::GUARDS as usize, "once");
    assert!(WAKE_RANGE < 10.0);
}

#[test]
fn hazard_relic_ends_with_its_core() {
    for affliction in [Affliction::Dread, Affliction::Wither] {
        let (mut camp, mut w, machine) = relic(affliction);
        for i in 1..machine.hull.parts().len() - 1 {
            w.blocks.insert(machine.part_pos(i), "minecraft:air".into());
        }
        camp.events_step(&mut w, AT + 60);
        assert!(camp.trade.events.war_machine.is_some(), "the core still beats");
        w.blocks.insert(machine.centre(), "minecraft:air".into());
        camp.events_step(&mut w, AT + 80);
        assert!(camp.trade.events.war_machine.is_none());
        assert!(camp.trade.events.markers.iter().all(|m| m.id != war_machine::MARKER_ID));
        assert!((0..machine.hull.parts().len()).all(|i| w.blocks[&machine.part_pos(i)] == "minecraft:air"), "the hull falls apart");
        let dropped: Vec<&str> = w.spawned_items.iter().filter_map(|i| i.2.as_deref()).collect();
        assert!(dropped.contains(&"foundry_settlements:plasteel"));
        assert!(war_machine::ADVANCED_PARTS.iter().any(|p| dropped.contains(p)));
        camp.colonists.iter_mut().for_each(|c| c.thoughts.list.clear());
        camp.events_step(&mut w, AT + 100);
        assert!(moods(&camp, "war_machine_dread").is_empty(), "the drone is over");
    }
}

#[test]
fn hazard_relic_from_an_old_save_starts_its_clock_now() {
    let mut camp = test_camp(1);
    camp.rt.rules.set("events_enabled", "false").unwrap();
    let old: WarMachine = serde_json::from_str(r#"{"at":[20,64,0],"phase":"dormant","intact":[0,1,2,3,4,5,6,7]}"#).unwrap();
    let mut w = EventMockWorld { live: true, ..Default::default() };
    for (i, (_, id)) in old.hull.parts().iter().enumerate() {
        w.blocks.insert(old.part_pos(i), (*id).to_owned());
    }
    camp.trade.events.war_machine = Some(old);
    camp.events_step(&mut w, 50 * DAY);
    let kept = camp.trade.events.war_machine.clone().unwrap();
    assert_eq!((kept.landed, kept.tier, kept.phase, kept.intact.len()), (50 * DAY, 0, Phase::Dormant, 8));
    let loaded: WarMachine = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    assert_eq!(loaded, kept);
}

// ---- HAZARDS3

const CELL: [i32; 2] = [40, -7];

/// A player `off` blocks from the first site of [`CELL`].
fn explorer(off: i32) -> (u128, Pos) {
    let [x, z] = ruin_vaults::site(0, CELL, 0);
    (77, [x + off, 64, z])
}

fn vaulted() -> (Vaults, EventMockWorld) {
    let mut w = EventMockWorld { live: true, ..Default::default() };
    let mut vaults = Vaults::default();
    let pass = vaults.step(&mut [], &mut w, &[explorer(60)], true);
    assert!(pass.changed && pass.notes.is_empty());
    assert_eq!(vaults.built.len(), 1);
    (vaults, w)
}

fn keys(pass: &ruin_vaults::Pass) -> Vec<&str> {
    pass.notes.iter().map(|(_, l)| l.key.rsplit('.').next().unwrap()).collect()
}

#[test]
fn hazard_vault_is_buried_whole_with_loot_and_sleepers() {
    let (vaults, w) = vaulted();
    let vault = &vaults.built[0];
    assert_eq!(vault.cell, CELL);
    assert_eq!(vault.at[1] + ruin_vaults::SIZE[1] - 1, 63 - ruin_vaults::COVER, "covered by the ground");
    for (p, id) in ruin_vaults::shell(vault.at) {
        assert_eq!(w.blocks[&p], id);
    }
    assert!((2..=4).contains(&vault.caskets.len()));
    assert!(vault.caskets.iter().all(|p| w.blocks[p] == ruin_vaults::CASKET));
    assert!(vault.crates.is_empty());
    assert_eq!(w.crates.len(), 2);
    assert!(w.crates.iter().all(|(_, table)| table == ruin_vaults::LOOT_TABLE));
    assert!(w.blocks.iter().any(|(p, id)| p[1] >= 64 && id == "minecraft:mossy_stone_bricks"), "ruins show above it");
    assert!(vaults.casket_line(vault.caskets[0]).is_some() && vaults.casket_line([0; 3]).is_none());
}

#[test]
fn hazard_vaults_give_every_part_of_the_world_its_own() {
    let mut sites = std::collections::BTreeSet::new();
    for x in -20..20 {
        for z in -20..20 {
            for n in 0..12 {
                let [sx, sz] = ruin_vaults::site(7, [x, z], n);
                assert_eq!([sx.div_euclid(ruin_vaults::CELL), sz.div_euclid(ruin_vaults::CELL)], [x, z]);
            }
            sites.insert(ruin_vaults::site(7, [x, z], 0));
        }
    }
    assert_eq!(sites.len(), 1_600);
    assert_ne!(ruin_vaults::site(7, CELL, 0), ruin_vaults::site(8, CELL, 0), "another world, another place");
}

#[test]
fn hazard_vault_waits_for_ground_and_keeps_out_of_sight_and_off_claims() {
    let step = |w: &mut EventMockWorld, who: (u128, Pos), bury: bool| {
        let mut vaults = Vaults::default();
        vaults.step(&mut [], w, &[who], bury);
        (vaults.built.len(), vaults.barren.len())
    };
    let mut away = EventMockWorld { ground_away: true, ..Default::default() };
    assert_eq!(step(&mut away, explorer(60), true), (0, 0), "unloaded ground is looked at again");
    assert_eq!(step(&mut EventMockWorld::default(), explorer(5), true), (0, 0), "not before the player's eyes");
    assert_eq!(step(&mut EventMockWorld::default(), explorer(200), true), (0, 0), "too far off");
    assert_eq!(step(&mut EventMockWorld::default(), explorer(60), false), (0, 0), "turned off by rule");
    let [x, _] = ruin_vaults::site(0, CELL, 0);
    let mut claimed = EventMockWorld { foreign_from_x: Some(x + ruin_vaults::CLAIM_MARGIN - 16 - 24), ..Default::default() };
    assert_eq!(step(&mut claimed, explorer(60), true), (0, 1));
    assert!(claimed.set_blocks.is_empty(), "nothing is dug by a claim");
    let mut lake = EventMockWorld::default();
    for sx in x - 40..x + 40 {
        for sz in explorer(0).1[2] - 40..explorer(0).1[2] + 40 {
            lake.water.insert([sx, 64, sz]);
        }
    }
    assert_eq!(step(&mut lake, explorer(60), true), (0, 1));
}

#[test]
fn hazard_vault_is_buried_among_ore_deposits_but_not_in_somebody_s_wall() {
    let below = vaulted().0.built[0].at;
    for (id, built) in [("foundry_settlements:compacted_steel", 1), ("foundry_settlements:deepslate_silver_ore", 1), ("minecraft:iron_ore", 1), ("minecraft:bricks", 0)] {
        let mut w = EventMockWorld { live: true, ..Default::default() };
        for x in -40..40 {
            for z in -40..40 {
                w.blocks.insert([below[0] + x, below[1] + 1, below[2] + z], id.into());
            }
        }
        let mut vaults = Vaults::default();
        vaults.step(&mut [], &mut w, &[explorer(60)], true);
        assert_eq!((vaults.built.len(), vaults.barren.len()), (built, 1 - built), "{id}");
    }
}

#[test]
fn hazard_vault_is_found_from_any_height() {
    let at = |y: i32| {
        let mut who = explorer(60);
        who.1[1] = y;
        who
    };
    for y in [310, 180, -50] {
        let mut w = EventMockWorld { live: true, ..Default::default() };
        let mut vaults = Vaults::default();
        vaults.step(&mut [], &mut w, &[at(y)], true);
        assert_eq!((vaults.built.len(), vaults.barren.len()), (1, 0), "from height {y}");
        assert_eq!(vaults.built[0], vaulted().0.built[0], "the same vault whoever comes");
        assert!(w.blocks.iter().any(|(p, id)| p[1] == 64 && id == "minecraft:mossy_stone_bricks"));
    }
}

#[test]
fn hazard_vault_square_is_never_given_up_unseen() {
    let [x, _] = ruin_vaults::site(0, CELL, 0);
    let half = EventMockWorld { unloaded_from_x: Some(x + 2), ..Default::default() };
    for mut w in [EventMockWorld { ground_away: true, ..Default::default() }, half, EventMockWorld { void: true, ..Default::default() }] {
        let mut vaults = Vaults::default();
        assert!(!vaults.step(&mut [], &mut w, &[explorer(60)], true).changed);
        assert!(vaults.is_empty() && w.set_blocks.is_empty());
    }
}

#[test]
fn hazard_vault_is_dug_once() {
    let (mut vaults, mut w) = vaulted();
    let before = w.blocks.clone();
    for _ in 0..5 {
        assert!(!vaults.step(&mut [], &mut w, &[explorer(60)], true).changed);
    }
    assert_eq!((vaults.built.len(), w.blocks == before), (1, true));
}

#[test]
fn hazard_vault_gives_each_player_one_bad_feeling() {
    let (mut vaults, mut w) = vaulted();
    let mut other = explorer(3);
    other.0 = 78;
    let mut deep = explorer(3);
    deep.1[1] = 10;
    assert!(keys(&vaults.step(&mut [], &mut w, &[explorer(40)], true)).is_empty(), "too far to feel it");
    assert!(keys(&vaults.step(&mut [], &mut w, &[deep], true)).is_empty(), "far below it");
    assert_eq!(keys(&vaults.step(&mut [], &mut w, &[explorer(10)], true)), ["ruin_vault_near"]);
    let pass = vaults.step(&mut [], &mut w, &[explorer(10), other], true);
    assert_eq!(pass.notes.iter().map(|n| n.0).collect::<Vec<_>>(), [78]);
    assert!(w.spawned_mobs.is_empty() && !vaults.built[0].opened);
}

#[test]
fn hazard_vault_guards_wake_once_when_its_wall_breaks() {
    let (mut vaults, mut w) = vaulted();
    vaults.step(&mut [], &mut w, &[explorer(4)], true);
    let (wall, _) = ruin_vaults::shell(vaults.built[0].at).next().unwrap();
    w.blocks.insert(wall, "minecraft:air".into());
    let pass = vaults.step(&mut [], &mut w, &[explorer(4)], true);
    assert!(pass.changed && vaults.built[0].opened);
    assert_eq!(keys(&pass), ["ruin_vault_opened"]);
    vaults.step(&mut [], &mut w, &[explorer(4)], true);
    let woken: Vec<(&str, u32)> = w.spawned_mobs.iter().map(|m| (m.0.as_str(), m.2)).collect();
    assert_eq!(woken, ruin_vaults::GUARDS.map(|g| (g.0, g.1)));
    assert!(w.spawned_mobs.iter().all(|m| m.3 == MobDisposition::Hostile));
}

/// A vault whose one casket gives `key`, broken open by its explorer.
fn woken(key: &str, camps: &mut Vec<Camp>) -> EventMockWorld {
    let (mut vaults, mut w) = vaulted();
    let vault = &mut vaults.built[0];
    vault.opened = true;
    vault.warned.push(77);
    // The roll hangs on the place, so the casket is set where the wanted sleeper lies.
    let from = vault.at;
    let spot = (0..49)
        .map(|n| [from[0] + n % 7 + 1, from[1] + 1, from[2] + n / 7 + 1])
        .find(|&p| {
            let mut one = Vaults { built: vec![Vault { caskets: vec![p], ..vault.clone() }], barren: Vec::new() };
            keys(&one.step(&mut camps.clone(), &mut EventMockWorld { live: true, ..Default::default() }, &[explorer(4)], false)) == [key]
        })
        .unwrap();
    vault.caskets = vec![spot];
    let lid = [spot[0], spot[1] + 1, spot[2]];
    w.blocks.insert(spot, "minecraft:air".into());
    w.blocks.insert(lid, ruin_vaults::CASKET_LID.into());
    let pass = vaults.step(camps, &mut w, &[explorer(4)], false);
    assert_eq!((keys(&pass), pass.changed), (vec![key], true));
    assert_eq!(w.blocks[&lid], "minecraft:air", "its lid goes");
    assert!(vaults.built[0].caskets.is_empty());
    assert!(vaults.step(camps, &mut w, &[explorer(4)], false).notes.is_empty(), "a sleeper wakes once");
    w
}

#[test]
fn hazard_casket_sleepers_are_friends_strangers_and_foes() {
    let rolled: Vec<Sleeper> = (0..2_000).map(Sleeper::rolled).collect();
    let share = |who| rolled.iter().filter(|&&r| r == who).count();
    assert!((700..=900).contains(&share(Sleeper::Friendly)), "{}", share(Sleeper::Friendly));
    assert!((400..=600).contains(&share(Sleeper::Neutral)), "{}", share(Sleeper::Neutral));
    assert!((600..=800).contains(&share(Sleeper::Hostile)), "{}", share(Sleeper::Hostile));
}

#[test]
fn hazard_hostile_sleeper_attacks_and_others_leave_a_gift() {
    let w = woken("casket_hostile", &mut Vec::new());
    assert_eq!(w.spawned_mobs[0].0, ruin_vaults::HOSTILE_SLEEPER);
    assert!(w.spawned_items.is_empty());
    let w = woken("casket_neutral", &mut Vec::new());
    assert!(w.spawned_mobs.is_empty());
    assert_eq!(w.spawned_items[0].2.as_deref(), Some(ruin_vaults::GIFT));
}

#[test]
fn hazard_friendly_sleeper_heads_for_the_openers_settlement_only() {
    let mut mine = test_camp(1);
    mine.owner = 77;
    let mut camps = vec![test_camp(1), mine];
    let w = woken("casket_friendly", &mut camps);
    assert_eq!([camps[0].trade.events.sleepers, camps[1].trade.events.sleepers], [0, 1]);
    assert!(w.spawned_mobs.is_empty() && w.spawned_items.is_empty());
}

#[test]
fn hazard_freed_friend_walks_to_the_openers_settlement() {
    let mut camp = test_camp(1);
    camp.rt.rules.set("events_enabled", "false").unwrap();
    camp.hall = Some([0, 64, 0]);
    camp.trade.events.sleepers = 1;
    let mut w = EventMockWorld::default();
    camp.events_step(&mut w, AT);
    assert_eq!(camp.trade.events.sleepers, 0);
    assert!(matches!(camp.trade.guests[..], [ref g] if matches!(g.role, Role::Wanderer { .. })));
    camp.events_step(&mut w, AT + 20);
    assert_eq!(camp.trade.guests.len(), 1, "comes once");
}

#[test]
fn hazard_vaults_are_saved_and_old_worlds_load() {
    let (mut vaults, _) = vaulted();
    vaults.built[0].warned.push(u128::MAX);
    vaults.barren.push([1, -2]);
    let file = WorldFile { vaults: vaults.clone(), ..WorldFile::default() };
    let back: WorldFile = serde_json::from_str(&file.encode()).unwrap();
    assert_eq!(back.vaults, vaults);
    let old: WorldFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(old.vaults.is_empty() && !old.encode().contains("vaults"));
}

#[test]
fn hazard_vault_loot_names_real_items_with_the_rare_ones_rare() {
    let table: serde_json::Value = serde_json::from_str(include_str!("../../../data/foundry_settlements/loot_table/chests/ruin_vault.json")).unwrap();
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    let mut names = Vec::new();
    for entry in table["pools"].as_array().unwrap().iter().flat_map(|p| p["entries"].as_array().unwrap()) {
        let Some(name) = entry["name"].as_str() else { continue };
        let short = name.strip_prefix("foundry_settlements:").unwrap();
        assert!(en[format!("item.foundry_settlements.{short}")].is_string(), "{name}");
        names.push(short);
    }
    for want in ["plasteel", "advanced_medicine", "bionic_arm", "relic_arm"] {
        assert!(names.contains(&want), "{want}");
    }
    let rare = table["pools"][1]["entries"].as_array().unwrap();
    let weight = |pick: &dyn Fn(&str) -> bool| rare.iter().filter(|e| pick(e["name"].as_str().unwrap_or("empty"))).map(|e| e["weight"].as_u64().unwrap()).sum::<u64>();
    assert!(weight(&|n| n.contains("relic")) * 10 < weight(&|_| true));
}
