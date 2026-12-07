//! RAIDS R4 (RAIDS 2.7): torch carriers and fire archers, via FIRE's `Camp::ignite_at` and `fire::raider::*`. R0 stub: raiders carry no fire.

use super::World;
use super::camp::Camp;

/// Every camp tick during a raid.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    super::raid_fire_units::tick(camp, w);
}
