use super::DIMENSION;
use super::state::try_with_state;
use crate::core::Pos;
use crate::core::camp::{Camp, Known};
use crate::core::factions::{FactionKind, Status};
use crate::core::sites::{
    self, REGION_BLOCKS, REGION_CHUNKS, REGION_VERSION, RegionState, SETS, SeedSet, Site, SiteKey, SiteState,
};
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const REGION_IDLE_TICKS: u64 = 6000;
pub const PROBES_PER_SECOND: usize = 2;
pub const SITE_RADIUS: i32 = 96;
pub const DISCOVER_REACH: i32 = 256;
pub const PROBE_REACH: i32 = 512;
const SAVE_EVERY: u64 = 600;
const DAY_TICKS: u64 = 24_000;

pub type RegionCoord = [i32; 2];

pub fn region_of_block(x: i32, z: i32) -> RegionCoord {
    sites::region_of_block([x, z])
}

pub fn region_of_chunk(cx: i32, cz: i32) -> RegionCoord {
    sites::region_of_chunk([cx, cz])
}

pub fn neighbouring_regions(c: RegionCoord) -> [RegionCoord; 9] {
    [
        [c[0] - 1, c[1] - 1],
        [c[0], c[1] - 1],
        [c[0] + 1, c[1] - 1],
        [c[0] - 1, c[1]],
        c,
        [c[0] + 1, c[1]],
        [c[0] - 1, c[1] + 1],
        [c[0], c[1] + 1],
        [c[0] + 1, c[1] + 1],
    ]
}

fn regions_within(x: i32, z: i32, reach: i32) -> Vec<RegionCoord> {
    let min = region_of_block(x - reach, z - reach);
    let max = region_of_block(x + reach, z + reach);
    let mut out = Vec::new();
    for rz in min[1]..=max[1] {
        for rx in min[0]..=max[0] {
            out.push([rx, rz]);
        }
    }
    out
}

pub fn region_path(world_dir: &Path, coord: RegionCoord) -> PathBuf {
    world_dir.join("foundry_settlements").join("regions").join(format!("r.{}.{}.json", coord[0], coord[1]))
}

#[derive(Debug, PartialEq)]
pub enum RegionLoad {
    Found(RegionState),
    Missing,
    Bad(PathBuf),
}

fn bad_name(path: &Path) -> PathBuf {
    let mut bad = path.with_extension("json.bad");
    let mut n = 1;
    while bad.exists() {
        n += 1;
        bad = path.with_extension(format!("json.bad{n}"));
    }
    bad
}

pub fn read_region(world_dir: &Path, coord: RegionCoord) -> io::Result<RegionLoad> {
    let path = region_path(world_dir, coord);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(RegionLoad::Missing),
        Err(e) => return Err(e),
    };
    match ::serde_json::from_slice::<RegionState>(&bytes) {
        Ok(file) if file.version <= REGION_VERSION => Ok(RegionLoad::Found(file)),
        _ => {
            let bad = bad_name(&path);
            std::fs::rename(&path, &bad)?;
            Ok(RegionLoad::Bad(bad))
        }
    }
}

pub fn write_region(world_dir: &Path, coord: RegionCoord, state: &RegionState) -> io::Result<()> {
    let path = region_path(world_dir, coord);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, state.encode())?;
    std::fs::rename(&tmp, &path)
}

fn dist2_2d(a: [i32; 2], b: [i32; 2]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[1]) - i64::from(b[1]);
    dx * dx + dz * dz
}

fn camp_claims_site(camps: &[Camp], site_pos: [i32; 2]) -> bool {
    let r2 = i64::from(SITE_RADIUS) * i64::from(SITE_RADIUS);
    camps.iter().any(|c| {
        let h = c.hall.unwrap_or(c.center);
        dist2_2d([h[0], h[2]], site_pos) <= r2
    })
}

fn make_seed_site(seed: i64, set: u8, cx: i32, cz: i32, structure: &str, inhabited_percent: i32, evo: f64, camps: &[Camp]) -> Site {
    let mut site = Site::new_seed(seed as u64, set, cx, cz, structure, inhabited_percent);
    if site.state == SiteState::Inhabited {
        site.tier = sites::faction_tier(site.faction, evo);
        site.population = 0.6 * sites::capacity(site.is_colony(), site.tier);
    }
    if camp_claims_site(camps, site.pos) {
        site.state = SiteState::Claimed;
        site.population = 0.0;
    }
    site
}

struct LoadedRegion {
    state: RegionState,
    dirty: bool,
    read_ok: bool,
    last_seen: u64,
}

#[derive(Default)]
pub struct RegionCache {
    regions: BTreeMap<RegionCoord, LoadedRegion>,
    probe_second: u64,
    probes_used: usize,
    revealed_caravans: BTreeMap<Pos, u64>,
    last_save: u64,
}

impl RegionCache {
    pub fn loaded_coords(&self) -> Vec<RegionCoord> {
        self.regions.keys().copied().collect()
    }

    pub fn get(&self, coord: RegionCoord) -> Option<&RegionState> {
        self.regions.get(&coord).map(|r| &r.state)
    }

    fn ensure_loaded(&mut self, world_dir: Option<&Path>, coord: RegionCoord, now: u64) -> &mut LoadedRegion {
        if self.regions.contains_key(&coord) {
            let entry = self.regions.get_mut(&coord).unwrap();
            entry.last_seen = now;
            return entry;
        }
        let (state, read_ok) = match world_dir {
            Some(dir) => match read_region(dir, coord) {
                Ok(RegionLoad::Found(r)) => (r, true),
                Ok(RegionLoad::Missing) => (RegionState::new(), true),
                Ok(RegionLoad::Bad(bad)) => {
                    log::error!("Foundry Settlements: region r.{}.{}.json could not be read and was kept as {}", coord[0], coord[1], bad.display());
                    (RegionState::new(), true)
                }
                Err(e) => {
                    log::warn!("Foundry Settlements: region r.{}.{}.json can't be opened yet: {e}", coord[0], coord[1]);
                    (RegionState::new(), false)
                }
            },
            None => (RegionState::new(), true),
        };
        self.regions.insert(coord, LoadedRegion { state, dirty: false, read_ok, last_seen: now });
        self.regions.get_mut(&coord).unwrap()
    }

    pub fn sync_active_regions(&mut self, world_dir: Option<&Path>, players: &[Pos], now: u64) {
        let mut active = BTreeSet::new();
        for p in players {
            for c in neighbouring_regions(region_of_block(p[0], p[2])) {
                active.insert(c);
            }
        }
        for c in &active {
            self.ensure_loaded(world_dir, *c, now);
        }
        let drop_coords: Vec<RegionCoord> = self
            .regions
            .iter()
            .filter(|(c, r)| !active.contains(*c) && now.saturating_sub(r.last_seen) >= REGION_IDLE_TICKS)
            .map(|(c, _)| *c)
            .collect();
        for c in drop_coords {
            if let Some(entry) = self.regions.remove(&c) {
                if entry.dirty && entry.read_ok {
                    if let Some(dir) = world_dir {
                        if let Err(e) = write_region(dir, c, &entry.state) {
                            log::error!("Foundry Settlements: writing region r.{}.{}.json on unload failed: {e}", c[0], c[1]);
                        }
                    }
                }
            }
        }
    }

    pub fn save_dirty(&mut self, world_dir: &Path) {
        for (&coord, entry) in &mut self.regions {
            if entry.dirty && entry.read_ok {
                match write_region(world_dir, coord, &entry.state) {
                    Ok(()) => entry.dirty = false,
                    Err(e) => log::error!("Foundry Settlements: writing region r.{}.{}.json failed: {e}", coord[0], coord[1]),
                }
            }
        }
    }

    fn take_probe_budget(&mut self, time: u64) -> bool {
        let sec = time / 20;
        if sec != self.probe_second {
            self.probe_second = sec;
            self.probes_used = 0;
        }
        if self.probes_used >= PROBES_PER_SECOND {
            return false;
        }
        self.probes_used += 1;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn probe_near(
        &mut self,
        world_dir: Option<&Path>,
        seed: i64,
        players: &[Pos],
        camps: &[Camp],
        inhabited_percent: i32,
        evo: f64,
        time: u64,
        mut probe_fn: impl FnMut(&SeedSet, [i32; 2]) -> Option<String>,
    ) -> usize {
        let mut probed = 0;
        for &pos in players {
            for key in sites::near(seed, pos, PROBE_REACH) {
                let SiteKey::Seed { set, cx, cz } = key else { continue };
                let coord = region_of_chunk(cx, cz);
                let already = self.ensure_loaded(world_dir, coord, time).state.has_key(key);
                if already {
                    continue;
                }
                if !self.take_probe_budget(time) {
                    return probed;
                }
                probed += 1;
                let Some(seed_set) = SETS.get(usize::from(set)) else { continue };
                let result = probe_fn(seed_set, [cx, cz]);
                let entry = self.ensure_loaded(world_dir, coord, time);
                match result {
                    Some(structure) => {
                        let site = make_seed_site(seed, set, cx, cz, &structure, inhabited_percent, evo, camps);
                        entry.state.sites.push(site);
                        entry.dirty = true;
                    }
                    None => {
                        entry.state.empty_cells.push(key);
                        entry.dirty = true;
                    }
                }
            }
        }
        probed
    }

    pub fn discover_for_camps(&mut self, players: &[(u128, Pos)], camps: &mut [Camp], day: u64) -> bool {
        let mut changed = false;
        let reach2 = i64::from(DISCOVER_REACH) * i64::from(DISCOVER_REACH);
        let site_r2 = i64::from(SITE_RADIUS) * i64::from(SITE_RADIUS);

        for &(uuid, pos) in players {
            let p2 = [pos[0], pos[2]];
            let coords = regions_within(pos[0], pos[2], DISCOVER_REACH);
            for coord in coords {
                let Some(entry) = self.regions.get_mut(&coord) else { continue };
                for site in &mut entry.state.sites {
                    if site.state == SiteState::Abandoned {
                        continue;
                    }
                    if dist2_2d(site.pos, p2) > reach2 {
                        continue;
                    }
                    // A hall already claimed by a player before this update becomes Claimed.
                    // Pillagers hold an outpost until it is cleared, however near a hall stands.
                    if site.state == SiteState::Inhabited && !site.is_outpost() && camps.iter().any(|c| {
                        let h = c.hall.unwrap_or(c.center);
                        dist2_2d([h[0], h[2]], site.pos) <= site_r2
                    }) {
                        site.state = SiteState::Claimed;
                        entry.dirty = true;
                    }
                    let known = Known {
                        key: site.key,
                        pos: site.pos,
                        faction: site.faction,
                        name: site.name.clone(),
                        state: site.state,
                        seen_day: day,
                    };
                    for camp in camps.iter_mut() {
                        if camp.is_manager(uuid) && camp.remember_site(known.clone()) {
                            changed = true;
                        }
                    }
                }
            }
        }

        // An allied caravan reveals the nearest unknown site of its faction.
        for camp in camps.iter_mut() {
            let Some(caravan) = &camp.trade.caravan else { continue };
            let Some(faction) = camp.factions.get(caravan.faction) else { continue };
            if faction.status != Status::Ally {
                continue;
            }
            if self.revealed_caravans.get(&camp.center) == Some(&caravan.arrived) {
                continue;
            }
            self.revealed_caravans.insert(camp.center, caravan.arrived);
            let origin = camp.hall.unwrap_or(camp.center);
            let o2 = [origin[0], origin[2]];
            let nearest = self
                .regions
                .values()
                .flat_map(|r| r.state.sites.iter())
                .filter(|s| {
                    s.faction == caravan.faction
                        && matches!(s.state, SiteState::Inhabited | SiteState::Planned)
                        && !camp.known.iter().any(|k| k.key == s.key)
                })
                .min_by_key(|s| dist2_2d(s.pos, o2))
                .cloned();
            if let Some(site) = nearest {
                let entry = Known {
                    key: site.key,
                    pos: site.pos,
                    faction: site.faction,
                    name: site.name,
                    state: site.state,
                    seen_day: day,
                };
                if camp.remember_site(entry) {
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn check_hall_claim(
        &mut self,
        world_dir: Option<&Path>,
        seed: i64,
        pos: Pos,
        inhabited_percent: i32,
        evo: f64,
        now: u64,
    ) -> Option<(u8, String)> {
        let p2 = [pos[0], pos[2]];
        let r2 = i64::from(SITE_RADIUS) * i64::from(SITE_RADIUS);
        let coords = regions_within(pos[0], pos[2], SITE_RADIUS);
        for &coord in &coords {
            let entry = self.ensure_loaded(world_dir, coord, now);
            if let Some(site) = entry.state.sites.iter().find(|s| dist2_2d(s.pos, p2) <= r2 && s.state == SiteState::Inhabited) {
                return Some((site.faction, site.name.clone()));
            }
        }
        // Pure candidate check: never waits for a probe.
        for key in sites::near(seed, pos, SITE_RADIUS) {
            let SiteKey::Seed { set, cx, cz } = key else { continue };
            if !sites::is_colony_set(set) {
                continue;
            }
            let coord = region_of_chunk(cx, cz);
            let entry = self.ensure_loaded(world_dir, coord, now);
            if entry.state.has_key(key) {
                continue;
            }
            let site = make_seed_site(seed, set, cx, cz, "", inhabited_percent, evo, &[]);
            let refused = (site.state == SiteState::Inhabited).then(|| (site.faction, site.name.clone()));
            entry.state.sites.push(site);
            entry.dirty = true;
            if refused.is_some() {
                return refused;
            }
        }
        None
    }

    pub fn resolve_hall_at(&mut self, world_dir: Option<&Path>, seed: i64, pos: Pos, inhabited_percent: i32, evo: f64, now: u64) {
        let _ = self.check_hall_claim(world_dir, seed, pos, inhabited_percent, evo, now);
    }

    pub fn mark_claimed(&mut self, world_dir: Option<&Path>, pos: Pos, now: u64) {
        let p2 = [pos[0], pos[2]];
        let r2 = i64::from(SITE_RADIUS) * i64::from(SITE_RADIUS);
        for coord in regions_within(pos[0], pos[2], SITE_RADIUS) {
            let entry = self.ensure_loaded(world_dir, coord, now);
            for site in &mut entry.state.sites {
                if dist2_2d(site.pos, p2) <= r2 && site.state != SiteState::Claimed && !site.is_outpost() {
                    site.state = SiteState::Claimed;
                    entry.dirty = true;
                }
            }
        }
    }

    /// Records or ruins the world's site of a pillager outpost ([`RegionState::outpost`]).
    pub fn sync_outpost(&mut self, world_dir: Option<&Path>, pos: [i32; 2], destroyed_at: Option<u64>, now: u64) -> Site {
        let entry = self.ensure_loaded(world_dir, region_of_block(pos[0], pos[1]), now);
        let (site, changed) = entry.state.outpost(pos, destroyed_at);
        entry.dirty |= changed;
        site
    }

    // FACTIONS-EVO S3 (begin): site queries and mutations for faction presence and destruction.
    pub fn inhabited_sites_near(
        &mut self,
        players: &[Pos],
        reach: i32,
        faction_clock: u64,
        evo: f64,
        roster: Option<&crate::core::diplomacy::Roster>,
    ) -> Vec<(RegionCoord, Site)> {
        let reach2 = i64::from(reach) * i64::from(reach);
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for &p in players {
            let p2 = [p[0], p[2]];
            for coord in regions_within(p[0], p[2], reach) {
                let Some(entry) = self.regions.get_mut(&coord) else { continue };
                for site in &mut entry.state.sites {
                    // An outpost's own pillagers hold it: no presence NPCs.
                    if site.state != SiteState::Inhabited || site.is_outpost() {
                        continue;
                    }
                    if dist2_2d(site.pos, p2) > reach2 {
                        continue;
                    }
                    if !seen.insert((coord, site.key)) {
                        continue;
                    }
                    let before_tick = site.last_tick;
                    match roster {
                        Some(r) => sites::advance_with_roster(site, faction_clock, evo, r),
                        None => sites::advance(site, faction_clock, evo),
                    }
                    if site.last_tick != before_tick {
                        entry.dirty = true;
                    }
                    out.push((coord, site.clone()));
                }
            }
        }
        out
    }

    pub fn with_site_mut<T>(&mut self, coord: RegionCoord, key: SiteKey, f: impl FnOnce(&mut Site) -> T) -> Option<T> {
        let entry = self.regions.get_mut(&coord)?;
        let site = entry.state.sites.iter_mut().find(|s| s.key == key)?;
        let out = f(site);
        entry.dirty = true;
        Some(out)
    }

    pub fn with_inhabited_site_at_mut<T>(
        &mut self,
        pos: Pos,
        only_colony: bool,
        f: impl FnOnce(RegionCoord, &mut Site) -> T,
    ) -> Option<T> {
        let p2 = [pos[0], pos[2]];
        let r2 = i64::from(SITE_RADIUS) * i64::from(SITE_RADIUS);
        for coord in regions_within(pos[0], pos[2], SITE_RADIUS) {
            let Some(entry) = self.regions.get_mut(&coord) else { continue };
            if let Some(site) = entry
                .state
                .sites
                .iter_mut()
                .find(|s| s.state == SiteState::Inhabited && (!only_colony || s.is_colony()) && dist2_2d(s.pos, p2) <= r2)
            {
                let out = f(coord, site);
                entry.dirty = true;
                return Some(out);
            }
        }
        None
    }
    // FACTIONS-EVO S3 (end)

    // FACTIONS-EVO S4 (begin): expansion epochs and colony-building queries on loaded regions.
    #[allow(clippy::too_many_arguments)]
    pub fn run_epochs(
        &mut self,
        seed: u64,
        faction_clock: u64,
        evo: f64,
        rules: &crate::core::rules::Rules,
        roster: Option<&crate::core::diplomacy::Roster>,
        claims: &[crate::core::claims::Claim],
        world_spawn: [i32; 2],
    ) -> usize {
        let mut total = 0;
        for (&coord, entry) in &mut self.regions {
            let ctx = crate::core::expansion::EpochContext {
                seed,
                region: coord,
                now: faction_clock,
                evo,
                rules,
                roster,
                claims,
                world_spawn,
            };
            let ran = crate::core::expansion::run_epochs(&mut entry.state, &ctx);
            if ran > 0 {
                entry.dirty = true;
                total += ran;
            }
        }
        total
    }

    pub fn build_candidates(
        &mut self,
        faction_clock: u64,
        evo: f64,
        roster: Option<&crate::core::diplomacy::Roster>,
    ) -> Vec<(RegionCoord, Site)> {
        let mut out = Vec::new();
        for (&coord, entry) in &mut self.regions {
            for site in &mut entry.state.sites {
                if !matches!(site.state, SiteState::Planned | SiteState::Inhabited) {
                    continue;
                }
                let before_tick = site.last_tick;
                match roster {
                    Some(r) => sites::advance_with_roster(site, faction_clock, evo, r),
                    None => sites::advance(site, faction_clock, evo),
                }
                if site.last_tick != before_tick {
                    entry.dirty = true;
                }
                if crate::core::colony_build::needs_build(site) {
                    out.push((coord, site.clone()));
                }
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    pub fn repick_planned_site(
        &mut self,
        coord: RegionCoord,
        key: SiteKey,
        seed: u64,
        attempt: u32,
        claims: &[crate::core::claims::Claim],
        world_spawn: [i32; 2],
    ) -> Option<[i32; 2]> {
        let entry = self.regions.get_mut(&coord)?;
        let min_chunk = [(coord[0] - 1) * REGION_CHUNKS, (coord[1] - 1) * REGION_CHUNKS];
        let max_chunk = [(coord[0] + 2) * REGION_CHUNKS - 1, (coord[1] + 2) * REGION_CHUNKS - 1];
        let seed_positions: Vec<[i32; 2]> = sites::candidates_in_chunk_box(seed as i64, min_chunk, max_chunk)
            .into_iter()
            .filter_map(|k| match k {
                SiteKey::Seed { cx, cz, .. } => Some(sites::centre([cx, cz])),
                SiteKey::Founded { .. } | SiteKey::Outpost { .. } => None,
            })
            .collect();
        let new_pos = crate::core::colony_build::repick_spot(
            seed,
            coord,
            key,
            attempt,
            &seed_positions,
            &entry.state.sites,
            claims,
            world_spawn,
        )?;
        let site = entry.state.sites.iter_mut().find(|s| s.key == key && s.state == SiteState::Planned)?;
        site.pos = new_pos;
        site.y = None;
        entry.dirty = true;
        Some(new_pos)
    }

    pub fn founded_sites(&self) -> Vec<(RegionCoord, Site)> {
        let mut out = Vec::new();
        for (&coord, entry) in &self.regions {
            for site in &entry.state.sites {
                if matches!(site.key, SiteKey::Founded { .. }) || site.state == SiteState::Planned || site.built > 0 {
                    out.push((coord, site.clone()));
                }
            }
        }
        out
    }
    // FACTIONS-EVO S4 (end)
}

static CACHE: Mutex<Option<RegionCache>> = Mutex::new(None);

/// Where every faction site of the regions held in memory stands.
pub fn site_spots() -> Vec<Pos> {
    with_cache(|cache| cache.regions.values().flat_map(|r| r.state.sites.iter().map(|s| [s.pos[0], 64, s.pos[1]])).collect())
}

fn with_cache<T>(f: impl FnOnce(&mut RegionCache) -> T) -> T {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(RegionCache::default))
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if host.level(DIMENSION) != Some(level) {
        return;
    }
    let Some((rules, faction_clock, evo, roster, camps_snapshot)) = try_with_state(|s| {
        (s.rules.clone(), s.faction_clock, s.evolution.evolution.factor(), s.roster.clone(), s.camps.clone())
    }) else {
        return;
    };
    if !rules.factions_enabled {
        return;
    }
    let inhabited = rules.faction_inhabited_percent;
    let claims: Vec<crate::core::claims::Claim> = camps_snapshot.iter().map(crate::core::claims::Claim::of).collect();
    let Some(seed) = level.seed(&*host) else { return };
    let world_dir = host.world_dir();
    let mut player_pos = Vec::new();
    let mut player_ids = Vec::new();
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) {
            continue;
        }
        let Some(at) = p.body(&*host).and_then(|body| body.entity().position(&*host)) else { continue };
        let pos = at.map(|v| v.floor() as i32);
        player_pos.push(pos);
        player_ids.push((p.uuid(), pos));
    }
    let day = time / DAY_TICKS;
    let should_save = with_cache(|cache| {
        cache.sync_active_regions(world_dir.as_deref(), &player_pos, time);
        cache.probe_near(world_dir.as_deref(), seed, &player_pos, &camps_snapshot, inhabited, evo, time, |set, chunk| {
            super::map::probe(&*host, level, set, chunk)
        });
        // FACTIONS-EVO S4: run per-region expansion and resettlement epochs on loaded regions.
        cache.run_epochs(seed as u64, faction_clock, evo, &rules, roster.as_ref(), &claims, [0, 0]);
        let due = time >= cache.last_save + SAVE_EVERY || time < cache.last_save;
        if due {
            cache.last_save = time;
        }
        due
    });
    if !camps_snapshot.is_empty() {
        let _ = try_with_state(|s| {
            let changed = with_cache(|cache| cache.discover_for_camps(&player_ids, &mut s.camps, day));
            if changed {
                s.dirty = true;
            }
        });
    }
    if should_save {
        if let Some(dir) = world_dir.as_deref() {
            with_cache(|cache| cache.save_dirty(dir));
        }
    }
}

pub fn hall_inhabited_owner(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<String> {
    if host.level(DIMENSION) != Some(level) {
        return None;
    }
    let (enabled, inhabited, evo, roster) = try_with_state(|s| {
        (s.rules.factions_enabled, s.rules.faction_inhabited_percent, s.evolution.evolution.factor(), s.roster.clone())
    })?;
    if !enabled {
        return None;
    }
    let seed = level.seed(host)?;
    let world_dir = host.world_dir();
    let now = level.game_time(host).unwrap_or(0).max(0) as u64;
    let (faction_id, site_name) = with_cache(|cache| cache.check_hall_claim(world_dir.as_deref(), seed, pos, inhabited, evo, now))?;
    let holder = roster
        .as_ref()
        .and_then(|r| r.get(faction_id))
        .map(|r| r.name.clone())
        .or_else(|| FactionKind::from_id(faction_id).map(|k| k.names()[0].to_owned()))
        .unwrap_or(site_name);
    Some(holder)
}

pub fn resolve_hall(host: &dyn ServerHost, level: LevelRef, pos: Pos) {
    if host.level(DIMENSION) != Some(level) {
        return;
    }
    let Some((enabled, inhabited, evo)) = try_with_state(|s| {
        (s.rules.factions_enabled, s.rules.faction_inhabited_percent, s.evolution.evolution.factor())
    }) else {
        return;
    };
    if !enabled {
        return;
    }
    let Some(seed) = level.seed(host) else { return };
    let world_dir = host.world_dir();
    let now = level.game_time(host).unwrap_or(0).max(0) as u64;
    with_cache(|cache| cache.resolve_hall_at(world_dir.as_deref(), seed, pos, inhabited, evo, now));
}

pub fn mark_claimed(host: &dyn ServerHost, pos: Pos) {
    let world_dir = host.world_dir();
    let now = host.level(DIMENSION).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64;
    with_cache(|cache| cache.mark_claimed(world_dir.as_deref(), pos, now));
}

pub fn save_all(host: &dyn ServerHost) {
    if let Some(dir) = host.world_dir() {
        with_cache(|cache| cache.save_dirty(&dir));
    }
}

pub fn reset(host: &dyn ServerHost) {
    if let Some(dir) = host.world_dir() {
        with_cache(|cache| cache.save_dirty(&dir));
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn sync_outpost(host: &dyn ServerHost, pos: [i32; 2], destroyed_at: Option<u64>, now: u64) -> Site {
    let world_dir = host.world_dir();
    with_cache(|cache| cache.sync_outpost(world_dir.as_deref(), pos, destroyed_at, now))
}

// FACTIONS-EVO S3 (begin): region-cache helpers for `engine::faction_npcs`.
pub fn inhabited_sites_near(
    players: &[Pos],
    reach: i32,
    faction_clock: u64,
    evo: f64,
    roster: Option<&crate::core::diplomacy::Roster>,
) -> Vec<(RegionCoord, Site)> {
    with_cache(|cache| cache.inhabited_sites_near(players, reach, faction_clock, evo, roster))
}

pub fn with_site_mut<T>(coord: RegionCoord, key: SiteKey, f: impl FnOnce(&mut Site) -> T) -> Option<T> {
    with_cache(|cache| cache.with_site_mut(coord, key, f))
}

pub fn with_inhabited_site_at_mut<T>(
    pos: Pos,
    only_colony: bool,
    f: impl FnOnce(RegionCoord, &mut Site) -> T,
) -> Option<T> {
    with_cache(|cache| cache.with_inhabited_site_at_mut(pos, only_colony, f))
}
// FACTIONS-EVO S3 (end)

// FACTIONS-EVO S4 (begin): region-cache helpers for `engine::colony_build` and `/foundry sites founded`.
pub fn build_candidates(
    faction_clock: u64,
    evo: f64,
    roster: Option<&crate::core::diplomacy::Roster>,
) -> Vec<(RegionCoord, Site)> {
    with_cache(|cache| cache.build_candidates(faction_clock, evo, roster))
}

pub fn repick_planned_site(
    coord: RegionCoord,
    key: SiteKey,
    seed: u64,
    attempt: u32,
    claims: &[crate::core::claims::Claim],
    world_spawn: [i32; 2],
) -> Option<[i32; 2]> {
    with_cache(|cache| cache.repick_planned_site(coord, key, seed, attempt, claims, world_spawn))
}

pub fn founded_sites() -> Vec<(RegionCoord, Site)> {
    with_cache(|cache| cache.founded_sites())
}
// FACTIONS-EVO S4 (end)

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::{KnownState, MAX_KNOWN};
    use crate::core::factions::FactionKind;
    use crate::core::permissions::Rank;
    use crate::core::traders::{Caravan, Kind};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp_dir(tag: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let id = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("foundry_s2_{tag}_{}_{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn region_round_trip_and_missing_fields() {
        let dir = tmp_dir("roundtrip");
        let mut region = RegionState::new();
        region.expanded_to = 42;
        region.empty_cells.push(SiteKey::Seed { set: 1, cx: 5, cz: -3 });
        region.sites.push(Site {
            key: SiteKey::Seed { set: 0, cx: 12, cz: 34 },
            pos: [200, 552],
            y: Some(64),
            faction: 1,
            state: SiteState::Inhabited,
            name: "Oakhaven".into(),
            style: "foundry_settlements:medieval_oak_colony".into(),
            population: 9.5,
            wealth: 240.0,
            tier: 2,
            last_tick: 12_000,
            ruined_at: None,
            built: 3,
            looted: vec![[201, 65, 550]],
            rechecked: 0,
        });
        write_region(&dir, [0, 0], &region).unwrap();
        assert_eq!(read_region(&dir, [0, 0]).unwrap(), RegionLoad::Found(region));

        let path = region_path(&dir, [1, -1]);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"sites":[{"name":"Sparse"}]}"#).unwrap();
        match read_region(&dir, [1, -1]).unwrap() {
            RegionLoad::Found(loaded) => {
                assert_eq!(loaded.version, 0);
                assert_eq!(loaded.sites.len(), 1);
                assert_eq!(loaded.sites[0].name, "Sparse");
                assert_eq!(loaded.sites[0].state, SiteState::Planned);
                assert!(loaded.empty_cells.is_empty());
            }
            other => panic!("expected Found, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_file_is_kept() {
        let dir = tmp_dir("bad");
        let path = region_path(&dir, [2, 3]);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not valid json {{{").unwrap();
        let loaded = read_region(&dir, [2, 3]).unwrap();
        let RegionLoad::Bad(bad_path) = loaded else { panic!("expected Bad, got {loaded:?}") };
        assert!(bad_path.exists());
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(&bad_path).unwrap(), "not valid json {{{");

        std::fs::write(&path, r#"{"version":999}"#).unwrap();
        let loaded2 = read_region(&dir, [2, 3]).unwrap();
        let RegionLoad::Bad(bad_path2) = loaded2 else { panic!("expected Bad for future version") };
        assert!(bad_path2.exists());
        assert_ne!(bad_path, bad_path2);
        assert!(bad_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_neighbouring_regions_load() {
        let dir = tmp_dir("neighbours");
        assert_eq!(REGION_BLOCKS, REGION_CHUNKS * 16);
        for coord in [[0, 0], [1, 0], [3, 0], [-5, 4]] {
            write_region(&dir, coord, &RegionState::new()).unwrap();
        }
        let mut cache = RegionCache::default();
        cache.sync_active_regions(Some(&dir), &[[100, 64, 100]], 100);
        let loaded = cache.loaded_coords();
        assert_eq!(loaded.len(), 9);
        assert!(loaded.contains(&[0, 0]));
        assert!(loaded.contains(&[1, 0]));
        assert!(loaded.contains(&[-1, -1]));
        assert!(!loaded.contains(&[3, 0]));
        assert!(!loaded.contains(&[-5, 4]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inhabited_hall_refuses_claim() {
        let dir = tmp_dir("hall_refuse");
        let seed = 42_i64;
        let mut inhabited_cell = None;
        let mut abandoned_cell = None;
        for rx in -10..=10 {
            for rz in -10..=10 {
                let [cx, cz] = sites::candidate(seed, &SETS[0], rx, rz);
                match sites::owner(seed as u64, 0, cx, cz, "", 70) {
                    Some(kind) if inhabited_cell.is_none() => inhabited_cell = Some((cx, cz, kind)),
                    None if abandoned_cell.is_none() => abandoned_cell = Some((cx, cz)),
                    _ => {}
                }
            }
        }
        let (icx, icz, kind) = inhabited_cell.expect("seed 42 has an inhabited colony");
        let (acx, acz) = abandoned_cell.expect("seed 42 has an abandoned colony");

        let mut cache = RegionCache::default();
        let ipos = sites::centre([icx, icz]);
        let refused = cache.check_hall_claim(Some(&dir), seed, [ipos[0] + 10, 64, ipos[1] - 10], 70, 0.0, 100);
        assert!(refused.is_some());
        assert_eq!(refused.unwrap().0, kind.slot());
        assert!(cache.loaded_coords().contains(&region_of_chunk(icx, icz)));

        let apos = sites::centre([acx, acz]);
        assert!(cache.check_hall_claim(Some(&dir), seed, [apos[0], 64, apos[1]], 70, 0.0, 100).is_none());

        cache.mark_claimed(Some(&dir), [ipos[0], 64, ipos[1]], 200);
        assert!(cache.check_hall_claim(Some(&dir), seed, [ipos[0], 64, ipos[1]], 70, 0.0, 200).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn probe_budget_caps_at_two_per_second_and_caches_empty_cells() {
        let dir = tmp_dir("budget");
        let seed = 7_i64;
        let mut cache = RegionCache::default();
        let players = vec![[0, 64, 0], [3000, 64, 0], [6000, 64, 0], [9000, 64, 0]];
        let mut calls = 0;
        let probed_first = cache.probe_near(Some(&dir), seed, &players, &[], 70, 0.0, 100, |_, _| {
            calls += 1;
            None
        });
        assert!(probed_first <= PROBES_PER_SECOND);
        assert_eq!(calls, probed_first);

        let probed_same_sec = cache.probe_near(Some(&dir), seed, &players, &[], 70, 0.0, 119, |_, _| {
            calls += 1;
            None
        });
        assert_eq!(probed_same_sec, 0);

        let probed_next_sec = cache.probe_near(Some(&dir), seed, &players, &[], 70, 0.0, 120, |_, _| {
            calls += 1;
            None
        });
        assert!(probed_next_sec <= PROBES_PER_SECOND);
        assert_eq!(calls, probed_first + probed_next_sec);

        cache.save_dirty(&dir);
        let mut cache2 = RegionCache::default();
        let mut calls2 = 0;
        let first_player = vec![[0, 64, 0]];
        let _ = cache2.probe_near(Some(&dir), seed, &first_player, &[], 70, 0.0, 200, |_, _| {
            calls2 += 1;
            None
        });
        let loaded_empties: usize = cache2.regions.values().map(|r| r.state.empty_cells.len()).sum();
        assert!(loaded_empties >= probed_first.min(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discovery_within_256_blocks_records_known_for_managers_only() {
        let mut cache = RegionCache::default();
        let key = SiteKey::Seed { set: 0, cx: 10, cz: 10 };
        let pos = sites::centre([10, 10]);
        let coord = region_of_chunk(10, 10);
        let entry = cache.ensure_loaded(None, coord, 0);
        entry.state.sites.push(Site {
            key,
            pos,
            faction: FactionKind::CivilGuild.slot(),
            state: SiteState::Inhabited,
            name: "Millbrook".into(),
            ..Default::default()
        });

        let owner = 1_u128;
        let officer = 2_u128;
        let friend = 3_u128;
        let mut camp = Camp::new(owner, "Home", [0, 64, 0]);
        camp.permissions.set_rank(officer, Rank::Officer);
        camp.permissions.set_rank(friend, Rank::Friend);

        // Friend within 256 blocks does not add to known.
        assert!(!cache.discover_for_camps(&[(friend, [pos[0], 64, pos[1]])], std::slice::from_mut(&mut camp), 5));
        assert!(camp.known.is_empty());

        // Officer at 257 blocks does not add to known.
        assert!(!cache.discover_for_camps(&[(officer, [pos[0] + 257, 64, pos[1]])], std::slice::from_mut(&mut camp), 5));
        assert!(camp.known.is_empty());

        // Officer at 256 blocks adds to known.
        assert!(cache.discover_for_camps(&[(officer, [pos[0] + 256, 64, pos[1]])], std::slice::from_mut(&mut camp), 5));
        assert_eq!(camp.known.len(), 1);
        assert_eq!(camp.known[0].name, "Millbrook");
        assert_eq!(camp.known[0].seen_day, 5);
    }

    #[test]
    fn known_list_caps_at_64_and_forgets_farthest_and_oldest() {
        let mut camp = Camp::new(1, "Home", [0, 64, 0]);
        for i in 0..MAX_KNOWN {
            camp.remember_site(Known {
                key: SiteKey::Founded { epoch: 1, n: i as u8 },
                pos: [(i as i32 + 1) * 100, 0],
                faction: 0,
                name: format!("Site {i}"),
                state: KnownState::Inhabited,
                seen_day: 10,
            });
        }
        assert_eq!(camp.known.len(), MAX_KNOWN);

        // Adding a closer site drops the farthest one (Site 63 at x=6400).
        camp.remember_site(Known {
            key: SiteKey::Founded { epoch: 2, n: 0 },
            pos: [50, 0],
            faction: 0,
            name: "Near".into(),
            state: KnownState::Inhabited,
            seen_day: 12,
        });
        assert_eq!(camp.known.len(), MAX_KNOWN);
        assert!(camp.known.iter().any(|k| k.name == "Near"));
        assert!(!camp.known.iter().any(|k| k.name == "Site 63"));
    }

    #[test]
    fn allied_caravan_reveals_nearest_unknown_site() {
        let mut cache = RegionCache::default();
        let coord = region_of_block(500, 0);
        let entry = cache.ensure_loaded(None, coord, 0);
        entry.state.sites.push(Site {
            key: SiteKey::Seed { set: 0, cx: 40, cz: 0 },
            pos: [648, 8],
            faction: FactionKind::CivilSettlement.slot(),
            state: SiteState::Inhabited,
            name: "FarTown".into(),
            ..Default::default()
        });
        entry.state.sites.push(Site {
            key: SiteKey::Seed { set: 0, cx: 20, cz: 0 },
            pos: [328, 8],
            faction: FactionKind::CivilSettlement.slot(),
            state: SiteState::Inhabited,
            name: "NearTown".into(),
            ..Default::default()
        });

        let mut camp = Camp::new(1, "Home", [0, 64, 0]);
        camp.factions.ensure(1, 0);
        camp.factions.set(FactionKind::CivilSettlement.slot(), 80.0);
        camp.trade.caravan = Some(Caravan { sky: false,
            kind: Kind::Bulk,
            name: "Bram".into(),
            uuid: 10,
            arrived: 1000,
            leaves: 2000,
            purse: 100,
            offers: Vec::new(),
            captives: Vec::new(),
            spot: [0, 64, 0],
            edge: [16, 64, 0],
            departing: false,
            met: true,
            missing: 0,
            faction: FactionKind::CivilSettlement.slot(),
            pack_animals: Vec::new(),
        });

        assert!(cache.discover_for_camps(&[], std::slice::from_mut(&mut camp), 3));
        assert_eq!(camp.known.len(), 1);
        assert_eq!(camp.known[0].name, "NearTown");

        // Same caravan does not reveal a second site.
        assert!(!cache.discover_for_camps(&[], std::slice::from_mut(&mut camp), 3));
        assert_eq!(camp.known.len(), 1);
    }

    #[test]
    fn idle_region_unloads_after_five_minutes_and_flushes_dirty() {
        let dir = tmp_dir("idle");
        let mut cache = RegionCache::default();
        cache.sync_active_regions(Some(&dir), &[[0, 64, 0]], 100);
        {
            let entry = cache.ensure_loaded(Some(&dir), [0, 0], 100);
            entry.state.expanded_to = 7;
            entry.dirty = true;
        }
        // Move player far away; before 6000 ticks, region [0, 0] stays loaded.
        cache.sync_active_regions(Some(&dir), &[[20_000, 64, 20_000]], 100 + REGION_IDLE_TICKS - 1);
        assert!(cache.loaded_coords().contains(&[0, 0]));

        // At 6000 ticks idle, region [0, 0] flushes to disk and unloads.
        cache.sync_active_regions(Some(&dir), &[[20_000, 64, 20_000]], 100 + REGION_IDLE_TICKS);
        assert!(!cache.loaded_coords().contains(&[0, 0]));
        match read_region(&dir, [0, 0]).unwrap() {
            RegionLoad::Found(r) => assert_eq!(r.expanded_to, 7),
            other => panic!("expected flushed region, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_outpost_site_is_kept_once_gets_no_npcs_and_no_hall_takes_it() {
        let dir = tmp_dir("outpost");
        let mut cache = RegionCache::default();
        cache.sync_outpost(Some(&dir), [208, 16], None, 100);
        cache.sync_outpost(Some(&dir), [208, 16], None, 200);
        assert_eq!(cache.get([0, 0]).unwrap().sites.len(), 1);
        assert!(cache.inhabited_sites_near(&[[208, 64, 16]], 64, 0, 0.0, None).is_empty());
        cache.mark_claimed(Some(&dir), [208, 64, 16], 300);
        assert_eq!(cache.get([0, 0]).unwrap().sites[0].state, SiteState::Inhabited);
        cache.save_dirty(&dir);
        match read_region(&dir, [0, 0]).unwrap() {
            RegionLoad::Found(r) => assert!(r.sites[0].is_outpost()),
            other => panic!("expected a saved outpost, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_camp_save_without_known_loads_empty() {
        let camp = Camp::new(1, "Legacy", [0, 64, 0]);
        let mut val: ::serde_json::Value = ::serde_json::to_value(&camp).unwrap();
        val.as_object_mut().unwrap().remove("known");
        let loaded: Camp = ::serde_json::from_value(val).unwrap();
        assert!(loaded.known.is_empty());
    }

    #[test]
    fn epochs_found_planned_sites_and_repick_updates_region() {
        let dir = tmp_dir("epochs_s4");
        let mut cache = RegionCache::default();
        cache.sync_active_regions(Some(&dir), &[[500, 64, 500]], 100);
        let mut rules = crate::core::rules::Rules::default();
        rules.faction_expansion_percent = 25;
        let ran = cache.run_epochs(42_001, 2 * 10 * DAY_TICKS, 0.3, &rules, None, &[], [0, 0]);
        assert!(ran > 0);
        let candidates = cache.build_candidates(2 * 10 * DAY_TICKS, 0.3, None);
        assert!(!candidates.is_empty(), "expected at least one Planned site from expansion epochs");
        let (coord, first) = candidates[0].clone();
        assert_eq!(first.state, SiteState::Planned);

        let moved = cache.repick_planned_site(coord, first.key, 42_001, 0, &[], [0, 0]);
        assert!(moved.is_some());
        assert_ne!(moved.unwrap(), first.pos);

        // Save and reload verifies Planned/Founded sites persist in the region file.
        cache.save_dirty(&dir);
        match read_region(&dir, coord).unwrap() {
            RegionLoad::Found(r) => assert!(r.sites.iter().any(|s| s.key == first.key && s.pos == moved.unwrap())),
            other => panic!("expected saved region, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
