//! C-downed-colonists: when a colonist is down (lying, helpless) instead of dead. Pure: no engine type.
//!
//! A colonist goes DOWNED when consciousness falls below `DOWNED_BELOW`, when Moving is 15 % or less
//! (no working leg, a broken spine), or when
//! blood loss drags consciousness down (extreme loss always does, `body::BloodLoss`). It dies only of blood loss, a destroyed vital part, or the
//! downed death roll (`downed_roll`, theme B's `downed_fate`). Downed is derived from the body, never
//! saved.

use super::body::{Body, DOWNED_BELOW};

/// The death roll for a hit on an already-downed colonist (theme B owns the numbers).
pub use super::downed_fate::downed_roll;

/// Moving at this or less downs (the colony sim: "Moving capacity is 15% or less"); above it they stand at once.
pub const MIN_MOVING: f32 = 0.15;
/// A downed colonist stands up only above `DOWNED_BELOW + LEAVE_MARGIN` consciousness (hysteresis
/// against flicker).
pub const LEAVE_MARGIN: f32 = 0.05;
/// While the body lives, the vanilla entity keeps at least this share of its maximum health, so it
/// never reaches 0 on its own (see [`entity_health`]; the hooks clamp and cancel lethal hits).
pub const ENTITY_FLOOR: f32 = 0.1;

/// What put the colonist down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Consciousness,
    Legs,
    BloodLoss,
}

/// Whether the colonist is down, and why (the reason is meaningless when `is` is false).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Downed {
    pub is: bool,
    pub why: Why,
}

/// The reading of a body with no memory of the last reading.
pub fn status(body: &Body) -> Downed {
    status_with(body, false)
}

/// The reading with hysteresis: a colonist that `was` down stays down until consciousness is above
/// `DOWNED_BELOW + LEAVE_MARGIN` (and Moving above `MIN_MOVING`, with none).
pub fn status_with(body: &Body, was: bool) -> Downed {
    let caps = body.capacities();
    let cons = caps.consciousness;
    let cons_down = cons < if was { DOWNED_BELOW + LEAVE_MARGIN } else { DOWNED_BELOW };
    let legs_down = caps.moving <= MIN_MOVING;
    if cons_down {
        let why = if blood_is_the_cause(body) { Why::BloodLoss } else { Why::Consciousness };
        return Downed { is: true, why };
    }
    if legs_down {
        return Downed { is: true, why: Why::Legs };
    }
    Downed { is: false, why: Why::Consciousness }
}

/// Blood loss is the cause when without it the colonist would be conscious enough to be up.
fn blood_is_the_cause(body: &Body) -> bool {
    body.blood_loss().is_some() && body.consciousness_unbled() >= DOWNED_BELOW
}

/// The health the vanilla entity is told: with the engine's death hook, the body's share floored at
/// [`ENTITY_FLOOR`]; without it, the band `[0.5, 1.0]` (`0.5 + 0.5 x frac`) so no single hit under 50%
/// of the maximum can kill it. Never 0 while the body lives.
pub fn entity_health(frac: f32, max: f32, protected: bool) -> f32 {
    let frac = frac.clamp(0.0, 1.0);
    let share = if protected { frac.max(ENTITY_FLOOR) } else { 0.5 + 0.5 * frac };
    share * max
}

/// The damage a hit on a protected colonist's entity may deal: at most what leaves it 1 health, so the
/// vanilla entity never dies of one blow while the body lives (the body, not the entity, ends a colonist).
pub fn clamp_hit(damage: f32, health: f32) -> f32 {
    if !(damage > 0.0) {
        return 0.0; // zero, negative or NaN
    }
    damage.min((health - 1.0).max(0.0))
}

/// `/kill` and the void end the entity whatever its body says.
pub fn bypasses_body(damage_type: &str) -> bool {
    matches!(crate::core::short(damage_type), "generic_kill" | "out_of_world")
}

/// Whether the engine cancels the entity's death: only while the body lives (protected and not dead);
/// a body that died, or a downed roll that finished it, lets the death through.
pub fn cancel_death(protected: bool, body_dead: bool) -> bool {
    protected && !body_dead
}

#[cfg(test)]
#[path = "tests/downed_tests.rs"]
mod downed_tests;
