//! #511: ask before opening a mine for a material the colony needs.

use super::camp::{Camp, ZoneKind};
use super::work::is_ore;
use serde::{Deserialize, Serialize};

pub const ASK_COOLDOWN: u64 = super::wood_permission::ASK_COOLDOWN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    #[default]
    Unasked,
    NotNow,
    Never,
}

impl Answer {
    pub fn key(self) -> &'static str {
        match self {
            Self::Unasked => "ask",
            Self::NotNow => "later",
            Self::Never => "never",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Unasked, Self::NotNow, Self::Never]
            .into_iter()
            .find(|answer| answer.key().eq_ignore_ascii_case(value.trim()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(default)]
    pub answer: Answer,
    #[serde(default)]
    pub asked_at: Option<u64>,
}

impl Rules {
    pub fn set(&mut self, answer: Answer, now: u64) {
        self.answer = answer;
        self.asked_at = (answer == Answer::NotNow).then_some(now);
    }

    pub fn should_ask(&self, shortage: Option<&'static str>, has_mine_zone: bool, now: u64) -> Option<&'static str> {
        let shortage = shortage?;
        if has_mine_zone || self.answer == Answer::Never {
            return None;
        }
        let cooled = self.asked_at.is_none_or(|asked| now.saturating_sub(asked) >= ASK_COOLDOWN);
        cooled.then_some(shortage)
    }
}

pub fn shortage<'a>(missing: impl IntoIterator<Item = (&'a str, u32)>) -> Option<&'static str> {
    let (mut cobblestone, mut stone, mut ore) = (false, false, false);
    for (item, count) in missing.into_iter().filter(|(_, count)| *count > 0) {
        cobblestone |= item == "minecraft:cobblestone";
        stone |= item == "minecraft:stone";
        ore |= is_ore(item);
    }
    if cobblestone {
        Some("cobblestone")
    } else if stone {
        Some("stone")
    } else if ore {
        Some("ore")
    } else {
        None
    }
}

pub fn plan(camp: &mut Camp) {
    let missing = camp
        .rt
        .build_supply
        .missing_items()
        .chain(camp.rt.needs.iter().map(|(item, count)| (item.as_str(), *count)));
    let shortage = shortage(missing);
    let has_mine_zone = camp.zones.iter().any(|zone| zone.kind == ZoneKind::Mine);
    let now = camp.rt.planned_at;
    let Some(material) = camp.mining.should_ask(shortage, has_mine_zone, now) else { return };
    let who = camp.colonists.first().map(|colonist| colonist.name.clone()).unwrap_or_default();
    camp.rt.mine_asks.push((material.to_owned(), who));
    camp.mining.asked_at = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_for_missing_mineable_material_without_a_mine_zone() {
        let missing = [("minecraft:cobblestone", 1), ("minecraft:dirt", 3)];
        assert_eq!(shortage(missing), Some("cobblestone"));
        assert_eq!(shortage([("minecraft:stone", 2)]), Some("stone"));
        assert_eq!(shortage([("minecraft:iron_ore", 1)]), Some("ore"));
        assert_eq!(shortage([("minecraft:iron_ore", 0)]), None);
        assert_eq!(shortage([("minecraft:dirt", 4)]), None);

        let rules = Rules::default();
        assert_eq!(rules.should_ask(Some("cobblestone"), false, 0), Some("cobblestone"));
        assert_eq!(rules.should_ask(Some("cobblestone"), true, 0), None);
        assert_eq!(rules.should_ask(None, false, 0), None);

        let mut supply = super::super::build_supply::BuildSupply::default();
        supply.set_order(1, Vec::new(), vec![("minecraft:iron_ore".into(), 2)]);
        assert_eq!(shortage(supply.missing_items()), Some("ore"));
    }

    #[test]
    fn not_now_repeats_only_after_cooldown_and_never_suppresses() {
        let mut rules = Rules::default();
        rules.set(Answer::NotNow, 100);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN - 1), None);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN), Some("stone"));
        rules.asked_at = Some(100 + ASK_COOLDOWN);
        assert_eq!(rules.should_ask(Some("stone"), false, 100 + ASK_COOLDOWN), None);
        rules.set(Answer::Never, 200);
        assert_eq!(rules.should_ask(Some("ore"), false, 200 + ASK_COOLDOWN * 2), None);
    }

    #[test]
    fn answer_keys_round_trip() {
        for answer in [Answer::Unasked, Answer::NotNow, Answer::Never] {
            assert_eq!(Answer::parse(answer.key()), Some(answer));
        }
        assert_eq!(Answer::parse("invalid"), None);
    }
}
