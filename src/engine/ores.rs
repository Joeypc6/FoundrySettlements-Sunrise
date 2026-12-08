//! Engine adapter for Foundry ores: data-driven worldgen biome modifier (config-toggled) and
//! `block_drops` yield scaling (40 base, scaled by colonist Mining skill + difficulty, no Fortune).

use crate::core::ores::{self, WORLDGEN_DEFS};
use mod_api::*;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

const CONFIG_FILE: &str = "foundry_settlements.toml";

/// Active colonist Mining skill during `break_with`, read by `block_drops` without locking `STATE`.
static ACTIVE_MINER_SKILL: Mutex<Option<u32>> = Mutex::new(None);
/// Snapshot of overworld difficulty id (0 peaceful, 1 easy, 2 normal, 3 hard), updated each tick.
static DIFFICULTY: AtomicU8 = AtomicU8::new(2);

pub fn set_active_mining_skill(skill: Option<u32>) {
    *ACTIVE_MINER_SKILL.lock().unwrap_or_else(|e| e.into_inner()) = skill;
}

pub fn publish_difficulty(name: Option<&str>) {
    let id = match name {
        Some("peaceful") => 0,
        Some("easy") => 1,
        Some("hard") => 3,
        _ => 2,
    };
    DIFFICULTY.store(id, Ordering::Relaxed);
}

fn read_ore_worldgen_config(cx: &RegistrationContext) -> bool {
    let Some(dir) = cx.instance_dir().and_then(InstanceDirectory::to_path_buf) else {
        return true;
    };
    let path = dir.join("config").join(CONFIG_FILE);
    match std::fs::read_to_string(path) {
        Ok(text) => ores::parse_ore_worldgen_toml(&text),
        Err(_) => true,
    }
}

/// Persists `ore_worldgen` to `config/foundry_settlements.toml` so restarts honour the toggle.
pub fn write_worldgen_config(config_dir: &Path, enabled: bool) {
    let path = config_dir.join(CONFIG_FILE);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in existing.lines() {
        let stripped = line.split('#').next().unwrap_or("").trim();
        if stripped.split_once('=').is_some_and(|(k, _)| k.trim() == "ore_worldgen") {
            lines.push(format!("ore_worldgen = {enabled}"));
            replaced = true;
        } else {
            lines.push(line.to_owned());
        }
    }
    if !replaced {
        lines.push(format!("ore_worldgen = {enabled}"));
    }
    let _ = std::fs::create_dir_all(config_dir);
    let _ = std::fs::write(path, format!("{}\n", lines.join("\n")));
}

/// Registers the overworld ore biome modifier unless disabled in `config/foundry_settlements.toml`.
pub fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    if !read_ore_worldgen_config(cx) {
        return;
    }
    let modifier = BiomeModifier {
        biomes: vec!["#minecraft:is_overworld".into()],
        operation: BiomeModifierOperation::AddFeatures {
            features: WORLDGEN_DEFS.iter().map(|w| w.placed_id.to_owned()).collect(),
            step: "underground_ores".into(),
        },
    };
    if let Err(e) = r.declare_biome_modifier("foundry_ores", modifier) {
        eprintln!("foundry_settlements: biome modifier foundry_ores refused: {e:?}");
    }
}

/// State-free drop count calculation for `block_drops` and `reentry_tests`.
pub(crate) fn drop_count_core(breaker: Option<u128>, block_id: &str) -> Option<u32> {
    let miner_skill = if breaker == Some(super::FAKE_UUID) {
        *ACTIVE_MINER_SKILL.lock().unwrap_or_else(|e| e.into_inner())
    } else {
        None
    };
    let difficulty = DIFFICULTY.load(Ordering::Relaxed);
    ores::ore_drop_count(block_id, miner_skill, difficulty)
}

/// `block_drops` hook: enforces exact 40-drop base (no Fortune) and scales by colonist Mining skill + difficulty.
/// Touches only its own lock/atomic, never `STATE`.
pub fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let Some(block_id) = level.state_block(event.state) else { return Flow::Continue };
    let Some(def) = ores::def(block_id) else { return Flow::Continue };
    let Some(want) = drop_count_core(event.breaker, block_id) else {
        return Flow::Continue;
    };

    let mut set = false;
    let mut template_drop: Option<ItemDrop> = None;
    let mut idx = 0;
    while idx < event.drops.len() {
        let Some(mut drop) = event.drops.get(idx).and_then(|d| d.to_item_drop()) else {
            idx += 1;
            continue;
        };
        let Some(item_id) = level.item_id_of(drop.stack.item()) else {
            idx += 1;
            continue;
        };
        if item_id == def.material_id {
            if !set {
                set = true;
                let first = want.min(64);
                if drop.stack.set_count(first).is_ok() {
                    template_drop = Some(drop.clone());
                    let _ = event.drops.replace(idx, drop);
                }
                idx += 1;
            } else {
                let _ = event.drops.remove(idx);
            }
        } else {
            idx += 1;
        }
    }

    if want > 64 {
        if let Some(base) = template_drop {
            let mut rem = want - 64;
            while rem > 0 {
                let chunk = rem.min(64);
                let mut extra = base.clone();
                if extra.stack.set_count(chunk).is_ok() {
                    let _ = event.drops.push(extra);
                }
                rem -= chunk;
            }
        }
    }

    Flow::Continue
}
