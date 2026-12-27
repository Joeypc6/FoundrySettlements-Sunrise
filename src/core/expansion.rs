//! FACTIONS-EVO 5.4: per-region 10-day expansion and resettlement epochs.

use super::claims::{self, Claim};
use super::diplomacy::{self, Roster};
use super::evolution::DAY;
use super::factions::{FactionKind, Status};
use super::fishing::mix;
use super::rules::Rules;
use super::sites::{self, REGION_BLOCKS, REGION_CHUNKS, RegionState, Site, SiteKey, SiteState};

pub const MAX_EPOCHS_PER_TICK: usize = 36;
pub const EDGE_MARGIN: i32 = 200;
pub const MIN_SITE_SPACING: i32 = 400;
pub const MIN_CLAIM_BUFFER_CHUNKS: i32 = 8;
pub const MIN_SPAWN_DISTANCE: i32 = 256;
pub const FOUND_TRIES: u32 = 8;
pub const RESETTLE_PERCENT: u64 = 25;

pub struct EpochContext<'a> {
    pub seed: u64,
    pub region: [i32; 2],
    pub now: u64,
    pub evo: f64,
    pub rules: &'a Rules,
    pub roster: Option<&'a Roster>,
    pub claims: &'a [Claim],
    pub world_spawn: [i32; 2],
}

fn dist_sq(a: [i32; 2], b: [i32; 2]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[1]) - i64::from(b[1]);
    dx * dx + dz * dz
}

fn epoch_roll(seed: u64, region: [i32; 2], epoch: u64, faction: u8, salt: u64) -> u64 {
    let h = mix(mix(mix(mix(seed ^ (region[0] as u64)) ^ (region[1] as u64)) ^ epoch) ^ u64::from(faction));
    mix(h ^ salt)
}

fn key_hash(key: SiteKey) -> u64 {
    match key {
        SiteKey::Seed { set, cx, cz } => mix(mix(u64::from(set) ^ (cx as u64)) ^ (cz as u64)),
        SiteKey::Founded { epoch, n } => mix((u64::from(epoch) << 8) ^ u64::from(n) ^ 0x5A5A_A5A5_5A5A_A5A5),
        SiteKey::Outpost { cx, cz } => mix(mix(cx as u64) ^ (cz as u64)),
    }
}

fn resettle_roll(seed: u64, region: [i32; 2], epoch: u64, key: SiteKey, salt: u64) -> u64 {
    let h = mix(mix(mix(mix(seed ^ (region[0] as u64)) ^ (region[1] as u64)) ^ epoch) ^ key_hash(key));
    mix(h ^ salt)
}

pub fn spot_valid(pos: [i32; 2], region: [i32; 2], seed_positions: &[[i32; 2]], sites: &[Site], claims: &[Claim], world_spawn: [i32; 2]) -> bool {
    let min_x = region[0] * REGION_BLOCKS + EDGE_MARGIN;
    let max_x = (region[0] + 1) * REGION_BLOCKS - EDGE_MARGIN;
    let min_z = region[1] * REGION_BLOCKS + EDGE_MARGIN;
    let max_z = (region[1] + 1) * REGION_BLOCKS - EDGE_MARGIN;
    if pos[0] < min_x || pos[0] > max_x || pos[1] < min_z || pos[1] > max_z {
        return false;
    }
    let min_spawn_sq = i64::from(MIN_SPAWN_DISTANCE) * i64::from(MIN_SPAWN_DISTANCE);
    if dist_sq(pos, world_spawn) < min_spawn_sq {
        return false;
    }
    let min_space_sq = i64::from(MIN_SITE_SPACING) * i64::from(MIN_SITE_SPACING);
    if seed_positions.iter().any(|&p| dist_sq(pos, p) < min_space_sq) {
        return false;
    }
    if sites.iter().any(|s| dist_sq(pos, s.pos) < min_space_sq) {
        return false;
    }
    let sc = [pos[0].div_euclid(16), pos[1].div_euclid(16)];
    for claim in claims {
        let hc = claims::chunk(claim.heart());
        let reach = claim.radius + MIN_CLAIM_BUFFER_CHUNKS;
        if (sc[0] - hc[0]).abs() < reach && (sc[1] - hc[1]).abs() < reach {
            return false;
        }
    }
    true
}

pub fn run_epochs(state: &mut RegionState, ctx: &EpochContext<'_>) -> usize {
    if !ctx.rules.factions_enabled || ctx.rules.faction_expansion_days <= 0 {
        return 0;
    }
    let epoch_ticks = (ctx.rules.faction_expansion_days as u64).saturating_mul(DAY);
    if epoch_ticks == 0 {
        return 0;
    }
    let completed = ctx.now / epoch_ticks;
    if state.expanded_to >= completed {
        return 0;
    }
    let min_chunk = [(ctx.region[0] - 1) * REGION_CHUNKS, (ctx.region[1] - 1) * REGION_CHUNKS];
    let max_chunk = [(ctx.region[0] + 2) * REGION_CHUNKS - 1, (ctx.region[1] + 2) * REGION_CHUNKS - 1];
    let candidates = sites::candidates_in_chunk_box(ctx.seed as i64, min_chunk, max_chunk);
    let mut candidate_positions = Vec::with_capacity(candidates.len());
    let mut seed_factions = [false; FactionKind::ALL.len()];
    for key in candidates {
        if let SiteKey::Seed { set, cx, cz } = key {
            candidate_positions.push(sites::centre([cx, cz]));
            if let Some(kind) = sites::pure_owner(ctx.seed, set, cx, cz, ctx.rules.faction_inhabited_percent) {
                seed_factions[usize::from(kind.slot())] = true;
            }
        }
    }
    let mut ran = 0;
    while state.expanded_to < completed && ran < MAX_EPOCHS_PER_TICK {
        let e = state.expanded_to;
        run_one_epoch(state, ctx, e, epoch_ticks, &candidate_positions, &seed_factions);
        state.expanded_to = e + 1;
        ran += 1;
    }
    ran
}

fn run_one_epoch(state: &mut RegionState, ctx: &EpochContext<'_>, epoch: u64, epoch_ticks: u64, candidate_positions: &[[i32; 2]], seed_factions: &[bool; FactionKind::ALL.len()]) {
    let epoch_tick = (epoch + 1).saturating_mul(epoch_ticks);
    if ctx.rules.faction_expansion_percent > 0 {
        let mut present = *seed_factions;
        // Ignore unresettled Seed entries from state.sites so probe results never change founding rolls.
        for site in &state.sites {
            if site.is_active_life() && matches!(site.key, SiteKey::Founded { .. }) {
                if let Some(slot) = present.get_mut(usize::from(site.faction)) {
                    *slot = true;
                }
            }
        }
        let span = u64::try_from(REGION_BLOCKS - 2 * EDGE_MARGIN + 1).unwrap_or(1);
        let base_x = ctx.region[0] * REGION_BLOCKS + EDGE_MARGIN;
        let base_z = ctx.region[1] * REGION_BLOCKS + EDGE_MARGIN;
        let mut founded_n: u8 = 0;
        for (id, &has) in present.iter().enumerate() {
            if !has {
                continue;
            }
            let faction_id = id as u8;
            let Some(kind) = FactionKind::from_id(faction_id) else { continue };
            let mult = ctx.roster.and_then(|r| r.get(faction_id)).map_or(1.0, |row| f64::from(diplomacy::growth_factor(&row.beliefs)));
            let chance_bps = (f64::from(ctx.rules.faction_expansion_percent) * mult * 100.0).round().clamp(0.0, 10_000.0) as u64;
            if epoch_roll(ctx.seed, ctx.region, epoch, faction_id, 0) % 10_000 >= chance_bps {
                continue;
            }
            for t in 0..FOUND_TRIES {
                let rx = epoch_roll(ctx.seed, ctx.region, epoch, faction_id, 10 + u64::from(t) * 2);
                let rz = epoch_roll(ctx.seed, ctx.region, epoch, faction_id, 11 + u64::from(t) * 2);
                let pos = [base_x + (rx % span) as i32, base_z + (rz % span) as i32];
                if !spot_valid(pos, ctx.region, candidate_positions, &state.sites, ctx.claims, ctx.world_spawn) {
                    continue;
                }
                let tier = sites::faction_tier(faction_id, ctx.evo);
                let colony = sites::is_colony_faction(kind);
                let name = kind.names()[(epoch_roll(ctx.seed, ctx.region, epoch, faction_id, 100) % 24) as usize].to_owned();
                let style = sites::default_style(kind, epoch_roll(ctx.seed, ctx.region, epoch, faction_id, 101)).to_owned();
                state.sites.push(Site {
                    key: SiteKey::Founded { epoch: epoch.min(u64::from(u32::MAX)) as u32, n: founded_n },
                    pos,
                    y: None,
                    faction: faction_id,
                    state: SiteState::Planned,
                    name,
                    style,
                    population: 0.25 * sites::capacity(colony, tier),
                    wealth: 0.0,
                    tier,
                    last_tick: epoch_tick,
                    ruined_at: None,
                    built: 0,
                    looted: Vec::new(),
                    rechecked: 0,
                });
                founded_n = founded_n.saturating_add(1);
                break;
            }
        }
    }
    let resettle_ticks = (ctx.rules.faction_resettle_days.max(1) as u64).saturating_mul(DAY);
    for site in &mut state.sites {
        if site.state != SiteState::Ruined || site.is_outpost() {
            continue;
        }
        let Some(ruined_at) = site.ruined_at else { continue };
        if epoch_tick.saturating_sub(ruined_at) < resettle_ticks {
            continue;
        }
        if resettle_roll(ctx.seed, ctx.region, epoch, site.key, 0) % 100 >= RESETTLE_PERCENT {
            continue;
        }
        let old_faction = site.faction;
        let new_faction = pick_resettler(ctx.seed, ctx.roster, ctx.region, epoch, site.key, old_faction);
        site.faction = new_faction;
        site.tier = site.tier.max(sites::faction_tier(new_faction, ctx.evo));
        site.state = SiteState::Planned;
        site.ruined_at = None;
        site.last_tick = epoch_tick;
        site.population = 0.25 * sites::capacity(site.is_colony(), site.tier);
        site.wealth = 0.0;
        site.built = 0;
        site.looted.clear();
        if new_faction != old_faction {
            if let Some(kind) = FactionKind::from_id(new_faction) {
                site.name = kind.names()[(resettle_roll(ctx.seed, ctx.region, epoch, site.key, 2) % 24) as usize].to_owned();
            }
        }
    }
}

fn pick_resettler(seed: u64, roster: Option<&Roster>, region: [i32; 2], epoch: u64, key: SiteKey, old_faction: u8) -> u8 {
    let Some(old_kind) = FactionKind::from_id(old_faction) else { return old_faction };
    let enemies: Vec<u8> = FactionKind::ALL
        .into_iter()
        .filter(|&k| k.settles_overworld() && roster.and_then(|r| r.shifted(old_faction, k.slot())).unwrap_or_else(|| diplomacy::relation(seed, old_kind, k)) == Status::Hostile)
        .map(FactionKind::slot)
        .collect();
    if enemies.is_empty() || resettle_roll(seed, region, epoch, key, 1) & 1 == 0 {
        return old_faction;
    }
    let idx = (resettle_roll(seed, region, epoch, key, 3) % enemies.len() as u64) as usize;
    enemies[idx]
}

#[cfg(test)]
#[path = "tests/expansion_tests.rs"]
mod expansion_tests;
