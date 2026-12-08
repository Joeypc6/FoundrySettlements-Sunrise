//! FACTIONS-EVO 5.4: per-region expansion epochs, spacing, determinism and resettlement.

use crate::core::claims::{self, Claim};
use crate::core::diplomacy::{Precept, Roster, Row};
use crate::core::evolution::DAY;
use crate::core::expansion::{self, EDGE_MARGIN, EpochContext, MAX_EPOCHS_PER_TICK, MIN_CLAIM_BUFFER_CHUNKS, MIN_SITE_SPACING, MIN_SPAWN_DISTANCE};
use crate::core::factions::{FactionKind, Status};
use crate::core::permissions::Permissions;
use crate::core::rules::Rules;
use crate::core::sites::{self, REGION_BLOCKS, REGION_CHUNKS, RegionState, Site, SiteKey, SiteState};
use crate::core::world_file;

fn claim_at(center: [i32; 3], radius: i32) -> Claim {
    Claim { owner: 1, perms: Permissions::default(), name: "Home".into(), hall: Some(center), center, radius, farming: 0, ores: 0, fully_abandoned: false }
}

fn dist_sq(a: [i32; 2], b: [i32; 2]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[1]) - i64::from(b[1]);
    dx * dx + dz * dz
}

fn ctx<'a>(seed: u64, region: [i32; 2], now: u64, evo: f64, rules: &'a Rules, roster: Option<&'a Roster>, claims: &'a [Claim], world_spawn: [i32; 2]) -> EpochContext<'a> {
    EpochContext { seed, region, now, evo, rules, roster, claims, world_spawn }
}

#[test]
fn founding_keeps_spacing() {
    let seed = 42_001u64;
    let mut rules = Rules::default();
    rules.faction_expansion_percent = 100;
    let spawn = [1024, 1024];
    let claims = vec![claim_at([600, 64, 600], 4)];
    let mut r0 = RegionState::new();
    let mut r1 = RegionState::new();
    let now = 20 * 10 * DAY;
    expansion::run_epochs(&mut r0, &ctx(seed, [0, 0], now, 0.3, &rules, None, &claims, spawn));
    expansion::run_epochs(&mut r1, &ctx(seed, [1, 0], now, 0.3, &rules, None, &claims, spawn));
    assert!(!r0.sites.is_empty());
    assert!(!r1.sites.is_empty());
    let min_space_sq = i64::from(MIN_SITE_SPACING) * i64::from(MIN_SITE_SPACING);
    let min_spawn_sq = i64::from(MIN_SPAWN_DISTANCE) * i64::from(MIN_SPAWN_DISTANCE);
    let seeds_0 = sites::candidates_in_chunk_box(seed as i64, [-REGION_CHUNKS, -REGION_CHUNKS], [2 * REGION_CHUNKS - 1, 2 * REGION_CHUNKS - 1]);
    let seed_pos_0: Vec<[i32; 2]> = seeds_0
        .iter()
        .filter_map(|k| match *k {
            SiteKey::Seed { cx, cz, .. } => Some(sites::centre([cx, cz])),
            SiteKey::Founded { .. } => None,
        })
        .collect();
    for (i, s) in r0.sites.iter().enumerate() {
        assert!(s.pos[0] >= EDGE_MARGIN && s.pos[0] <= REGION_BLOCKS - EDGE_MARGIN);
        assert!(s.pos[1] >= EDGE_MARGIN && s.pos[1] <= REGION_BLOCKS - EDGE_MARGIN);
        assert!(dist_sq(s.pos, spawn) >= min_spawn_sq);
        for &p in &seed_pos_0 {
            assert!(dist_sq(s.pos, p) >= min_space_sq);
        }
        for other in &r0.sites[i + 1..] {
            assert!(dist_sq(s.pos, other.pos) >= min_space_sq);
        }
        for other in &r1.sites {
            assert!(dist_sq(s.pos, other.pos) >= min_space_sq);
        }
        let sc = [s.pos[0].div_euclid(16), s.pos[1].div_euclid(16)];
        let hc = claims::chunk(claims[0].heart());
        let reach = claims[0].radius + MIN_CLAIM_BUFFER_CHUNKS;
        assert!((sc[0] - hc[0]).abs() >= reach || (sc[1] - hc[1]).abs() >= reach);
    }
    assert!(!expansion::spot_valid([199, 1000], [0, 0], &[], &[], &[], [0, 0]));
    assert!(!expansion::spot_valid([200, 200], [0, 0], &[], &[], &[], [200, 200]));
    assert!(!expansion::spot_valid([600 + 11 * 16, 600], [0, 0], &[], &[], &claims, [0, 0]));
    assert!(expansion::spot_valid([600 + 12 * 16, 600], [0, 0], &[], &[], &claims, [0, 0]));
}

#[test]
fn epochs_deterministic() {
    let seed = 888_999u64;
    let rules = Rules::default();
    let roster = Roster::new(seed);
    let now = 30 * 10 * DAY;
    let mut a = RegionState::new();
    let mut b = RegionState::new();
    let mut other_seed = RegionState::new();
    expansion::run_epochs(&mut a, &ctx(seed, [2, -3], now, 0.25, &rules, Some(&roster), &[], [0, 0]));
    expansion::run_epochs(&mut b, &ctx(seed, [2, -3], now, 0.25, &rules, Some(&roster), &[], [0, 0]));
    expansion::run_epochs(&mut other_seed, &ctx(seed + 1, [2, -3], now, 0.25, &rules, Some(&roster), &[], [0, 0]));
    assert_eq!(a, b);
    assert!(!a.sites.is_empty());
    assert_ne!(a.sites, other_seed.sites);
    let mut off = Rules::default();
    off.faction_expansion_days = 0;
    let mut disabled = RegionState::new();
    assert_eq!(expansion::run_epochs(&mut disabled, &ctx(seed, [2, -3], now, 0.25, &off, Some(&roster), &[], [0, 0])), 0);
    assert!(disabled.sites.is_empty());
}

#[test]
fn founding_independent_of_load_and_visit_order() {
    let seed = 77_123u64;
    let rules = Rules::default();
    let roster = Roster::new(seed);
    let now = 25 * 10 * DAY;
    let mut solo = RegionState::new();
    expansion::run_epochs(&mut solo, &ctx(seed, [0, 0], now, 0.4, &rules, Some(&roster), &[], [0, 0]));
    let mut neighbours_first = [(); 9].map(|()| RegionState::new());
    let order = [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1], [0, 0]];
    for (i, &r) in order.iter().enumerate() {
        expansion::run_epochs(&mut neighbours_first[i], &ctx(seed, r, now, 0.4, &rules, Some(&roster), &[], [0, 0]));
    }
    assert_eq!(solo, neighbours_first[8]);
    let mut with_probes = RegionState::new();
    let candidates = sites::region_candidates(seed as i64, [0, 0]);
    with_probes.empty_cells.push(candidates[0]);
    if let SiteKey::Seed { set, cx, cz } = candidates[1] {
        with_probes.sites.push(Site::new_seed(seed, set, cx, cz, "foundry_settlements:shire_colony", 70));
    }
    expansion::run_epochs(&mut with_probes, &ctx(seed, [0, 0], now, 0.4, &rules, Some(&roster), &[], [0, 0]));
    let founded_solo: Vec<&Site> = solo.sites.iter().filter(|s| matches!(s.key, SiteKey::Founded { .. })).collect();
    let founded_probed: Vec<&Site> = with_probes.sites.iter().filter(|s| matches!(s.key, SiteKey::Founded { .. })).collect();
    assert_eq!(founded_solo, founded_probed);
}

#[test]
fn catch_up_is_36_epochs_a_tick_and_skips_none() {
    let seed = 555_123u64;
    let rules = Rules::default();
    let roster = Roster::new(seed);
    let total_epochs = 100u64;
    let epoch_ticks = (rules.faction_expansion_days as u64) * DAY;
    let final_now = total_epochs * epoch_ticks;
    let mut batched = RegionState::new();
    let mut runs = Vec::new();
    loop {
        let n = expansion::run_epochs(&mut batched, &ctx(seed, [3, 4], final_now, 0.2, &rules, Some(&roster), &[], [0, 0]));
        if n == 0 {
            break;
        }
        runs.push(n);
    }
    assert_eq!(runs, vec![MAX_EPOCHS_PER_TICK, MAX_EPOCHS_PER_TICK, 28]);
    assert_eq!(batched.expanded_to, total_epochs);
    let mut stepped = RegionState::new();
    for e in 1..=total_epochs {
        let ran = expansion::run_epochs(&mut stepped, &ctx(seed, [3, 4], e * epoch_ticks, 0.2, &rules, Some(&roster), &[], [0, 0]));
        assert_eq!(ran, 1);
    }
    assert_eq!(batched, stepped);
}

#[test]
fn clock_never_goes_back() {
    let (mut clock, mut seen) = (0u64, None);
    world_file::advance_clock(&mut clock, &mut seen, 1000, 5);
    world_file::advance_clock(&mut clock, &mut seen, 1100, 5);
    assert_eq!(clock, 500);
    world_file::advance_clock(&mut clock, &mut seen, 200, 5);
    assert_eq!(clock, 500);
    let mut site = Site::new_seed(11, 0, 1, 1, "foundry_settlements:medieval_oak_colony", 100);
    sites::advance(&mut site, 20 * DAY, 0.5);
    let snap = site.clone();
    sites::advance(&mut site, 5 * DAY, 0.0);
    assert_eq!(site, snap);
    let rules = Rules::default();
    let mut region = RegionState::new();
    expansion::run_epochs(&mut region, &ctx(11, [0, 0], 50 * DAY, 0.2, &rules, None, &[], [0, 0]));
    let expanded = region.expanded_to;
    assert_eq!(expanded, 5);
    assert_eq!(expansion::run_epochs(&mut region, &ctx(11, [0, 0], 10 * DAY, 0.2, &rules, None, &[], [0, 0])), 0);
    assert_eq!(region.expanded_to, expanded);
}

#[test]
fn ruined_site_resettles_after_resettle_days_with_same_or_enemy() {
    let seed = 90_001u64;
    let mut rules = Rules::default();
    rules.faction_expansion_percent = 0;
    let mut region = RegionState::new();
    for i in 0..40i32 {
        let mut s = Site::new_seed(seed, 0, i, 0, "foundry_settlements:medieval_oak_colony", 100);
        s.faction = FactionKind::CivilSettlement.slot();
        s.ruin(0);
        region.sites.push(s);
    }
    expansion::run_epochs(&mut region, &ctx(seed, [0, 0], 10 * DAY, 0.2, &rules, None, &[], [0, 0]));
    assert!(region.sites.iter().all(|s| s.state == SiteState::Ruined), "too early to resettle at 10 days");
    expansion::run_epochs(&mut region, &ctx(seed, [0, 0], 20 * DAY, 0.2, &rules, None, &[], [0, 0]));
    let resettled: Vec<&Site> = region.sites.iter().filter(|s| s.state == SiteState::Planned).collect();
    assert!(!resettled.is_empty());
    assert!(resettled.len() < region.sites.len());
    let mut saw_same = false;
    let mut saw_enemy = false;
    for s in resettled {
        assert_eq!(s.ruined_at, None);
        assert_eq!(s.last_tick, 20 * DAY);
        let expected_pop = 0.25 * sites::capacity(s.is_colony(), s.tier);
        assert!((s.population - expected_pop).abs() < 1e-5);
        if s.faction == FactionKind::CivilSettlement.slot() {
            saw_same = true;
        } else {
            let kind = FactionKind::from_id(s.faction).unwrap();
            assert_eq!(crate::core::diplomacy::relation(seed, FactionKind::CivilSettlement, kind), Status::Hostile);
            saw_enemy = true;
        }
    }
    assert!(saw_same && saw_enemy);
}

#[test]
fn industrious_faction_grows_and_expands_faster() {
    let seed = 31_415u64;
    let make_roster = |belief: Precept| Roster {
        seed,
        rows: FactionKind::ALL
            .into_iter()
            .map(|k| Row { id: k.slot(), name: k.names()[0].into(), leader: "Leader".into(), generation: 0, beliefs: vec![belief] })
            .collect(),
    };
    let plain = make_roster(Precept::Mercantile);
    let industrious = make_roster(Precept::Industrious);
    let mut s_plain = Site::new_seed(seed, 0, 2, 2, "foundry_settlements:medieval_oak_colony", 100);
    let mut s_ind = s_plain.clone();
    sites::advance_with_roster(&mut s_plain, 20 * DAY, 0.2, &plain);
    sites::advance_with_roster(&mut s_ind, 20 * DAY, 0.2, &industrious);
    assert!(s_ind.population > s_plain.population);
    let rules = Rules::default();
    let count = |roster: &Roster| -> usize {
        (0..40i32)
            .map(|rx| {
                let mut r = RegionState::new();
                expansion::run_epochs(&mut r, &ctx(seed, [rx, 0], 10 * DAY, 0.0, &rules, Some(roster), &[], [0, 0]));
                r.sites.len()
            })
            .sum()
    };
    assert!(count(&industrious) > count(&plain));
}

#[test]
fn no_world_cap_on_founded_sites() {
    let seed = 2026u64;
    let rules = Rules::default();
    let now = 5 * 10 * DAY;
    let mut regions_with_founded = 0usize;
    for i in 0..1000i32 {
        let mut r = RegionState::new();
        expansion::run_epochs(&mut r, &ctx(seed, [i, 0], now, 0.1, &rules, None, &[], [0, 0]));
        if !r.sites.is_empty() {
            regions_with_founded += 1;
        }
    }
    // With 6 seed sets (including V6 settlement), more of each region is within MIN_SITE_SPACING.
    assert!(regions_with_founded > 750, "expected founding across regions without cap, got {regions_with_founded}");
}
