//! Seed faction colonies (FACTIONS-EVO 5.1, 5.2): where the structure sets put a colony or camp for a world
//! seed and which faction holds it. S1 adds `Site`, `advance` and founding on top.

use super::Pos;
use super::factions::FactionKind;
use super::fishing::mix;
use serde::{Deserialize, Serialize};

/// One `random_spread` structure set of `data/foundry_settlements/worldgen/structure_set`.
pub struct SeedSet {
    pub name: &'static str,
    pub spacing: i32,
    pub separation: i32,
    pub salt: i32,
}

/// The seed sets; the index is `SiteKey::Seed`'s `set`.
pub const SETS: [SeedSet; 5] = [
    SeedSet { name: "empty_colony", spacing: 95, separation: 45, salt: 1_225_566_777 },
    SeedSet { name: "amazon_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "barbarian_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "desert_camp", spacing: 55, separation: 25, salt: 1_223_366_777 },
    SeedSet { name: "ship", spacing: 55, separation: 25, salt: 1_225_566_777 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SiteKey {
    Seed { set: u8, cx: i32, cz: i32 },
    Founded { epoch: u32, n: u8 },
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
        "empty_colony" => {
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

#[cfg(test)]
#[path = "tests/sites_tests.rs"]
mod sites_tests;
