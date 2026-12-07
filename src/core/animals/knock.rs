//! Knock-outs (spec 2). A1.

use super::Settings;

/// One blow on a tameable animal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    pub health_after: f32,
    pub max: f32,
    pub blunt: bool,
    pub lethal: bool,
    pub already_down: bool,
    pub forced_death: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Hurt,
    Down,
    Die,
}

/// What the blow does; `roll` is 0..100. Filled by A1.
pub fn knock(blow: &Blow, _rules: &Settings, _roll: u32) -> Hit {
    if blow.lethal { Hit::Die } else { Hit::Hurt }
}

/// The tick an animal knocked out `now` wakes (halved on an animal bed). Filled by A1.
pub fn wake_at(now: u64, _rules: &Settings, _on_bed: bool) -> u64 {
    now
}
