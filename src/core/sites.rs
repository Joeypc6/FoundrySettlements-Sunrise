//! Seed faction colonies (FACTIONS-EVO 5.1, 5.2): where the structure sets put a colony or camp for a world
//! seed and which faction holds it. S1 adds `Site`, `advance` and founding on top.

use super::diplomacy::{self, Roster};
use super::evolution::{self, DAY};
use super::factions::FactionKind;
use super::fishing::mix;
use super::{Pos, short};
use serde::{Deserialize, Serialize};

pub const REGION_CHUNKS: i32 = 128;
pub const REGION_BLOCKS: i32 = REGION_CHUNKS * 16;
pub const REGION_VERSION: u32 = 1;
pub const MAX_LOOTED: usize = 32;

pub const COLONY_STYLES: [&str; 12] = [
    "medieval_birch",
    "medieval_oak",
    "medieval_spruce",
    "medieval_dark_oak",
    "asian",
    "caledonia",
    "lostmesacity",
    "desertoasis",
    "shire",
    "incan",
    "colonial",
    "warpednetherlands",
];

/// One `random_spread` structure set of `data/foundry_settlements/worldgen/structure_set`.
pub struct SeedSet {
    pub name: &'static str,
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
}

/// The seed sets; the index is `SiteKey::Seed`'s `set`.
pub const SETS: [SeedSet; 6] = [
    SeedSet { name: "empty_colony", spacing: 95, separation: 45, salt: 1_225_566_777 },
    SeedSet { name: "amazon_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "barbarian_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "desert_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "ship", spacing: 55, separation: 25, salt: 1_225_566_777 },
    // VILLAGES V6: index 5 keeps saved SiteKey::Seed values valid.
    SeedSet { name: "settlement", spacing: 50, separation: 20, salt: 1_229_911_377 },
];

pub fn is_colony_set(set: u8) -> bool {
    SETS.get(usize::from(set)).is_some_and(|s| matches!(s.name, "empty_colony" | "settlement"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SiteKey {
    Seed { set: u8, cx: i32, cz: i32 },
    Founded { epoch: u32, n: u8 },
    /// A pillager outpost a colony found, by the chunk its structure starts in.
    Outpost { cx: i32, cz: i32 },
}

impl SiteKey {
    pub fn outpost(pos: [i32; 2]) -> SiteKey {
        SiteKey::Outpost { cx: pos[0].div_euclid(16), cz: pos[1].div_euclid(16) }
    }
}

impl Default for SiteKey {
    fn default() -> Self {
        SiteKey::Seed { set: 0, cx: 0, cz: 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteState {
    #[default]
    Planned,
    Inhabited,
    Abandoned,
    Ruined,
    Claimed,
}

impl SiteState {
    pub fn as_str(self) -> &'static str {
        match self {
            SiteState::Planned => "planned",
            SiteState::Inhabited => "inhabited",
            SiteState::Abandoned => "abandoned",
            SiteState::Ruined => "ruined",
            SiteState::Claimed => "claimed",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub key: SiteKey,
    pub pos: [i32; 2],
    pub y: Option<i32>,
    pub faction: u8,
    pub state: SiteState,
    pub name: String,
    pub style: String,
    pub population: f32,
    pub wealth: f32,
    pub tier: u8,
    pub last_tick: u64,
    pub ruined_at: Option<u64>,
    pub built: u16,
    pub looted: Vec<[i32; 3]>,
    /// Growth slots below this were placed or refused by a builder that could place; 0 in older saves.
    pub rechecked: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegionState {
    pub version: u32,
    pub expanded_to: u64,
    pub sites: Vec<Site>,
    pub empty_cells: Vec<SiteKey>,
}

/// `java.util.Random`, as `LegacyRandomSource` draws.
pub struct JavaRandom(u64);

impl JavaRandom {
    const MASK: u64 = (1 << 48) - 1;

    pub fn new(seed: i64) -> JavaRandom {
        JavaRandom((seed as u64 ^ 0x5_DEEC_E66D) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    /// `nextInt(bound)` for a positive bound.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
}

/// The candidate chunk of `set` in placement cell `(rx, rz)` (vanilla `random_spread`, linear).
pub fn candidate(seed: i64, set: &SeedSet, rx: i32, rz: i32) -> [i32; 2] {
    let s = i64::from(rx)
        .wrapping_mul(341_873_128_712)
        .wrapping_add(i64::from(rz).wrapping_mul(132_897_987_541))
        .wrapping_add(seed)
        .wrapping_add(i64::from(set.salt));
    let mut random = JavaRandom::new(s);
    let limit = set.spacing - set.separation;
    let x = rx * set.spacing + random.next_int(limit);
    let z = rz * set.spacing + random.next_int(limit);
    [x, z]
}

/// The block column at the middle of a chunk: where a seed site stands.
pub fn centre(chunk: [i32; 2]) -> [i32; 2] {
    [chunk[0] * 16 + 8, chunk[1] * 16 + 8]
}

/// The candidates of every set whose centre is within `reach` blocks of `at`, nearest first.
pub fn near(seed: i64, at: Pos, reach: i32) -> Vec<SiteKey> {
    let mut out: Vec<(i64, SiteKey)> = Vec::new();
    for (i, set) in SETS.iter().enumerate() {
        let cell = |block: i32| block.div_euclid(16).div_euclid(set.spacing);
        for rz in cell(at[2] - reach - 16)..=cell(at[2] + reach + 16) {
            for rx in cell(at[0] - reach - 16)..=cell(at[0] + reach + 16) {
                let [cx, cz] = candidate(seed, set, rx, rz);
                let c = centre([cx, cz]);
                let (dx, dz) = (i64::from(c[0]) - i64::from(at[0]), i64::from(c[1]) - i64::from(at[2]));
                let d = dx * dx + dz * dz;
                if d <= i64::from(reach) * i64::from(reach) {
                    out.push((d, SiteKey::Seed { set: i as u8, cx, cz }));
                }
            }
        }
    }
    out.sort();
    out.into_iter().map(|(_, k)| k).collect()
}

/// The middle and faction of `set`'s nearest held site within `reach`; `probe` names the structure really there.
pub fn nearest_held(seed: i64, set: u8, at: Pos, reach: i32, inhabited_percent: i32, probe: impl Fn(&SeedSet, [i32; 2]) -> Option<String>) -> Option<([i32; 2], FactionKind)> {
    near(seed, at, reach).into_iter().find_map(|key| match key {
        SiteKey::Seed { set: s, cx, cz } if s == set => {
            let structure = probe(SETS.get(usize::from(s))?, [cx, cz])?;
            Some((centre([cx, cz]), owner(seed as u64, s, cx, cz, &structure, inhabited_percent)?))
        }
        _ => None,
    })
}

/// `hash(seed, set, cx, cz)`, then one stream per purpose.
fn roll(seed: u64, set: u8, cx: i32, cz: i32, stream: u64) -> u64 {
    let h = mix(mix(mix(seed ^ u64::from(set)) ^ cx as u64) ^ cz as u64);
    mix(h ^ stream)
}

/// The faction holding the seed site whose start is `structure`; None for an abandoned colony.
/// **[Foundry choice]** incan and shire colonies give the gentle tribe half the weight.
pub fn owner(seed: u64, set: u8, cx: i32, cz: i32, structure: &str, inhabited_percent: i32) -> Option<FactionKind> {
    use FactionKind::*;
    Some(match SETS.get(usize::from(set))?.name {
        "empty_colony" | "settlement" => {
            if (roll(seed, set, cx, cz, 0) % 100) as i64 >= i64::from(inhabited_percent) {
                return None;
            }
            let favoured = structure.ends_with(":incan_colony") || structure.ends_with(":shire_colony");
            let weights: [u64; 4] = if favoured { [20, 15, 15, 50] } else { [35, 25, 20, 20] };
            let mut r = roll(seed, set, cx, cz, 1) % 100;
            let mut pick = GentleTribe;
            for (kind, weight) in [CivilSettlement, CivilGuild, RoughUnion, GentleTribe].into_iter().zip(weights) {
                if r < weight {
                    pick = kind;
                    break;
                }
                r -= weight;
            }
            pick
        }
        "amazon_camp" => FierceTribe,
        "barbarian_camp" => Barbarians,
        "desert_camp" => DesertRaiders,
        "ship" => {
            if roll(seed, set, cx, cz, 2) & 1 == 0 {
                Pirates
            } else {
                Norsemen
            }
        }
        _ => return None,
    })
}

/// The site's own name, from its faction's list.
pub fn name(seed: u64, set: u8, cx: i32, cz: i32, faction: FactionKind) -> &'static str {
    faction.names()[(roll(seed, set, cx, cz, 3) % 24) as usize]
}

pub fn pure_owner(seed: u64, set: u8, cx: i32, cz: i32, inhabited_percent: i32) -> Option<FactionKind> {
    owner(seed, set, cx, cz, "", inhabited_percent)
}

pub fn region_of_block(pos: [i32; 2]) -> [i32; 2] {
    [pos[0].div_euclid(REGION_BLOCKS), pos[1].div_euclid(REGION_BLOCKS)]
}

pub fn region_of_chunk(chunk: [i32; 2]) -> [i32; 2] {
    [chunk[0].div_euclid(REGION_CHUNKS), chunk[1].div_euclid(REGION_CHUNKS)]
}

pub fn candidates_in_chunk_box(seed: i64, min_chunk: [i32; 2], max_chunk: [i32; 2]) -> Vec<SiteKey> {
    let mut out = Vec::new();
    for (i, set) in SETS.iter().enumerate() {
        let min_rx = min_chunk[0].div_euclid(set.spacing);
        let max_rx = max_chunk[0].div_euclid(set.spacing);
        let min_rz = min_chunk[1].div_euclid(set.spacing);
        let max_rz = max_chunk[1].div_euclid(set.spacing);
        for rz in min_rz..=max_rz {
            for rx in min_rx..=max_rx {
                let [cx, cz] = candidate(seed, set, rx, rz);
                if cx >= min_chunk[0] && cx <= max_chunk[0] && cz >= min_chunk[1] && cz <= max_chunk[1] {
                    out.push(SiteKey::Seed { set: i as u8, cx, cz });
                }
            }
        }
    }
    out
}

pub fn region_candidates(seed: i64, region: [i32; 2]) -> Vec<SiteKey> {
    let min_chunk = [region[0] * REGION_CHUNKS, region[1] * REGION_CHUNKS];
    let max_chunk = [min_chunk[0] + REGION_CHUNKS - 1, min_chunk[1] + REGION_CHUNKS - 1];
    candidates_in_chunk_box(seed, min_chunk, max_chunk)
}

pub fn is_colony_faction(kind: FactionKind) -> bool {
    matches!(kind, FactionKind::CivilSettlement | FactionKind::CivilGuild | FactionKind::RoughUnion | FactionKind::GentleTribe)
}

pub fn faction_tier(faction: u8, evo: f64) -> u8 {
    let world_tier = evolution::tier(evo);
    FactionKind::from_id(faction).map_or(world_tier, |k| k.tech_tier(world_tier))
}

pub fn capacity(colony: bool, tier: u8) -> f32 {
    if colony {
        12.0 + 4.0 * f32::from(tier)
    } else {
        8.0 + 3.0 * f32::from(tier)
    }
}

pub fn style_of_structure(structure: &str) -> String {
    let s = short(structure);
    s.strip_suffix("_colony").unwrap_or(s).to_owned()
}

pub fn default_style(kind: FactionKind, roll: u64) -> &'static str {
    match kind {
        FactionKind::CivilSettlement | FactionKind::CivilGuild | FactionKind::RoughUnion => COLONY_STYLES[(roll % COLONY_STYLES.len() as u64) as usize],
        FactionKind::GentleTribe => {
            if roll & 1 == 0 {
                "incan"
            } else {
                "shire"
            }
        }
        FactionKind::FierceTribe => "amazon_camp",
        FactionKind::Barbarians => "barbarian_camp",
        FactionKind::DesertRaiders => "desert_camp",
        FactionKind::Pirates | FactionKind::Norsemen => "ship",
        // Never generated or founded (`settles_overworld`); the structures they belong to.
        FactionKind::Piglins => "bastion_remnant",
        FactionKind::Illagers => "pillager_outpost",
        FactionKind::Clockwork => "abandoned",
    }
}

impl Site {
    pub fn new_seed(seed: u64, set: u8, cx: i32, cz: i32, structure: &str, inhabited_percent: i32) -> Site {
        let key = SiteKey::Seed { set, cx, cz };
        let pos = centre([cx, cz]);
        let style = style_of_structure(structure);
        match owner(seed, set, cx, cz, structure, inhabited_percent) {
            Some(kind) => Site {
                key,
                pos,
                y: None,
                faction: kind.slot(),
                state: SiteState::Inhabited,
                name: name(seed, set, cx, cz, kind).to_owned(),
                style,
                population: 0.6 * capacity(is_colony_set(set), 0),
                wealth: 0.0,
                tier: 0,
                last_tick: 0,
                ruined_at: None,
                built: 0,
                looted: Vec::new(),
                rechecked: 0,
            },
            None => Site {
                key,
                pos,
                y: None,
                faction: 0,
                state: SiteState::Abandoned,
                name: String::new(),
                style,
                population: 0.0,
                wealth: 0.0,
                tier: 0,
                last_tick: 0,
                ruined_at: None,
                built: 0,
                looted: Vec::new(),
                rechecked: 0,
            },
        }
    }

    pub fn is_colony(&self) -> bool {
        match self.key {
            SiteKey::Seed { set, .. } => is_colony_set(set),
            SiteKey::Founded { .. } => FactionKind::from_id(self.faction).is_some_and(is_colony_faction),
            SiteKey::Outpost { .. } => false,
        }
    }

    pub fn is_outpost(&self) -> bool {
        matches!(self.key, SiteKey::Outpost { .. })
    }

    pub fn is_active_life(&self) -> bool {
        matches!(self.state, SiteState::Inhabited | SiteState::Planned)
    }

    pub fn record_looted(&mut self, pos: [i32; 3]) -> bool {
        if self.looted.contains(&pos) {
            return false;
        }
        if self.looted.len() >= MAX_LOOTED {
            self.looted.remove(0);
        }
        self.looted.push(pos);
        true
    }

    pub fn ruin(&mut self, now: u64) {
        self.state = SiteState::Ruined;
        self.ruined_at = Some(now);
        self.population = 0.0;
        self.last_tick = self.last_tick.max(now);
    }
}

impl RegionState {
    pub fn new() -> RegionState {
        RegionState { version: REGION_VERSION, expanded_to: 0, sites: Vec::new(), empty_cells: Vec::new() }
    }

    /// The one site of the outpost at `pos`, added when new and ruined once `destroyed_at` is given; true on a change.
    pub fn outpost(&mut self, pos: [i32; 2], destroyed_at: Option<u64>) -> (Site, bool) {
        let key = SiteKey::outpost(pos);
        let mut changed = false;
        let i = match self.sites.iter().position(|s| s.key == key) {
            Some(i) => i,
            None => {
                let (cx, cz) = (pos[0].div_euclid(16), pos[1].div_euclid(16));
                let kind = FactionKind::Illagers;
                self.sites.push(Site {
                    key,
                    pos,
                    faction: kind.slot(),
                    state: SiteState::Inhabited,
                    name: name(0, u8::MAX, cx, cz, kind).to_owned(),
                    style: default_style(kind, 0).to_owned(),
                    ..Site::default()
                });
                changed = true;
                self.sites.len() - 1
            }
        };
        let site = &mut self.sites[i];
        if let Some(at) = destroyed_at.filter(|_| site.state != SiteState::Ruined) {
            site.ruin(at);
            changed = true;
        }
        (site.clone(), changed)
    }

    pub fn has_key(&self, key: SiteKey) -> bool {
        self.sites.iter().any(|s| s.key == key) || self.empty_cells.contains(&key)
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("region state always serializes")
    }

    pub fn decode(text: &str) -> Result<RegionState, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn advance_all(&mut self, now: u64, evo: f64, roster: Option<&Roster>) {
        for site in &mut self.sites {
            match roster {
                Some(r) => advance_with_roster(site, now, evo, r),
                None => advance(site, now, evo),
            }
        }
    }
}

pub fn advance(site: &mut Site, now: u64, evo: f64) {
    advance_rate(site, now, evo, 1.0);
}

pub fn advance_with_roster(site: &mut Site, now: u64, evo: f64, roster: &Roster) {
    let mult = roster.get(site.faction).map_or(1.0, |row| f64::from(diplomacy::growth_factor(&row.beliefs)));
    advance_rate(site, now, evo, mult);
}

pub fn advance_rate(site: &mut Site, now: u64, evo: f64, growth_mult: f64) {
    if !site.is_active_life() {
        site.last_tick = site.last_tick.max(now);
        return;
    }
    site.tier = site.tier.max(faction_tier(site.faction, evo));
    if now <= site.last_tick {
        return;
    }
    let dt = now - site.last_tick;
    site.last_tick = now;
    let d = (dt as f64) / (DAY as f64);
    let k = f64::from(capacity(site.is_colony(), site.tier));
    let rp = 0.05 * growth_mult.max(0.0);
    let rw = 0.03;
    let p0 = f64::from(site.population);
    let w0 = f64::from(site.wealth);
    let ep = (-rp * d).exp();
    let ew = (-rw * d).exp();
    let p1 = k - (k - p0) * ep;
    let m = f64::from(50 + 25 * u32::from(site.tier));
    let mk = m * k;
    // Coupled linear ODE solution keeps wealth composable when an interval is split while population grows.
    let coupling = if (rw - rp).abs() < 1e-12 {
        m * (k - p0) * rw * d * ew
    } else {
        m * (k - p0) * (rw / (rw - rp)) * (ep - ew)
    };
    let w1 = mk + (w0 - mk) * ew - coupling;
    site.population = p1.max(0.0) as f32;
    site.wealth = w1.max(0.0) as f32;
}

#[cfg(test)]
#[path = "tests/sites_tests.rs"]
mod sites_tests;
