//! The seasons: a year of four, counted from the world's own day clock, and what each does to the temperature.

use super::Line;
use super::camp::Camp;
use super::timing::MC_DAY;
use crate::line;

/// Days in one season unless the `season_days` rule says otherwise.
pub const SEASON_DAYS: u64 = 5;

/// The depth of winter in a temperate biome: at noon there even beetroot stops growing.
pub const WINTER_C: f32 = -29.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];

    /// The name event files use.
    pub fn key(self) -> &'static str {
        match self {
            Season::Spring => "spring",
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Winter => "winter",
        }
    }

    pub fn line(self) -> Line {
        match self {
            Season::Spring => line!("ui.foundry_settlements.season_spring", "Spring"),
            Season::Summer => line!("ui.foundry_settlements.season_summer", "Summer"),
            Season::Autumn => line!("ui.foundry_settlements.season_autumn", "Autumn"),
            Season::Winter => line!("ui.foundry_settlements.season_winter", "Winter"),
        }
    }
}

/// A moment of the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calendar {
    pub season: Season,
    /// The day of the season, from 0.
    pub day: u64,
    pub season_days: u64,
}

impl Calendar {
    /// `day_clock` counts the world's days in ticks and jumps when a night is slept through.
    pub fn at(day_clock: u64, season_days: u64) -> Calendar {
        let season_days = season_days.max(1);
        let day = day_clock / MC_DAY;
        Calendar {
            season: Season::ALL[(day / season_days % 4) as usize],
            day: day % season_days,
            season_days,
        }
    }

    /// For `/foundry event list`.
    pub fn report(self) -> Line {
        line!(
            "message.foundry_settlements.event_season",
            "Season: %s, day %s of %s.",
            self.season.line(),
            self.day + 1,
            self.season_days
        )
    }

    /// For the town hall.
    pub fn short(self) -> Line {
        line!(
            "ui.foundry_settlements.overview_season",
            "%s, day %s of %s",
            self.season.line(),
            self.day + 1,
            self.season_days
        )
    }
}

/// How much warmer or colder than its yearly mean a temperate biome is, without jumps between seasons.
fn curve(day_clock: u64, season_days: u64) -> f32 {
    /// Seasons since the start of spring, and degrees.
    const PTS: [(f32, f32); 8] = [
        (0.0, -10.0),
        (0.5, 0.0),
        (1.5, 10.0),
        (2.5, 0.0),
        (3.0, -10.0),
        (3.25, WINTER_C),
        (3.75, WINTER_C),
        (4.0, -10.0),
    ];
    let season = MC_DAY * season_days.max(1);
    let t = (day_clock % (season * 4)) as f32 / season as f32;
    let i = PTS.iter().skip(1).position(|p| t < p.0).unwrap_or(PTS.len() - 2);
    let ((x0, y0), (x1, y1)) = (PTS[i], PTS[i + 1]);
    y0 + (t - x0) / (x1 - x0) * (y1 - y0)
}

/// How much of the year's swing a biome feels: all of it up to temperate ones, hardly any in the hottest.
fn swing_share(biome_t: f32) -> f32 {
    (1.0 - (biome_t - 0.8) / 0.2).clamp(0.15, 1.0)
}

/// The season's share of the outdoor temperature.
pub fn season_c(day_clock: u64, season_days: u64, biome_t: f32) -> f32 {
    curve(day_clock, season_days) * swing_share(biome_t)
}

impl Camp {
    /// The season at game time `now`, by the world's day clock.
    pub fn calendar(&self, now: u64) -> Calendar {
        Calendar::at(now.saturating_add_signed(self.rt.day_ahead), self.rt.rules.season_days as u64)
    }
}
