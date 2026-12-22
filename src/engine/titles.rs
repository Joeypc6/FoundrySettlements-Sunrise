//! The only calls into Traveler's Titles (optional, `specs/integrations/travelerstitles.md`).

#[cfg(feature = "travelerstitles")]
pub use on::{biome_allowed, clear, client_tick, invalidate, show};

#[cfg(feature = "travelerstitles")]
mod on {
    use crate::core::area_titles::{self, Departure, Walk};
    use crate::core::map::{self, Area};
    use mod_api::*;
    use std::sync::{Mutex, MutexGuard};
    use travelerstitles::api::{self, Region};

    const SOURCE: &str = "foundry_settlements";
    /// Ticks the "Leaving" region stays, long enough for Traveler's Titles to see it once.
    const LEAVING_TICKS: u32 = 5;

    struct State {
        /// None until this server's view arrived.
        areas: Option<Vec<Area>>,
        biome_titles: bool,
        dirty: bool,
        walk: Walk,
        leaving: Option<(Departure, [i32; 2], u32)>,
        departures: u32,
    }

    impl State {
        const fn new() -> State {
            State { areas: None, biome_titles: false, dirty: false, walk: Walk::new(), leaving: None, departures: 0 }
        }
    }

    static STATE: Mutex<State> = Mutex::new(State::new());

    fn state() -> MutexGuard<'static, State> {
        STATE.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn show(areas: &[Area], biome_titles: bool) {
        let mut state = state();
        state.areas = Some(areas.to_vec());
        state.biome_titles = biome_titles;
        state.dirty = true;
    }

    /// The living player's chunk in the colonies' dimension.
    fn chunk(host: &dyn ClientHost) -> Option<[i32; 2]> {
        let player = host.local_player()?;
        let h: &dyn Host = host;
        let body = player.body(h)?.entity();
        if body.is_alive(h) != Some(true) || player.dimension(h)?.to_string() != crate::engine::DIMENSION {
            return None;
        }
        let pos = body.block_position(h)?;
        Some(crate::core::claims::chunk(pos))
    }

    pub fn biome_allowed(host: &dyn ClientHost) -> bool {
        let at = chunk(host);
        let state = state();
        area_titles::biome_title_allowed(state.biome_titles, state.areas.as_deref(), at)
    }

    pub fn client_tick(host: &mut dyn ClientHost) {
        if host.is_paused() {
            return;
        }
        mod_api::if_installed!(host, travelerstitles, {
            let at = chunk(&*host);
            let mut state = state();
            let State { areas, walk, leaving, departures, dirty, .. } = &mut *state;
            if let Some(left) = walk.tick(at, areas.as_deref().unwrap_or_default())
                && let Some(at) = at
            {
                *departures = departures.wrapping_add(1);
                *leaving = Some((left, at, LEAVING_TICKS));
                *dirty = true;
            } else if let Some((_, _, ticks)) = leaving {
                *ticks -= 1;
                if *ticks == 0 {
                    *leaving = None;
                    *dirty = true;
                }
            }
            if !std::mem::take(dirty) {
                return;
            }
            let template = |key: &str, fallback: &str| host.translate(key).unwrap_or_else(|| fallback.to_owned());
            let entering = template("title.foundry_settlements.entering", "Entering %s");
            let mut regions = map::title_regions(areas.as_deref().unwrap_or_default(), &entering);
            // Last, so a colony's own region wins where they overlap.
            if let Some((left, at, _)) = leaving {
                let text = template("title.foundry_settlements.leaving", "Leaving %s");
                regions.push(area_titles::leaving_region(left, *at, *departures, &text));
            }
            api::replace(SOURCE, regions.into_iter().map(region).collect());
        });
    }

    fn region(r: map::TitleRegion) -> Region {
        let out = Region::chunks(r.id, crate::engine::DIMENSION, r.chunks, r.title).color(r.color);
        match r.subtitle {
            Some(faction) => out.subtitle(faction),
            None => out,
        }
    }

    pub fn invalidate() {
        state().dirty = true;
    }

    pub fn clear() {
        *state() = State::new();
        api::clear(SOURCE);
    }
}

#[cfg(not(feature = "travelerstitles"))]
pub use off::{clear, client_tick, invalidate, show};

#[cfg(not(feature = "travelerstitles"))]
mod off {
    pub fn show(_areas: &[crate::core::map::Area], _biome_titles: bool) {}
    pub fn client_tick(_host: &mut dyn mod_api::ClientHost) {}
    pub fn invalidate() {}
    pub fn clear() {}
}
