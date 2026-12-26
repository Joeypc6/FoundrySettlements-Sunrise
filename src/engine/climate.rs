//! TS1-temperature adapter: the climate reader (biome, rain, time of day), the heat drains the camp
//! queues (melted ice), the `/foundry temp` report and the fireplace block's part (fuel by right click).

use super::state::try_with_state;
use super::world::SunriseWorld;
use super::{DIMENSION, FAKE_UUID};
use crate::core::camp::Camp;
use crate::core::hearth::{Effect, burn};
use crate::core::heating::{fuel_line, fuel_ticks, lit_fireplaces};
use crate::core::temperature::{Climate, Dim, Source};
use crate::core::{Pos, World};
use crate::tr;
use mod_api::*;

/// The most fuel (in ticks) a fireplace holds: ten coal.
pub const MAX_FUEL: u64 = 120_000;

/// The climate at `p`: the biome's base temperature, rain there, the day's time. `None` while the
/// chunk or biome is unknown. Camps live in the overworld (see [`DIMENSION`]).
pub fn read(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Climate> {
    let biome = level.biome_at(host, p)?;
    let props = level.biome_properties(host, &biome)?;
    let raining = level.is_raining_at(host, p).unwrap_or(false);
    let clock = level.day_time(host)?.max(0) as u64;
    let season_c = crate::core::seasons::season_c(clock, super::crops::season_days(), props.temperature);
    Some(Climate { biome_t: props.temperature, frozen: props.frozen, raining, day_time: clock % 24_000, dim: Dim::Overworld, y: p[1], season_c })
}

/// The biome's id at `p` (`minecraft:plains`), for reports.
pub fn biome_id(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    level.biome_at(host, p).map(|b| b.to_string())
}

/// Turns the ice the camp let melt into air (only where the block is still a cooler).
pub fn melt(host: &mut dyn ServerHost, level: LevelRef, p: Pos) {
    let still_ice = level
        .block_state(&*host, p)
        .and_then(|s| s.block().id(&*host).map(str::to_owned))
        .and_then(|id| Source::of_block(&id))
        .is_some_and(Source::is_cooler);
    if !still_ice {
        return;
    }
    let air = host.block_states().metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok());
    if let Some(air) = air {
        let _ = level.set_block(host, p, air, BlockUpdateFlags::CLIENTS);
    }
}

/// `/foundry temp`: outdoor and room temperature at `at`, heaters and coolers in the room.
pub fn report(camp: &Camp, w: &SunriseWorld<'_, '_>, at: Pos) -> Vec<String> {
    let now = w.time();
    let (outdoor, place) = match w.climate_at(at) {
        Some(c) => {
            let host = w.host.borrow();
            let biome = biome_id(&**host, w.level, at).map_or_else(|| "?".to_owned(), |b| crate::core::short(&b).to_owned());
            (camp.outdoor_at(w, at), format!("{biome}, day {}", c.day_time))
        }
        None => (None, "no climate here".to_owned()),
    };
    let mut lines = vec![match outdoor {
        Some(o) => format!("outdoor {o:.1} C ({place})"),
        None => format!("outdoor unknown ({place})"),
    }];
    match camp.rt.rooms.room_at(at) {
        Some(room) => {
            let heaters: Vec<String> = room
                .thermal
                .sources
                .iter()
                .filter(|(_, s)| !s.is_cooler())
                .map(|(p, s)| format!("{s:?} {}", if camp.heating.is_on(*p, *s, now) { "on" } else { "off" }))
                .collect();
            let coolers = room.thermal.sources.iter().filter(|(_, s)| s.is_cooler()).count();
            let fires: Vec<String> = room.thermal.sources.iter().filter(|(_, s)| *s == Source::Fireplace).map(|(p, _)| fuel_line(camp.heating.fuel_left(*p))).collect();
            lines.push(format!(
                "your room {} ({} cells, {} sinks), heaters {} [{}], coolers {}{}",
                room.t_c.map_or_else(|| "not measured yet".to_owned(), |t| format!("{t:.1} C")),
                room.thermal.volume,
                room.thermal.sinks.len(),
                heaters.len(),
                heaters.join(", "),
                coolers,
                if fires.is_empty() { String::new() } else { format!("; {}", fires.join("; ")) },
            ));
        }
        None => lines.push("you are not in a room of the camp".to_owned()),
    }
    lines
}

/// The state half of feeding a fireplace: `Some(None)` no camp keeps it, `Some(Some(full))`; `None` when held.
pub(crate) fn fuel_core(pos: Pos, player: u128, item: &str) -> Option<Option<bool>> {
    try_with_state(|state| {
        let i = state
            .camps
            .iter()
            .position(|c| c.rt.rooms.rooms.iter().any(|r| r.thermal.sources.iter().any(|(p, _)| *p == pos)))
            .or_else(|| state.camps.iter().position(|c| c.admits(player)))?;
        let camp = &mut state.camps[i];
        if camp.heating.fuel_left(pos) >= MAX_FUEL {
            return Some(false);
        }
        camp.feed_fireplace(pos, item);
        state.dirty = true;
        Some(true)
    })
}

/// The fuel left in the fireplace at `pos`; `None` when held.
pub(crate) fn fuel_left_core(pos: Pos) -> Option<u64> {
    try_with_state(|s| s.camps.iter().map(|c| c.heating.fuel_left(pos)).max().unwrap_or(0))
}

/// The fireplace block's part: right click with fuel feeds it, an empty hand reads its fuel, and a lit one sparks.
pub struct FireplacePart {
    flame: ParticleKey,
    spark: ParticleKey,
    smoke: ParticleKey,
}

/// The fuel the fireplace block holds is in the camp's heating ledger, keyed by its position.
#[mod_api::sunrise_part]
impl BlockPart for FireplacePart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = &event.click;
        // The server decides; a client lets the click through (the server's answer follows).
        let HostSide::Server(host) = host else { return None };
        let item = click.stack.and_then(|s| s.item().id(&*host).map(str::to_owned));
        let item = item.filter(|i| fuel_ticks(i).is_some())?;
        let (pos, player) = (click.pos, click.player);
        if player == FAKE_UUID {
            // The crew's refill job: the core adds to its own ledger once this returns; here the
            // item leaves the crew's hand (state is borrowed by the tick: no state access).
            take_one(host, click.player_entity_id, click.hand);
            return Some(InteractionResult::Consume);
        }
        // Held (a click made inside a host call under the lock): let it pass, the item stays.
        let Some(result) = fuel_core(pos, player, &item) else { return Some(InteractionResult::Pass) };
        let Some(p) = host.player(player) else { return Some(InteractionResult::Pass) };
        match result {
            None => {
                let _ = p.tell(host, tr!("message.foundry_settlements.fireplace_no_camp", "No colony keeps this fireplace."));
                Some(InteractionResult::Consume)
            }
            Some(false) => {
                let _ = p.tell(host, tr!("message.foundry_settlements.fireplace_full", "The fireplace is full of fuel."));
                Some(InteractionResult::Consume)
            }
            Some(true) => {
                if !p.is_creative(&*host).unwrap_or(false) {
                    take_one(host, click.player_entity_id, click.hand);
                }
                let _ = p.tell(host, tr!("message.foundry_settlements.fireplace_fuelled", "Fireplace: %s added.", crate::core::short(&item).replace('_', " ")));
                Some(InteractionResult::SuccessServer)
            }
        }
    }

    /// An empty hand: how long the fire still burns.
    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let pos = event.click.pos;
        if event.click.player == FAKE_UUID {
            return Some(InteractionResult::Pass);
        }
        let Some(left) = fuel_left_core(pos) else { return Some(InteractionResult::Pass) };
        if let Some(p) = host.player(event.click.player) {
            let _ = p.tell(host, super::lang::lit(fuel_line(left)));
        }
        Some(InteractionResult::SuccessServer)
    }

    /// Client only, from the picked state alone: no camp state is read.
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        let facing = {
            let states = host.block_states();
            let Some(meta) = states.metadata() else { return };
            if event.state.property(&*meta, "lit").ok().flatten() != Some("true") {
                return;
            }
            let Some(facing) = event.state.property(&*meta, "facing").ok().flatten() else { return };
            facing.to_owned()
        };
        let fire = burn(&facing, &mut || event.random.next_float());
        let base = [f64::from(event.pos.x), f64::from(event.pos.y), f64::from(event.pos.z)];
        for puff in fire.puffs {
            let key = match puff.effect {
                Effect::Flame => self.flame,
                Effect::Spark => self.spark,
                Effect::Smoke => self.smoke,
            };
            let at = std::array::from_fn(|i| base[i] + puff.at[i]);
            let _ = host.add_particle(&ParticleOptions::simple(key), at, puff.velocity);
        }
        if let Some((volume, pitch)) = fire.crackle {
            let centre = base.map(|c| c + 0.5);
            let sound = SoundPlay::at("minecraft:block.campfire.crackle", SoundSource::Blocks, centre).with_volume(volume).with_pitch(pitch);
            let _ = host.play_local_sound(&sound, 0);
        }
    }
}

/// Takes one item from the entity's hand (`Hand` as clicked).
fn take_one(host: &mut dyn ServerHost, entity: i32, hand: Hand) {
    let Some(living) = u32::try_from(entity).ok().and_then(|e| host.entity(e)).and_then(|e| host.living(e)) else { return };
    let held = living.with_hand_item(&*host, hand, |v| v.project()).flatten();
    if let Some(stack) = held {
        let _ = living.set_hand_item(host, hand, stack.shrink(1));
    }
}

/// Registers the fireplace block's part.
pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key("foundry_settlements:fireplace");
    let part = FireplacePart {
        flame: r.particle_key("minecraft:small_flame"),
        spark: r.particle_key("minecraft:lava"),
        smoke: r.particle_key("minecraft:campfire_cosy_smoke"),
    };
    r.block_part(key, part);
}

/// Sets each known fireplace's `lit` to whether it has fuel (its light and front follow). Unloaded
/// ones and blocks that are no fireplace any more are left alone.
pub fn sync_lit(host: &mut dyn ServerHost, camps: &[Camp]) {
    let Some(level) = host.level(DIMENSION) else { return };
    for (p, lit) in lit_fireplaces(camps.iter().map(|c| &c.heating)) {
        let Some(state) = level.block_state(&*host, p) else { continue };
        if state.block().id(&*host) != Some("foundry_settlements:fireplace") {
            continue;
        }
        let want = if lit { "true" } else { "false" };
        let Some(next) = host.block_states().metadata().and_then(|meta| meta.with(state, "lit", want).ok()) else { continue };
        if next != state {
            let _ = level.set_block(host, p, next, BlockUpdateFlags::CLIENTS);
        }
    }
}

/// The camps' heat drains after a tick: melted ice goes to air.
pub fn drain(host: &mut dyn ServerHost, camp: &mut Camp) {
    if camp.heating.melted.is_empty() {
        return;
    }
    let Some(level) = host.level(DIMENSION) else { return };
    for p in std::mem::take(&mut camp.heating.melted) {
        melt(host, level, p);
    }
}
