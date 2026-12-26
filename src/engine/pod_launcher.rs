//! #911 adapter: a Launch Tube opens the Comms tab, where pods are loaded and sent; the smoke and sound of cargo pods.

use std::sync::OnceLock;

use mod_api::*;

use super::comms::{clicked, show};
use super::state::try_with_state;
use super::camp_of;
use crate::core::{Line, Pos};
use crate::core::pod_launcher::LAUNCH_TUBE;
use crate::core::screens::Screen;

/// What a click on a tube opens, or why not. `None`: the state is held.
pub(super) fn tube_core(player: u128, at: Option<[f64; 3]>) -> Option<Result<Screen, Line>> {
    try_with_state(|s| {
        let Some(i) = camp_of(s, player, at) else {
            return Err(crate::line!("message.foundry_settlements.no_camp", "You have no camp."));
        };
        s.camps[i].console_refusal(player).map_or_else(|| Ok(crate::core::ui::comms::screen()), Err)
    })
}

pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let Some((player, at)) = clicked(&*host, event, LAUNCH_TUBE) else { return Flow::Continue };
    let Some(answer) = tube_core(player.uuid(), at) else { return Flow::Continue };
    show(host, player, answer);
    *event.cancellation_result = InteractionResult::SuccessServer;
    Flow::Cancel
}

static SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static FLAME: OnceLock<ParticleKey> = OnceLock::new();

pub(super) fn register(r: &mut dyn Registrar) {
    let _ = SMOKE.set(r.particle_key("minecraft:campfire_cosy_smoke"));
    let _ = FLAME.set(r.particle_key("minecraft:flame"));
}

fn trail(host: &mut dyn ServerHost, level: LevelRef, at: Pos, key: Option<&ParticleKey>, height: f64, count: i32) {
    let Some(&key) = key else { return };
    let middle = [f64::from(at[0]) + 0.5, f64::from(at[1]) + height / 2.0, f64::from(at[2]) + 0.5];
    let _ = level.send_particles(host, &ParticleOptions::simple(key), None, middle, [0.15, height / 4.0, 0.15], 0.01, count);
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, at: Pos, id: &str, pitch: f32) {
    let centre = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
    level.play_sound(host, id, centre, SoundSource::Blocks, 2.0, pitch, None);
}

pub(super) fn land(host: &mut dyn ServerHost, level: LevelRef, at: Pos) {
    trail(host, level, at, SMOKE.get(), 12.0, 40);
    sound(host, level, at, "minecraft:block.anvil.land", 0.6);
}

pub(super) fn rise(host: &mut dyn ServerHost, level: LevelRef, tubes: &[Pos]) {
    for &tube in tubes {
        trail(host, level, tube, FLAME.get(), 6.0, 40);
        trail(host, level, tube, SMOKE.get(), 20.0, 60);
        sound(host, level, tube, "minecraft:entity.firework_rocket.launch", 0.6);
    }
}
