//! Roads (#240): which speed and path-cost factors a road block gives.

use super::rules::Rules;

pub const TAG: &str = "foundry_settlements:road";
pub const DATA_MAP: &str = "foundry_settlements:road";
/// Cheapest a road step may cost against open ground: detours up to about 1.5x stay worth it, and the path heuristic scales by this.
pub const MIN_PATH_COST: f32 = 0.65;

/// A road block's own factors from the data map; absent ones follow the rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct RoadData {
    pub speed_percent: Option<i32>,
    pub path_cost_percent: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub preference: bool,
    pub speed_percent: i32,
    pub players: bool,
}

impl Settings {
    pub fn of(rules: &Rules) -> Settings {
        Settings { preference: rules.road_preference, speed_percent: rules.road_speed_percent, players: rules.road_speed_players }
    }

    fn percent(self, data: RoadData) -> i32 {
        data.speed_percent.unwrap_or(self.speed_percent).clamp(100, 300)
    }

    /// The `AddMultipliedTotal` amount for someone standing on this road.
    pub fn speed_bonus(self, data: RoadData) -> f64 {
        f64::from(self.percent(data) - 100) / 100.0
    }

    /// What a step onto this road costs, open ground being 1.
    pub fn path_cost(self, data: RoadData) -> f32 {
        let cost = data.path_cost_percent.map_or_else(|| 100.0 / self.percent(data) as f32, |p| p as f32 / 100.0);
        cost.clamp(MIN_PATH_COST, 1.0)
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&Rules::default())
    }
}

#[cfg(test)]
#[path = "roads_tests.rs"]
mod tests;
