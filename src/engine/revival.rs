use crate::core::body::{ADVANCED_MEDICINE, Rng};
use crate::core::medicine_pack;
use crate::core::revival::{self, SERUM_ITEM};
use crate::core::Pos;
use mod_api::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static SERUM_LOOT_SEED: AtomicU64 = AtomicU64::new(0xC6BC_2796_92B5_C323);
static SERUM_ITEM_KEY: OnceLock<ItemKey> = OnceLock::new();
static MEDICINE_ITEM_KEY: OnceLock<ItemKey> = OnceLock::new();
static BURST: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = SERUM_ITEM_KEY.set(r.item_key(SERUM_ITEM));
    let _ = MEDICINE_ITEM_KEY.set(r.item_key(ADVANCED_MEDICINE));
    let _ = BURST.set(r.particle_key("minecraft:totem_of_undying"));
}

/// The burst of light and the chime over a revived body.
pub fn celebrate(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.8, f64::from(pos[2]) + 0.5];
    level.play_sound(host, "minecraft:block.bell.resonate", at, SoundSource::Neutral, 1.0, 1.4, None);
    level.play_sound(host, "minecraft:block.amethyst_block.chime", at, SoundSource::Neutral, 2.0, 1.0, None);
    if let Some(&key) = BURST.get() {
        let _ = level.send_particles(host, &ParticleOptions::simple(key), None, at, [0.3, 0.6, 0.3], 0.25, 60);
    }
}

pub fn container_loot_filled(_level: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_, '_>) {
    let context = event.context;
    if context.block.is_none() || context.entity.is_some() || !revival::DEEP_CHEST_LOOT_TABLES.contains(&context.table) {
        return;
    }
    let sequence = SERUM_LOOT_SEED.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let mut rng = Rng::new(sequence ^ time);
    let serum = super::state::try_with_state(|state| state.rules.revival_serum_loot).unwrap_or(false);
    if revival::roll_deep_chest_serum(context.table, serum, &mut rng) {
        if let Some(stack) = SERUM_ITEM_KEY.get().and_then(|&key| ItemStack::new(key, 1)) {
            let _ = event.drops.push(stack);
        }
    }
    let medicine = medicine_pack::deep_chest_medicine(context.table, &mut rng);
    if medicine > 0 {
        if let Some(stack) = MEDICINE_ITEM_KEY.get().and_then(|&key| ItemStack::new(key, medicine)) {
            let _ = event.drops.push(stack);
        }
    }
}
