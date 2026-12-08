//! The only calls into Traveler's Titles' region API (optional, `specs/integrations/travelerstitles.md`).

#[cfg(feature = "travelerstitles")]
pub use on::{clear, client_tick, invalidate, show};

#[cfg(feature = "travelerstitles")]
mod on {
    use crate::core::map::{self, Area};
    use mod_api::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use travelerstitles::api::{self, Region};

    const SOURCE: &str = "foundry_settlements";

    static AREAS: Mutex<Vec<Area>> = Mutex::new(Vec::new());
    static DIRTY: AtomicBool = AtomicBool::new(false);

    pub fn show(areas: &[Area]) {
        *AREAS.lock().unwrap_or_else(|e| e.into_inner()) = areas.to_vec();
        DIRTY.store(true, Ordering::Release);
    }

    pub fn client_tick(host: &mut dyn ClientHost) {
        if !DIRTY.swap(false, Ordering::Acquire) {
            return;
        }
        mod_api::if_installed!(host, travelerstitles, {
            let entering = host.translate("title.foundry_settlements.entering").unwrap_or_else(|| "Entering %s".to_owned());
            let areas = AREAS.lock().unwrap_or_else(|e| e.into_inner());
            let regions = map::title_regions(&areas, &entering).into_iter().map(region).collect();
            api::replace(SOURCE, regions);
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
        DIRTY.store(true, Ordering::Release);
    }

    pub fn clear() {
        AREAS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        DIRTY.store(false, Ordering::Release);
        api::clear(SOURCE);
    }
}

#[cfg(not(feature = "travelerstitles"))]
pub use off::{clear, client_tick, invalidate, show};

#[cfg(not(feature = "travelerstitles"))]
mod off {
    pub fn show(_areas: &[crate::core::map::Area]) {}
    pub fn client_tick(_host: &mut dyn mod_api::ClientHost) {}
    pub fn invalidate() {}
    pub fn clear() {}
}
