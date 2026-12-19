use crate::core::mobs::WaterLife;
use crate::core::mobs::water::{WATER_LIFE_RADIUS, WaterCounts, summary};
use crate::engine::commands::{Answer, player_of};
use crate::engine::state::with_state;
use mod_api::*;

pub fn count_near(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> WaterCounts {
    let cx = f64::from(pos[0]) + 0.5;
    let cy = f64::from(pos[1]) + 0.5;
    let cz = f64::from(pos[2]) + 0.5;
    let r = WATER_LIFE_RADIUS;
    let r2 = r * r;
    let min = [cx - r, cy - r, cz - r];
    let max = [cx + r, cy + r, cz + r];
    let mut counts = WaterCounts::default();
    let _ = level.visit_entities_in(host, min, max, &mut |e: EntityRef| {
        if e.is_alive(host) == Some(true) {
            if let Some(ep) = e.position(host) {
                let d2 = (ep[0] - cx).powi(2) + (ep[1] - cy).powi(2) + (ep[2] - cz).powi(2);
                if d2 <= r2 {
                    let kind = crate::engine::kind_of(host, e);
                    if let Some(wl) = super::water_life(host, &kind) {
                        match wl {
                            WaterLife::School => counts.school += 1,
                            WaterLife::Ink => counts.ink += 1,
                            WaterLife::Helper => counts.helper += 1,
                        }
                    }
                }
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    counts
}

pub fn has_glow_squid_near(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let cx = f64::from(pos[0]) + 0.5;
    let cy = f64::from(pos[1]) + 0.5;
    let cz = f64::from(pos[2]) + 0.5;
    let r = WATER_LIFE_RADIUS;
    let r2 = r * r;
    let min = [cx - r, cy - r, cz - r];
    let max = [cx + r, cy + r, cz + r];
    let mut found = false;
    let _ = level.visit_entities_in(host, min, max, &mut |e: EntityRef| {
        if e.is_alive(host) == Some(true) && crate::engine::kind_of(host, e) == "minecraft:glow_squid" {
            if let Some(ep) = e.position(host) {
                let d2 = (ep[0] - cx).powi(2) + (ep[1] - cy).powi(2) + (ep[2] - cz).powi(2);
                if d2 <= r2 {
                    found = true;
                    return std::ops::ControlFlow::Break(());
                }
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    found
}

pub fn debug_fish(host: &mut dyn ServerHost, source: &CommandSource) -> Answer {
    let Some(level) = host.level(crate::engine::DIMENSION) else {
        return Ok(0);
    };
    let pos = player_of(source)
        .ok()
        .and_then(|p| p.body(&*host))
        .and_then(|b| b.entity().position(&*host))
        .map(|p| [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
        .unwrap_or([0, 64, 0]);
    let enabled = with_state(|s| s.rules.fisher_water_life);
    let counts = count_near(&*host, level, pos);
    let msg = summary(counts, enabled);
    let _ = host.commands().feedback(Text::literal(msg), false);
    Ok(1)
}
