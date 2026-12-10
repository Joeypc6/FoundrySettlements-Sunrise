//! #333: colonists ask before cutting wild trees, inside or outside the border; the answer is saved per colony.

use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};

/// Ticks between asks after a "Not now" (20 min).
pub const ASK_COOLDOWN: u64 = 24_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Inside,
    Outside,
}

impl Scope {
    pub fn key(self) -> &'static str {
        match self {
            Scope::Inside => "inside",
            Scope::Outside => "outside",
        }
    }

    pub fn parse(s: &str) -> Option<Scope> {
        [Scope::Inside, Scope::Outside].into_iter().find(|x| x.key().eq_ignore_ascii_case(s.trim()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    #[default]
    Unasked,
    Allowed,
    NotNow,
    Never,
}

impl Answer {
    pub fn key(self) -> &'static str {
        match self {
            Answer::Unasked => "ask",
            Answer::Allowed => "allow",
            Answer::NotNow => "later",
            Answer::Never => "never",
        }
    }

    pub fn parse(s: &str) -> Option<Answer> {
        [Answer::Unasked, Answer::Allowed, Answer::NotNow, Answer::Never].into_iter().find(|x| x.key().eq_ignore_ascii_case(s.trim()))
    }
}

/// The colony's saved answers and when each was last asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WoodRules {
    #[serde(default)]
    pub inside: Answer,
    #[serde(default)]
    pub outside: Answer,
    #[serde(default)]
    pub asked_inside: Option<u64>,
    #[serde(default)]
    pub asked_outside: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Cut,
    Ask,
    Wait,
}

impl WoodRules {
    pub fn answer(&self, s: Scope) -> Answer {
        match s {
            Scope::Inside => self.inside,
            Scope::Outside => self.outside,
        }
    }

    fn asked(&self, s: Scope) -> Option<u64> {
        match s {
            Scope::Inside => self.asked_inside,
            Scope::Outside => self.asked_outside,
        }
    }

    /// Saves the player's answer; a fresh answer resets the ask cooldown.
    pub fn set(&mut self, s: Scope, a: Answer, now: u64) {
        match s {
            Scope::Inside => {
                self.inside = a;
                self.asked_inside = (a == Answer::NotNow).then_some(now);
            }
            Scope::Outside => {
                self.outside = a;
                self.asked_outside = (a == Answer::NotNow).then_some(now);
            }
        }
    }

    /// Nothing is cut without permission; asks only while logs are needed and not in stock, after the cooldown.
    pub fn decide(&self, s: Scope, logs_needed: bool, logs_in_stock: u32, now: u64) -> Decision {
        match self.answer(s) {
            Answer::Allowed => Decision::Cut,
            Answer::Never => Decision::Wait,
            Answer::Unasked | Answer::NotNow => {
                let cooled = self.asked(s).is_none_or(|t| now.saturating_sub(t) >= ASK_COOLDOWN);
                if logs_needed && logs_in_stock == 0 && cooled { Decision::Ask } else { Decision::Wait }
            }
        }
    }

    /// Marks the scope as asked (so the cooldown runs while the player thinks).
    pub fn mark_asked(&mut self, s: Scope, now: u64) {
        match s {
            Scope::Inside => self.asked_inside = Some(now),
            Scope::Outside => self.asked_outside = Some(now),
        }
    }
}

/// An item the colony builds or burns from wood.
pub fn is_wood_item(item: &str) -> bool {
    super::work::is_log(item) || item.rsplit(':').next().is_some_and(|p| p.ends_with("_planks"))
}

/// A wild tree: the log's column ends under leaves, so a player's log build is never taken.
pub fn is_wild_tree(w: &dyn World, p: Pos) -> bool {
    let mut top = p;
    while w.block([top[0], top[1] + 1, top[2]]).id().is_some_and(super::work::is_log) && top[1] - p[1] < 24 {
        top[1] += 1;
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in -1..=2 {
                if matches!(w.block([top[0] + dx, top[1] + dy, top[2] + dz]), BlockView::Block { ref id, .. } if id.ends_with("_leaves")) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_cut_unasked() {
        let r = WoodRules::default();
        assert_eq!(r.decide(Scope::Inside, true, 0, 100), Decision::Ask);
        assert_eq!(r.decide(Scope::Inside, false, 0, 100), Decision::Wait);
    }

    #[test]
    fn asks_only_while_logs_are_short() {
        let r = WoodRules::default();
        assert_eq!(r.decide(Scope::Outside, true, 5, 0), Decision::Wait);
    }

    #[test]
    fn allowed_cuts_never_waits() {
        let mut r = WoodRules::default();
        r.set(Scope::Inside, Answer::Allowed, 0);
        r.set(Scope::Outside, Answer::Never, 0);
        assert_eq!(r.decide(Scope::Inside, false, 9, 0), Decision::Cut);
        assert_eq!(r.decide(Scope::Outside, true, 0, 999_999), Decision::Wait);
    }

    #[test]
    fn not_now_asks_again_after_cooldown_only() {
        let mut r = WoodRules::default();
        r.set(Scope::Inside, Answer::NotNow, 1000);
        assert_eq!(r.decide(Scope::Inside, true, 0, 1000 + ASK_COOLDOWN - 1), Decision::Wait);
        assert_eq!(r.decide(Scope::Inside, true, 0, 1000 + ASK_COOLDOWN), Decision::Ask);
    }

    #[test]
    fn scopes_are_independent_and_editable() {
        let mut r = WoodRules::default();
        r.set(Scope::Inside, Answer::Allowed, 0);
        assert_eq!(r.answer(Scope::Outside), Answer::Unasked);
        r.set(Scope::Inside, Answer::Never, 5);
        assert_eq!(r.decide(Scope::Inside, true, 0, 5), Decision::Wait);
    }

    #[test]
    fn parse_keys_round_trip() {
        assert_eq!(Scope::parse("Outside"), Some(Scope::Outside));
        assert_eq!(Answer::parse("later"), Some(Answer::NotNow));
        assert_eq!(Answer::parse("x"), None);
        assert!(is_wood_item("minecraft:oak_planks") && is_wood_item("minecraft:birch_log") && !is_wood_item("minecraft:stick"));
    }
}
