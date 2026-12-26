use crate::core::Pos;
use mod_api::*;
use std::sync::OnceLock;

static BLIGHT: OnceLock<ParticleKey> = OnceLock::new();
static SKYFALL: OnceLock<ParticleKey> = OnceLock::new();

pub(super) fn register(r: &mut dyn Registrar) {
    let _ = BLIGHT.set(r.particle_key("minecraft:witch"));
    let _ = SKYFALL.set(r.particle_key("minecraft:large_smoke"));
}

pub(super) fn blight(host: &mut dyn ServerHost, level: LevelRef, at: Pos) {
    let Some(&key) = BLIGHT.get() else { return };
    let above = [
        f64::from(at[0]) + 0.5,
        f64::from(at[1]) + 0.6,
        f64::from(at[2]) + 0.5,
    ];
    let _ = level.send_particles(
        host,
        &ParticleOptions::simple(key),
        None,
        above,
        [0.25, 0.2, 0.25],
        0.0,
        5,
    );
}

/// A column of smoke down to where raiders will land.
pub(super) fn skyfall(host: &mut dyn ServerHost, level: LevelRef, at: Pos) {
    let Some(&key) = SKYFALL.get() else { return };
    let middle = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 8.0, f64::from(at[2]) + 0.5];
    let _ = level.send_particles(host, &ParticleOptions::simple(key), None, middle, [0.3, 5.0, 0.3], 0.02, 30);
}

/// The falling barrel is only the sight of it: it drops no item and the crate is filled once it is down.
pub(super) fn falling_crate(host: &mut dyn ServerHost, level: LevelRef, from: Pos) {
    let state = {
        let states = host.block_states();
        states
            .metadata()
            .and_then(|meta| meta.default_state(meta.key("minecraft:barrel")?).ok())
    };
    let Some(state) = state else { return };
    let mut falling = Falling::default();
    falling.drop_item = false;
    let bottom = [
        f64::from(from[0]) + 0.5,
        f64::from(from[1]),
        f64::from(from[2]) + 0.5,
    ];
    if level
        .spawn_falling_block(host, state, bottom, [0.0; 3], falling)
        .is_err()
    {
        log::warn!("foundry: no falling crate at {from:?}");
    }
}
