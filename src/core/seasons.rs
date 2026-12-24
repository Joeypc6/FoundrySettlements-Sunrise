//! The colony calendar: the 60-day trade year as four 15-day seasons, counted from the world's first day.

use super::Line;
use super::traders::{DAY, YEAR_DAYS};
use crate::line;

pub const SEASON_DAYS: u64 = YEAR_DAYS / 4;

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

    pub fn of(now: u64) -> Season {
        Season::ALL[(now / DAY / SEASON_DAYS % 4) as usize]
    }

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

/// The season and its day, for `/foundry event list`.
pub fn report(now: u64) -> Line {
    line!(
        "message.foundry_settlements.event_season",
        "Season: %s, day %s of %s.",
        Season::of(now).line(),
        now / DAY % SEASON_DAYS + 1,
        SEASON_DAYS
    )
}
