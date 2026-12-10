use crate::core::body::Rng;
use crate::core::revival::{self, SERUM_ITEM};
use mod_api::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static SERUM_LOOT_SEED: AtomicU64 = AtomicU64::new(0xC6BC_2796_92B5_C323);
static SERUM_ITEM_KEY: OnceLock<ItemKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = SERUM_ITEM_KEY.set(r.item_key(SERUM_ITEM));
}

pub fn container_loot_filled(_level: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_, '_>) {
    let context = event.context;
    if context.block.is_none() || context.entity.is_some() {
        return;
    }
    let Some(enabled) = super::state::try_with_state(|state| state.rules.revival_serum_loot) else { return };
    if !enabled || !revival::DEEP_CHEST_LOOT_TABLES.contains(&context.table) {
        return;
    }
    let sequence = SERUM_LOOT_SEED.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let seed = sequence ^ time;
    if !revival::roll_deep_chest_serum(context.table, enabled, &mut Rng::new(seed)) {
        return;
    }
    let Some(key) = SERUM_ITEM_KEY.get().copied() else { return };
    let Some(stack) = ItemStack::new(key, 1) else { return };
    let _ = event.drops.push(stack);
}
