//! I1: server-side spot probe and `/foundry infest here`.

use crate::core::camp::Camp;
use crate::core::infest::spot::{self, CellProbe};
use crate::core::infest::event;
use crate::core::infest::Settings;
use crate::core::{Pos, World};
use crate::engine::commands::Answer;
use crate::engine::lang;
use crate::engine::state::with_state;
use crate::engine::world::SunriseWorld;
use crate::{tr, trx};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

fn dist2(a: Pos, b: Pos) -> i64 {
    (0..3).map(|i| { let d = i64::from(a[i]) - i64::from(b[i]); d * d }).sum()
}

pub fn structures(camp: &Camp) -> Vec<Pos> {
    camp.workplaces.iter().flat_map(|w| [w.origin, w.station]).chain(camp.rt.beds.iter().copied())
        .chain(camp.rt.stations.iter().copied()).chain(camp.rt.stockpiles.iter().copied()).collect()
}

fn column(w: &SunriseWorld<'_, '_>, p: Pos) -> bool {
    w.plain_air(p) && w.plain_air([p[0], p[1] + 1, p[2]])
}

/// A 2 high air cell on a sturdy floor.
pub fn standable(w: &SunriseWorld<'_, '_>, p: Pos) -> bool {
    column(w, p) && w.sturdy_top([p[0], p[1] - 1, p[2]])
}

pub fn probe(camp: &Camp, w: &SunriseWorld<'_, '_>, p: Pos, stands: &dyn Fn(Pos) -> bool) -> Option<CellProbe> {
    let open_side = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| column(w, [p[0] + d[0], p[1], p[2] + d[1]]));
    let mut roof_depth = 0;
    for y in 1..=24 {
        let q = [p[0], p[1] + y, p[2]];
        let state = { let host = w.host.borrow(); w.level.block_state(&**host, q)? };
        let host = w.host.borrow();
        let id = state.block().id(&**host)?;
        if spot::is_roof_block(id) || crate::engine::fire::block_in_tag(&**host, w.level, q, "minecraft:base_stone_overworld") { roof_depth += 1; }
    }
    let block_light = { let host = w.host.borrow(); w.level.brightness(&**host, LightLayer::Block, p)?.clamp(0, 15) as u8 };
    Some(CellProbe {
        air_2: column(w, p), sturdy_floor: w.sturdy_top([p[0], p[1] - 1, p[2]]), wide_2x2: event::wide_corner(p, stands).is_some(),
        sky: w.sky_over(p)?, roof_depth, block_light, temp_c: camp.temp_at(w, p)?,
        near_structure: structures(camp).iter().any(|&q| dist2(p, q) <= 30 * 30),
        sealed_1x1x2: !open_side, near_hall: camp.hall.is_some_and(|q| dist2(p, q) < 8 * 8),
    })
}

pub fn cmd_here(host: &mut dyn ServerHost, player: PlayerRef) -> Answer {
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host)).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let level = player.level(&*host).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let p = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let verdict = with_state(|state| {
        let i = crate::engine::camp_of(state, player.uuid(), Some(at))?;
        let camp = &state.camps[i];
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let w = SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities: HashMap::new(), cargo: &mut state.cargo, known: RefCell::new(&mut state.creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None };
        probe(camp, &w, p, &|q| standable(&w, q)).map(|p| spot::check(&p, &Settings::of(&state.rules)).line())
    }).ok_or_else(|| Box::new(tr!("message.foundry_settlements.infest_probe_unavailable", "Spot data unavailable.")))?;
    let _ = host.commands().feedback(trx!("message.foundry_settlements.infest_here", "Spot: %s", lang::text(&verdict)), false);
    Ok(1)
}
