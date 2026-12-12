//! I1: server-side spot probe and `/foundry infest here`.

use crate::core::camp::Camp;
use crate::core::infest::spot::{self, CellProbe};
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

fn structures(camp: &Camp) -> Vec<Pos> {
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

/// The lowest corner of a standable 2x2 that holds `p`.
pub fn wide_corner(w: &SunriseWorld<'_, '_>, p: Pos, free: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    (0..=1).flat_map(|dx| (0..=1).map(move |dz| [p[0] - dx, p[1], p[2] - dz])).find(|c| {
        (0..=1).all(|x| (0..=1).all(|z| {
            let q = [c[0] + x, c[1], c[2] + z];
            free(q) && standable(w, q)
        }))
    })
}

pub fn probe(camp: &Camp, w: &SunriseWorld<'_, '_>, p: Pos) -> Option<CellProbe> {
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
        air_2: column(w, p), sturdy_floor: w.sturdy_top([p[0], p[1] - 1, p[2]]), wide_2x2: wide_corner(w, p, &|_| true).is_some(),
        sky: w.sky_over(p)?, roof_depth, block_light, temp_c: camp.temp_at(w, p)?,
        near_structure: structures(camp).iter().any(|&q| dist2(p, q) <= 30 * 30),
        sealed_1x1x2: !open_side, near_hall: camp.hall.is_some_and(|q| dist2(p, q) < 8 * 8),
    })
}

pub fn sample(camp: &Camp, w: &SunriseWorld<'_, '_>, rules: &Settings, seed: &mut u64) -> Option<Pos> {
    let anchors = structures(camp);
    if anchors.is_empty() { return None; }
    let mut chosen = None;
    let mut total = 0.0;
    let mut random = || { *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); *seed >> 32 };
    for _ in 0..64 {
        let anchor = anchors[random() as usize % anchors.len()];
        let p = [anchor[0] + (random() % 61) as i32 - 30, anchor[1] + (random() % 61) as i32 - 30, anchor[2] + (random() % 61) as i32 - 30];
        if !standable(w, p) { continue; }
        let Some(probe) = probe(camp, w, p) else { continue };
        let weight = spot::weight(&probe, rules);
        total += weight;
        if weight > 0.0 && (random() as f64 / (u32::MAX as f64 + 1.0)) < f64::from(weight / total) { chosen = Some(p); }
    }
    chosen
}

pub fn cmd_here(host: &mut dyn ServerHost, player: PlayerRef) -> Answer {
    let at = player.entity().position(&*host).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let level = player.level(&*host).ok_or_else(|| Box::new(tr!("message.foundry_settlements.where_are_you", "Where are you?")))?;
    let p = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let verdict = with_state(|state| {
        let i = crate::engine::camp_of(state, player.uuid(), Some(at))?;
        let camp = &state.camps[i];
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let w = SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities: HashMap::new(), cargo: &mut state.cargo, known: RefCell::new(&mut state.creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None };
        probe(camp, &w, p).map(|p| spot::check(&p, &Settings::of(&state.rules)).line())
    }).ok_or_else(|| Box::new(tr!("message.foundry_settlements.infest_probe_unavailable", "Spot data unavailable.")))?;
    let _ = host.commands().feedback(trx!("message.foundry_settlements.infest_here", "Spot: %s", lang::text(&verdict)), false);
    Ok(1)
}
