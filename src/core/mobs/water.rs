#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterCounts {
    pub school: usize,
    pub ink: usize,
    pub helper: usize,
}

pub fn bite_multiplier(_counts: WaterCounts, _enabled: bool) -> f32 {
    1.0
}

pub fn ink_chance(_counts: WaterCounts, _enabled: bool) -> f32 {
    0.0
}
