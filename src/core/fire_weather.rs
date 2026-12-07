//! FIRE-F1: weather, wind and dryness (FIRE.md section 3.1). All of it is Foundry's choice: the colony sim's
//! spread does not depend on wind or temperature, and Minecraft has no wind, so Foundry keeps a daily
//! one seeded from the world day (pure, nothing saved).

use super::body::Rng;
use super::{Pos, World};

/// Rain or snow falling on a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precip {
    Rain,
    Snow,
}

impl Precip {
    /// Size a fire loses per pass under it.
    pub fn douse(self) -> f32 {
        match self {
            Precip::Rain => 0.30,
            Precip::Snow => 0.20,
        }
    }
}

/// The day's wind: strength `w` in 0..=1 and the way it blows (an index into [`DIRS`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wind {
    pub w: f32,
    pub dir: u8,
}

/// The eight ways the wind blows, as (x, z).
pub const DIRS: [[i32; 2]; 8] = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]];
/// From here on the wind carries embers three blocks downwind.
pub const STRONG: f32 = 0.7;

/// The wind of world day `day`.
pub fn wind(day: u64) -> Wind {
    let mut r = Rng::new(day.wrapping_mul(0xD1B5_4A32_D192_ED03) ^ 0xF12E);
    let w = r.f32();
    Wind { w, dir: (r.next_u64() % 8) as u8 }
}

impl Wind {
    pub const CALM: Wind = Wind { w: 0.0, dir: 0 };

    /// The cosine between the wind and a step `(dx, dz)`; 0 for a straight vertical step.
    pub fn alignment(self, dx: i32, dz: i32) -> f32 {
        let [wx, wz] = DIRS[usize::from(self.dir % 8)];
        let len = ((dx * dx + dz * dz) as f32).sqrt() * ((wx * wx + wz * wz) as f32).sqrt();
        if len == 0.0 {
            return 0.0;
        }
        (dx * wx + dz * wz) as f32 / len
    }

    /// Spark chance factor for a step: downwind `1 + w`, upwind `1 - 0.5 w`, crosswind 1.
    pub fn factor(self, dx: i32, dz: i32) -> f32 {
        let a = self.alignment(dx, dz);
        if a > 0.1 {
            1.0 + self.w
        } else if a < -0.1 {
            1.0 - 0.5 * self.w
        } else {
            1.0
        }
    }

    /// The share of sparks that jump: 20% [game], more in wind.
    pub fn jump_chance(self) -> f32 {
        0.20 + 0.15 * self.w
    }
}

/// Spark factor for the temperature where it lands (degrees C).
pub fn temp_factor(c: f32) -> f32 {
    if c < 0.0 {
        0.6
    } else if c <= 20.0 {
        1.0
    } else if c <= 35.0 {
        1.25
    } else {
        1.5
    }
}

/// Growth factor: heat above 35 C feeds the fire too.
pub fn growth_factor(c: f32) -> f32 {
    if c > 35.0 { 1.25 } else { 1.0 }
}

/// How long the ground stays damp after rain.
pub const DAMP_TICKS: u64 = 6000;

/// Spark factor for dryness: a biome without precipitation 1.5, rain within [`DAMP_TICKS`] 0.6, else 1.
pub fn dry_factor(precipitation: bool, since_rain: Option<u64>) -> f32 {
    if !precipitation {
        1.5
    } else if since_rain.is_some_and(|t| t < DAMP_TICKS) {
        0.6
    } else {
        1.0
    }
}

/// The cells beside a fuel block that weather reaches: above and the four sides.
const OUTER: [[i32; 3]; 5] = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];

/// What falls on the fire on `fuel`: rain or snow on the cell above or beside it. Fires under a roof or
/// on an inside face are not wet.
pub fn falling_on(w: &dyn World, fuel: Pos) -> Option<Precip> {
    OUTER.iter().find_map(|d| w.rain_on([fuel[0] + d[0], fuel[1] + d[1], fuel[2] + d[2]]))
}

/// Whether the fire on `fuel` stands under open sky (only there does the wind count).
pub fn in_the_open(w: &dyn World, fuel: Pos) -> bool {
    OUTER.iter().any(|d| w.open_sky([fuel[0] + d[0], fuel[1] + d[1], fuel[2] + d[2]]))
}
