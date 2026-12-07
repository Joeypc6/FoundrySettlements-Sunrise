//! MineColonies' buildings (GPL-3.0, ldtteam), converted by `tools/import_blueprints.py` into
//! `data/foundry_settlements/foundry_blueprints/<style>/<building><level>.json`, read from the mod's
//! data on first use.

use crate::core::blueprint::Blueprint;
use mod_api::*;
use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;

/// Buildings read so far, by `<style>/<building><level>`.
static CACHE: Mutex<Option<HashMap<String, Option<Blueprint>>>> = Mutex::new(None);

fn read(host: &dyn Host, path: &str) -> Option<String> {
    let id = Identifier::parse(&format!("foundry_settlements:foundry_blueprints/{path}")).ok()?;
    let mut text = String::new();
    host.open_resource(PackType::ServerData, &id).ok()??.read_to_string(&mut text).ok()?;
    Some(text)
}

/// The styles and, per style, the buildings and levels it has (`styles.json`).
pub fn styles(host: &dyn Host) -> Vec<(String, Vec<String>)> {
    let Some(text) = read(host, "styles.json") else { return Vec::new() };
    let Ok(v) = ::serde_json::from_str::<::serde_json::Value>(&text) else { return Vec::new() };
    let mut out: Vec<(String, Vec<String>)> = v["styles"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(s, b)| {
                    // Only the level lists are buildings; `authors`, `desc`, `icon`, `item`, `h1` are the style's own info.
                    (s.clone(), b.as_object().map(|b| b.iter().filter(|(_, v)| v.as_array().is_some_and(|a| a.iter().all(|l| l.is_u64()))).map(|(k, _)| k.clone()).collect()).unwrap_or_default())
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Building `building` (a work's building, see `Work::building`, `townhall` or `residence`) at `level` (1-5) in `style`, or
/// None where the style hasn't it.
pub fn building(host: &dyn Host, style: &str, building: &str, level: u8) -> Option<Blueprint> {
    let key = format!("{style}/{building}{level}");
    let mut cache = CACHE.lock().ok()?;
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(bp) = cache.get(&key) {
        return bp.clone();
    }
    // A hut is named after its building (`baker_hut_2`, `warden_hut_2`), whatever its files are called
    // (`prison2.json`); the tavern, residence and town hall are `<building>_<level>`.
    let name = match crate::core::building::canonical(building) {
        Some(id) if crate::core::building::work_of(&id).is_some() => format!("{id}_hut_{level}"),
        _ => format!("{building}_{level}"),
    };
    let bp = read(host, &format!("{key}.json")).and_then(|t| match Blueprint::from_import(&name, style, &t) {
        Ok(bp) => Some(bp),
        Err(e) => {
            log::warn!("foundry: building {key} unreadable: {e}");
            None
        }
    });
    cache.insert(key, bp.clone());
    bp
}

/// The style used where a camp's own style lacks a building.
pub const FALLBACK: &str = "medievaloak";

/// A hut of `building` (its id: a work's own or one of `core::building::EXTRA`) at `level` in `style`, or
/// in the fallback style where `style` hasn't one.
pub fn styled(host: &dyn Host, style: &str, building_id: &str, level: u8) -> Option<Blueprint> {
    building(host, style, building_id, level).or_else(|| building(host, FALLBACK, building_id, level))
}

/// `style.building<level>` (e.g. `medievaloak.build1`) as a blueprint.
pub fn named(host: &dyn Host, name: &str) -> Option<Blueprint> {
    let (style, rest) = name.split_once(['/', '.'])?; // `.` is what a command word can hold
    let split = rest.find(|c: char| c.is_ascii_digit())?;
    let (b, l) = rest.split_at(split);
    building(host, style, b, l.parse().ok()?)
}

/// Every level of the building `bp` is a level of (a hut of its work in its style, or a styled town
/// hall or residence), as its upgrades would build them: the plot a level 1 building keeps.
pub fn levels(host: &dyn Host, bp: &Blueprint) -> Vec<Blueprint> {
    let max = crate::core::blueprint::MAX_TIER;
    match (bp.workplace(), bp.style.as_deref()) {
        (Some(_), Some(style)) => {
            let id = bp.building_id().unwrap_or_default();
            (1..=max).filter_map(|l| styled(host, style, &id, l)).collect()
        }
        (Some((work, _)), None) => (1..=max).map(|l| crate::core::blueprint::hut(work, l)).collect(),
        (None, Some(style)) => {
            // `townhall_2`, `residence_1`: the same building's other levels in the same style.
            let Some((name, _)) = bp.name.rsplit_once('_') else { return Vec::new() };
            (1..=max).filter_map(|l| building(host, style, name, l).or_else(|| building(host, FALLBACK, name, l))).collect()
        }
        (None, None) => Vec::new(),
    }
}
