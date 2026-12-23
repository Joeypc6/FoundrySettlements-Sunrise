//! Narrator styles (#466): the per-world pacing curve and category weights of random events.

use super::event_registry::EventCategory;
use super::recreation::roll;
use super::traders::DAY;

pub const CHOICES: &[&str] = &["steady", "rising", "chaotic"];
/// Quiet time after a big threat until rising drama reaches full tension.
pub const BUILD_UP: u64 = 8 * DAY;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NarratorStyle {
    #[default]
    Steady,
    Rising,
    Chaotic,
}

impl NarratorStyle {
    pub fn parse(s: &str) -> Option<NarratorStyle> {
        match s.trim().to_ascii_lowercase().as_str() {
            "steady" => Some(NarratorStyle::Steady),
            "rising" => Some(NarratorStyle::Rising),
            "chaotic" => Some(NarratorStyle::Chaotic),
            _ => None,
        }
    }

    /// Ticks between two events before the difficulty scale.
    pub fn base_delay(self, seed: u64, last_big_threat_at: Option<u64>, now: u64) -> u64 {
        match self {
            NarratorStyle::Steady => 2 * DAY,
            NarratorStyle::Rising => {
                let t = tension(last_big_threat_at, now);
                ((2.5 - 1.25 * t) * DAY as f64).round() as u64
            }
            NarratorStyle::Chaotic => DAY / 2 + roll(seed ^ 0xE7) % (3 * DAY + 1),
        }
    }

    pub fn category_weight(
        self,
        category: EventCategory,
        last_big_threat_at: Option<u64>,
        now: u64,
    ) -> f64 {
        use EventCategory::{Good, Neutral, ThreatBig, ThreatSmall, Weather};
        match self {
            NarratorStyle::Steady => 1.0,
            NarratorStyle::Rising => {
                let t = tension(last_big_threat_at, now);
                match category {
                    ThreatBig => 0.25 + 1.75 * t,
                    ThreatSmall => 0.5 + t,
                    Good => 1.5 - t,
                    Neutral | Weather => 1.0,
                }
            }
            NarratorStyle::Chaotic => match category {
                ThreatBig | ThreatSmall => 1.25,
                Neutral => 0.75,
                Good | Weather => 1.0,
            },
        }
    }
}

/// 0 right after a big threat, 1 once `BUILD_UP` has passed; a new world counts from tick 0.
pub fn tension(last_big_threat_at: Option<u64>, now: u64) -> f64 {
    let quiet = now.saturating_sub(last_big_threat_at.unwrap_or(0));
    quiet.min(BUILD_UP) as f64 / BUILD_UP as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::event_registry::{EventDef, EventDifficulty, EventRegistry, EventSettings, next_event_delay, pick_weighted};
    use crate::core::rules::Rules;
    use EventCategory::{Good, Neutral, ThreatBig, ThreatSmall, Weather};

    #[test]
    fn steady_spaces_events_evenly() {
        for seed in 0..50 {
            assert_eq!(
                NarratorStyle::Steady.base_delay(seed, None, seed * DAY),
                2 * DAY
            );
        }
    }

    #[test]
    fn rising_builds_towards_big_threats_and_resets() {
        let style = NarratorStyle::Rising;
        let at = |days: u64| {
            let now = 100 * DAY + days * DAY;
            let last = Some(100 * DAY);
            (
                style.category_weight(ThreatBig, last, now),
                style.category_weight(Good, last, now),
                style.base_delay(0, last, now),
            )
        };
        assert_eq!(at(0), (0.25, 1.5, DAY * 5 / 2));
        assert_eq!(at(8), (2.0, 0.5, DAY * 5 / 4));
        assert_eq!(at(20), at(8));
        for day in 0..8 {
            let (a, b) = (at(day), at(day + 1));
            assert!(a.0 < b.0 && a.1 > b.1 && a.2 > b.2);
        }
    }

    #[test]
    fn chaotic_gaps_are_random_within_bounds() {
        let gaps: Vec<u64> = (0..200)
            .map(|s| NarratorStyle::Chaotic.base_delay(s, None, 0))
            .collect();
        assert!(gaps.iter().all(|g| (DAY / 2..=DAY * 7 / 2).contains(g)));
        assert!(gaps.iter().any(|g| *g < DAY) && gaps.iter().any(|g| *g > 3 * DAY));
    }

    #[test]
    fn styles_draw_the_categories_in_different_shares() {
        let registry = EventRegistry::shipped();
        let template = registry.get("war_machine").unwrap();
        let categories = [ThreatBig, ThreatSmall, Good, Neutral, Weather];
        let defs: Vec<EventDef> = categories
            .iter()
            .map(|&category| EventDef { category, weight: 1.0, ..template.clone() })
            .collect();
        let candidates: Vec<&EventDef> = defs.iter().collect();
        let shares = |narrator, now| {
            let settings = EventSettings { enabled: true, difficulty: EventDifficulty::Normal, min_gap_days: 0, narrator };
            let mut drawn = [0.0; 5];
            for seed in 0..20_000 {
                let def = pick_weighted(&candidates, 1e9, Some(0), now, settings, seed).unwrap();
                drawn[categories.iter().position(|&c| c == def.category).unwrap()] += 1.0 / 20_000.0;
            }
            drawn
        };
        let near = |got: [f64; 5], weights: [f64; 5]| {
            let total: f64 = weights.iter().sum();
            assert!(got.iter().zip(weights).all(|(g, w)| (g - w / total).abs() < 0.015), "{got:?} for {weights:?}");
        };
        near(shares(NarratorStyle::Steady, 0), [1.0; 5]);
        near(shares(NarratorStyle::Chaotic, 0), [1.25, 1.25, 1.0, 0.75, 1.0]);
        near(shares(NarratorStyle::Rising, 0), [0.25, 0.5, 1.5, 1.0, 1.0]);
        near(shares(NarratorStyle::Rising, BUILD_UP), [2.0, 1.5, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn difficulty_scales_the_style_delay() {
        let settings = EventSettings {
            enabled: true,
            difficulty: EventDifficulty::Hard,
            min_gap_days: 2,
            narrator: NarratorStyle::Steady,
        };
        assert_eq!(next_event_delay(1, settings, None, 0), DAY * 3 / 2);
    }

    #[test]
    fn rule_selects_the_style_and_old_saves_load() {
        let mut rules: Rules = serde_json::from_str("{}").unwrap();
        assert_eq!(EventSettings::of(&rules).narrator, NarratorStyle::Steady);
        for name in CHOICES {
            assert!(rules.set("events_narrator", name).is_ok());
            assert_eq!(
                EventSettings::of(&rules).narrator,
                NarratorStyle::parse(name).unwrap()
            );
        }
        assert!(rules.set("events_narrator", "calm").is_err());
    }
}
