//! EV15: who is under a falling roof.

use crate::core::{Pos, Vec3};
use mod_api::*;
use std::ops::ControlFlow;

/// Living things in the cells from `min` to `max`, and the players of this level there, once each.
pub fn living_in(
    host: &mut dyn ServerHost,
    level: LevelRef,
    min: Pos,
    max: Pos,
) -> Vec<(u128, Vec3)> {
    let low = min.map(f64::from);
    let high = max.map(|v| f64::from(v) + 1.0);
    let mut seen = Vec::new();
    let _ = level.visit_entities_in(&*host, low, high, &mut |e| {
        if e.is_alive(&*host) == Some(true) && host.living(e).is_some() {
            if let Some(pos) = e.position(&*host) {
                seen.push((e, pos));
            }
        }
        ControlFlow::Continue(())
    });
    let mut out: Vec<(u128, Vec3)> = seen
        .into_iter()
        .filter_map(|(e, pos)| Some((e.uuid(host)?, pos)))
        .collect();
    for p in host.players().server_players() {
        if p.level(&*host) != Some(level) || p.game_mode(&*host) == Some(GameMode::Spectator) {
            continue;
        }
        let Some(pos) = p.body(&*host).and_then(|b| b.entity().position(&*host)) else {
            continue;
        };
        if !out.iter().any(|(u, _)| *u == p.uuid()) {
            out.push((p.uuid(), pos));
        }
    }
    out
}
