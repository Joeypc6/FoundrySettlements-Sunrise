pub const WATER_LIFE_RADIUS: f64 = 12.0;
pub const SCHOOL_MIN: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterCounts {
    pub school: usize,
    pub ink: usize,
    pub helper: usize,
}

pub fn bite_multiplier(counts: WaterCounts, enabled: bool) -> f32 {
    if !enabled {
        return 1.0;
    }
    let school = if counts.school >= SCHOOL_MIN {
        1.25
    } else if counts.school == 0 {
        0.8
    } else {
        1.0
    };
    let helper = if counts.helper > 0 { 1.25 } else { 1.0 };
    school * helper
}

pub fn ink_chance(counts: WaterCounts, enabled: bool) -> f32 {
    if !enabled || counts.ink == 0 {
        return 0.0;
    }
    0.1
}

pub fn luck_bonus(counts: WaterCounts, enabled: bool) -> f32 {
    if enabled && counts.helper > 0 { 1.0 } else { 0.0 }
}

pub fn summary(counts: WaterCounts, enabled: bool) -> String {
    let mut parts: Vec<&'static str> = Vec::new();
    if !enabled {
        parts.push("off");
    } else {
        if counts.school >= SCHOOL_MIN {
            parts.push("school");
        }
        if counts.ink > 0 {
            parts.push("ink");
        }
        if counts.helper > 0 {
            parts.push("helper");
        }
    }
    let mult = bite_multiplier(counts, enabled);
    let hundredths = (mult * 100.0).round() as i32;
    let mult_str = if hundredths % 10 == 0 {
        format!("bite x{:.1}", mult)
    } else {
        format!("bite x{:.2}", mult)
    };
    if parts.is_empty() {
        mult_str
    } else {
        format!("{}, {}", parts.join(", "), mult_str)
    }
}
