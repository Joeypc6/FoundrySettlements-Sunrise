//! W1-abandoned: claiming abandoned world-gen colonies (deterministic name and story per position
//! and biome tag) and optional abandonment by inactivity (off by default, `abandon_after_hours = 0`).

use super::camp::Camp;
use super::claims::Claim;
use super::colony_distance::{self, dist3};
use super::permissions::Rank;
use super::rules::Rules;
use super::{Line, Pos};
use crate::line;
use serde::Deserialize;
use std::sync::OnceLock;

/// The owner display name written when a colony is abandoned.
pub const ABANDONED_OWNER_NAME: &str = "[abandoned]";
/// Ticks in one away hour (`TICKS_HOUR` = 72 000 ticks = 1 real hour at 20 TPS).
pub const TICKS_PER_HOUR: u32 = 72_000;
/// Distance in blocks from the town hall within which an online manager counts as in range.
pub const MANAGER_RANGE: f64 = 128.0;

const STORIES_JSON: &str = include_str!("../../data/foundry_settlements/colony/stories.json");

#[derive(Clone, Debug, Deserialize)]
pub struct StoryGroup {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub biome_tags: Vec<String>,
    pub strings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Stories {
    pub entries: Vec<StoryGroup>,
}

/// The embedded names and stories table (`data/foundry_settlements/colony/stories.json`).
pub fn stories() -> &'static Stories {
    static TABLE: OnceLock<Stories> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(STORIES_JSON).expect("stories.json is valid JSON"))
}

pub fn known_biome_tags() -> Vec<&'static str> {
    let mut tags = Vec::new();
    for g in &stories().entries {
        for t in &g.biome_tags {
            if !tags.iter().any(|existing: &&str| existing.eq_ignore_ascii_case(t)) {
                tags.push(t.as_str());
            }
        }
    }
    tags
}

/// Deterministic 64-bit seed from a block position so every player sees the same name and story.
pub fn pos_seed(pos: Pos) -> u64 {
    let x = (pos[0] as i64 as u64) & 0x3FF_FFFF;
    let z = (pos[2] as i64 as u64) & 0x3FF_FFFF;
    let y = (pos[1] as i64 as u64) & 0xFFF;
    let packed = (x << 38) | (z << 12) | y;
    mix64(packed ^ 0xA076_1D64_78BD_642F)
}

fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Picks an entry of `kind` ("abandoned_name", "abandoned", "camp", "ship"): the first group whose
/// `biome_tags` intersects `biome_tags`, else the untagged default group. Deterministic for `seed`.
pub fn pick_story(stories: &Stories, kind: &str, biome_tags: &[&str], seed: u64) -> Option<String> {
    let matched = if !biome_tags.is_empty() {
        stories.entries.iter().find(|g| {
            g.kind == kind
                && !g.biome_tags.is_empty()
                && !g.strings.is_empty()
                && g.biome_tags.iter().any(|t| biome_tags.iter().any(|b| t.eq_ignore_ascii_case(b)))
        })
    } else {
        None
    };
    let group = matched.or_else(|| {
        stories
            .entries
            .iter()
            .find(|g| g.kind == kind && g.biome_tags.is_empty() && !g.strings.is_empty())
    })?;
    let idx = (mix64(seed) as usize) % group.strings.len();
    Some(group.strings[idx].clone())
}

/// Picks the colony name and story translation key shown on the Reactivate window at `pos`.
/// When taking over a fully abandoned colony, `existing_name` is preserved.
pub fn reactivate_proposal(pos: Pos, biome_tags: &[&str], existing_name: Option<&str>) -> (String, String) {
    let table = stories();
    let seed = pos_seed(pos);
    let name = match existing_name {
        Some(n) if !n.is_empty() => n.to_owned(),
        _ => pick_story(table, "abandoned_name", biome_tags, seed).unwrap_or_else(|| "Oakstead".to_owned()),
    };
    let story = pick_story(table, "abandoned", biome_tags, seed ^ 0x9E37_79B9_7F4A_7C15)
        .unwrap_or_else(|| "story.foundry_settlements.abandoned_1".to_owned());
    (name, story)
}

/// Whether `camp` has been abandoned (owner replaced by `[abandoned]`).
pub fn is_abandoned(camp: &Camp) -> bool {
    camp.owner_name == ABANDONED_OWNER_NAME
}

/// Whether `camp` is fully abandoned: abandoned AND no Officers remain.
pub fn is_fully(camp: &Camp) -> bool {
    is_abandoned(camp) && !camp.permissions.players.iter().any(|(_, r)| *r == Rank::Officer)
}

/// Whether any online manager (owner, or an Officer) is inside the claim or within 128 blocks of
/// the town hall (or camp centre).
pub fn manager_in_range(camp: &Camp, online: &[(u128, Pos)]) -> bool {
    let claim = Claim::of(camp);
    let heart = claim.heart();
    online.iter().any(|&(uuid, pos)| {
        let is_mgr = if is_abandoned(camp) {
            camp.permissions.rank_of(uuid, camp.owner) == Rank::Officer
        } else {
            camp.is_manager(uuid)
        };
        is_mgr && (claim.holds(pos) || dist3(heart, pos) <= MANAGER_RANGE)
    })
}

/// Generates a non-zero synthetic owner UUID distinct from `old_owner` when abandoning a camp.
fn abandoned_uuid(camp: &Camp) -> u128 {
    let mut hi = mix64((camp.owner >> 64) as u64 ^ pos_seed(camp.center));
    let mut lo = mix64(camp.owner as u64 ^ u64::from(camp.away_hours) ^ (camp.name.len() as u64));
    let mut out = (u128::from(hi) << 64) | u128::from(lo);
    while out == 0 || out == camp.owner {
        hi = mix64(hi);
        lo = mix64(lo);
        out = (u128::from(hi) << 64) | u128::from(lo);
    }
    out
}

/// Abandons `camp`: replaces owner with a synthetic abandoned UUID, sets `owner_name` to
/// `"[abandoned]"`, optionally clears Officers, and updates `fully_abandoned`.
/// Both the inactivity timer and `/foundry abandon` call this function.
pub fn abandon(camp: &mut Camp, clear_officers: bool) -> Line {
    camp.owner = abandoned_uuid(camp);
    camp.owner_name = ABANDONED_OWNER_NAME.to_owned();
    if clear_officers {
        camp.permissions.players.retain(|(_, r)| *r != Rank::Officer);
    }
    camp.fully_abandoned = is_fully(camp);
    if camp.away_hours > 0 {
        line!(
            "message.foundry_settlements.colony_abandoned",
            "%s was abandoned after %s hours.",
            &camp.name,
            camp.away_hours
        )
    } else {
        line!(
            "message.foundry_settlements.colony_abandoned_now",
            "%s has been abandoned.",
            &camp.name
        )
    }
}

/// Advances the inactivity timer by `dt` ticks (or resets it to 0 when a manager is in range).
/// When `abandon_after_hours > 0` and `away_hours` reaches the threshold, abandons the camp and
/// returns the announcement line.
pub fn tick_away(camp: &mut Camp, managers_in_range: bool, dt: u32) -> Option<Line> {
    if managers_in_range {
        camp.away_ticks = 0;
        camp.away_hours = 0;
        return None;
    }
    let total = u64::from(camp.away_ticks) + u64::from(dt);
    let gained = (total / u64::from(TICKS_PER_HOUR)) as u32;
    camp.away_ticks = (total % u64::from(TICKS_PER_HOUR)) as u32;
    camp.away_hours = camp.away_hours.saturating_add(gained);

    let threshold = camp.rt.rules.abandon_after_hours;
    if threshold > 0 && !is_abandoned(camp) && camp.away_hours >= threshold as u32 {
        return Some(abandon(camp, camp.rt.rules.abandon_clear_officers));
    }
    None
}

/// Transfers a fully abandoned colony (`camps[idx]`) to `player`, preserving its name, huts,
/// colonists and state. Enforces founding checks against all other colonies and `max_sites_per_owner`.
pub fn takeover(camps: &mut [Camp], idx: usize, player: u128, player_name: &str, rules: &Rules) -> Result<Line, Line> {
    if idx >= camps.len() || !camps[idx].fully_abandoned {
        return Err(line!(
            "message.foundry_settlements.takeover_not_abandoned",
            "This colony is not fully abandoned."
        ));
    }
    let heart = Claim::of(&camps[idx]).heart();
    let others: Vec<Claim> = camps
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != idx)
        .map(|(_, c)| Claim::of(c))
        .collect();
    colony_distance::check(&others, player, heart, rules)?;

    let camp = &mut camps[idx];
    camp.owner = player;
    camp.owner_name = player_name.to_owned();
    camp.fully_abandoned = false;
    camp.away_hours = 0;
    camp.away_ticks = 0;
    camp.permissions.players.retain(|(p, _)| *p != player);
    Ok(line!(
        "message.foundry_settlements.colony_taken_over",
        "You took over %s.",
        &camp.name
    ))
}
