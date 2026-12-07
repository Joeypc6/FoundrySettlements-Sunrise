//! B3-colony-distance: how far a new colony must stand from the others, MineColonies' defaults
//! (`ColonyManager.isFarEnoughFromColonies`): minColonyDistance 8, initialColonySize 4. Read from the
//! world's rules (CFG-rules); `claims::founding` calls [`check`].

use super::claims::{Claim, chunk};
use super::rules::Rules;
use super::{Line, Pos};
use crate::line;

/// The distance in blocks under which a new colony is refused: `max(min_colony_distance,
/// initial_colony_size) << 4` (128 at the defaults).
pub fn min_blocks(rules: &Rules) -> i32 {
    rules.min_colony_distance.max(rules.initial_colony_size) << 4
}

/// 3D Euclidean distance (`BlockPosUtil.getDistance`).
pub fn dist3(a: Pos, b: Pos) -> f64 {
    let d = |i: usize| f64::from(a[i] - b[i]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// Whether `player` may start a new colony at `p` among `claims`: the distance rule (a), the claim
/// range rule (b), and the colonies-per-player cap.
pub fn check(claims: &[Claim], player: u128, p: Pos, rules: &Rules) -> Result<(), Line> {
    // (a) the closest colony's centre must be far enough (3D).
    let needed = min_blocks(rules);
    let closest = claims.iter().map(|c| (c, dist3(c.heart(), p))).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((near, d)) = closest {
        if d < f64::from(needed) {
            return Err(line!("error.foundry_settlements.colony_too_close_blocks", "too close to %s (%s blocks; at least %s needed)", near.name.clone(), d.floor() as i32, needed));
        }
    }
    // (b) the new claim must not reach another colony's claimed chunks.
    let here = chunk(p);
    if let Some(near) = claims.iter().find(|c| {
        let h = chunk(c.heart());
        let r = c.radius + rules.initial_colony_size;
        (h[0] - here[0]).abs() <= r && (h[1] - here[1]).abs() <= r
    }) {
        return Err(line!("error.foundry_settlements.claim_too_close", "too close to %s; its land would overlap", near.name.clone()));
    }
    if claims.iter().filter(|c| c.owner == player).count() >= rules.max_sites_per_owner.max(0) as usize {
        return Err(line!("error.foundry_settlements.max_sites", "you lead %s colonies already", rules.max_sites_per_owner));
    }
    Ok(())
}
