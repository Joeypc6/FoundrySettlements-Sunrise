//! The fireplace's hearth cavity and the client effects of its fire (pure).
//! Positions are block-local (0..1) for a fireplace facing north, then turned as the blockstate turns the model.

/// The cavity of `tools/make_fireplace.py`'s model, in model pixels, front at z = 0.
pub const CAVITY: ([f64; 3], [f64; 3]) = ([3.0, 2.0, 0.0], [13.0, 12.0, 5.0]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Flame,
    Spark,
    Smoke,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puff {
    pub effect: Effect,
    pub at: [f64; 3],
    pub velocity: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Burn {
    pub puffs: Vec<Puff>,
    /// Volume and pitch of a crackle, when this tick has one.
    pub crackle: Option<(f32, f32)>,
}

/// A block-local point of the north model, turned by the blockstate's `y` for `facing`.
pub fn turned(facing: &str, [x, y, z]: [f64; 3]) -> [f64; 3] {
    match facing {
        "east" => [1.0 - z, y, x],
        "south" => [1.0 - x, y, 1.0 - z],
        "west" => [z, y, 1.0 - x],
        _ => [x, y, z],
    }
}

/// What one random display tick of a lit fireplace shows; `roll` yields floats in 0..1.
pub fn burn(facing: &str, roll: &mut dyn FnMut() -> f32) -> Burn {
    let mut at = |lo: [f64; 3], hi: [f64; 3], roll: &mut dyn FnMut() -> f32| {
        let p: [f64; 3] = std::array::from_fn(|i| (lo[i] + (hi[i] - lo[i]) * f64::from(roll())) / 16.0);
        turned(facing, p)
    };
    let mut puffs = Vec::new();
    for _ in 0..3 {
        puffs.push(Puff { effect: Effect::Flame, at: at([5.0, 5.0, 1.5], [11.0, 7.0, 3.5], roll), velocity: [0.0, 0.002, 0.0] });
    }
    if roll() < 0.2 {
        puffs.push(Puff { effect: Effect::Spark, at: at([6.0, 5.0, 2.0], [10.0, 6.0, 3.0], roll), velocity: [0.0; 3] });
    }
    puffs.push(Puff { effect: Effect::Smoke, at: at([6.5, 16.0, 6.5], [9.5, 17.0, 9.5], roll), velocity: [0.0, 0.07, 0.0] });
    // A vanilla campfire's odds, volume and pitch.
    let crackle = (roll() < 0.1).then(|| (0.5 + roll(), roll() * 0.7 + 0.6));
    Burn { puffs, crackle }
}

#[cfg(test)]
#[path = "hearth_tests.rs"]
mod tests;
